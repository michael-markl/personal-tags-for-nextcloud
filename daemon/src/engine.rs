// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Synchronizing one account's change feed and one file's tags.

use crate::api::{self, ApiError};
use crate::identity::FileIdentity;
use crate::journal::JournalEntry;
use crate::reconcile::{self, Input};
use crate::state::{FileState, State};
use crate::tags::TagSet;
use crate::tags::local::{self, Format};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long a file must be unchanged before a tag removal is uploaded in strict mode.
pub const STRICT_STABLE_FOR: Duration = Duration::from_secs(10);

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Api(#[from] ApiError),
    #[error("state database: {0}")]
    State(#[from] rusqlite::Error),
}

/// What happened to a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to do.
    Unchanged,
    /// Tags were reconciled.
    Synced { uploaded: bool, wrote_local: bool },
    /// Not now; try again later.
    Deferred(&'static str),
    /// Not this file.
    Skipped(&'static str),
}

/// A sync folder as the engine needs it.
#[derive(Debug, Clone)]
pub struct Folder {
    pub account: String,
    pub local_path: PathBuf,
    pub format: Format,
    /// File identities cannot be trusted here; removals need stricter conditions.
    pub strict: bool,
}

impl Folder {
    pub fn absolute(&self, relative: &str) -> PathBuf {
        self.local_path.join(relative)
    }

    /// The path relative to the folder, if it is inside it.
    pub fn relative(&self, absolute: &Path) -> Option<String> {
        let relative = absolute.strip_prefix(&self.local_path).ok()?;
        let text = relative.to_str()?.replace(std::path::MAIN_SEPARATOR, "/");
        (!text.is_empty()).then_some(text)
    }
}

/// Brings the account's copy of the server's tags up to date; returns the IDs of changed files.
///
/// Starts from revision 0 on the first run and when the server purged records the daemon missed.
pub async fn pull(account: &str, client: &api::Client, state: &mut State) -> Result<Vec<u64>, EngineError> {
    let Some(mut revision) = state.revision(account)? else {
        return full_pull(account, client, state).await;
    };
    let mut changed = Vec::new();
    loop {
        let page = match client.changes(revision).await {
            Ok(page) => page,
            Err(ApiError::Gone) => {
                tracing::info!(
                    account,
                    "change records were purged on the server, syncing all tags again"
                );
                return full_pull(account, client, state).await;
            }
            Err(error) => return Err(error.into()),
        };
        let changes: Vec<(u64, TagSet)> = page
            .changes
            .iter()
            .map(|change| (change.file_id, change.tags.clone()))
            .collect();
        state.apply_remote(account, &changes, page.revision)?;
        changed.extend(changes.iter().map(|(file_id, _)| *file_id));
        if !page.has_more || page.revision <= revision {
            return Ok(changed);
        }
        revision = page.revision;
    }
}

async fn full_pull(account: &str, client: &api::Client, state: &mut State) -> Result<Vec<u64>, EngineError> {
    let mut all = Vec::new();
    let mut revision = 0;
    loop {
        let page = client.changes(revision).await?;
        all.extend(page.changes.iter().map(|change| (change.file_id, change.tags.clone())));
        if !page.has_more || page.revision <= revision {
            revision = page.revision.max(revision);
            break;
        }
        revision = page.revision;
    }
    state.replace_remote(account, &all, revision)?;
    Ok(all.into_iter().map(|(file_id, _)| file_id).collect())
}

/// Reconciles the tags of one file.
///
/// `busy` tells whether the desktop client is syncing the path right now. The account must have
/// been pulled at least once, so that the stored remote tags are meaningful.
pub async fn reconcile_file(
    folder: &Folder,
    entry: &JournalEntry,
    client: &api::Client,
    state: &State,
    busy: &dyn Fn(&Path) -> bool,
) -> Result<Outcome, EngineError> {
    let path = folder.absolute(&entry.path);
    if busy(&path) {
        return Ok(Outcome::Deferred("the desktop client is syncing it"));
    }
    let Ok(identity) = FileIdentity::of(&path) else {
        return Ok(Outcome::Skipped("the file is not there"));
    };
    let local = match local::read(&path, folder.format) {
        Ok(local) => local,
        Err(error) => {
            tracing::debug!(path = %path.display(), %error, "cannot read local tags");
            return Ok(Outcome::Skipped("the local tags cannot be read"));
        }
    };
    let storable = |tag: &str| folder.format.is_storable(tag);
    let remote = state.remote_tags(&folder.account, entry.file_id)?;
    let saved = state.file_state(&folder.account, entry.file_id)?;
    let replaced = saved.identity.is_some_and(|saved| saved != identity);

    if !replaced && !reconcile::needs_reconcile(saved.base.as_ref(), Some(&local), Some(&remote), &storable) {
        if saved.base.is_none() || saved.identity != Some(identity) {
            let base = reconcile::updated_base(saved.base.as_ref(), &local, &remote, &storable);
            state.save_file_state(
                &folder.account,
                entry.file_id,
                &FileState {
                    base: Some(base),
                    identity: Some(identity),
                },
            )?;
        }
        return Ok(Outcome::Unchanged);
    }

    let plan = reconcile::plan(
        &Input {
            base: saved.base.as_ref(),
            local: &local,
            remote: &remote,
            replaced,
        },
        &storable,
    );

    if folder.strict && !plan.remote_remove.is_empty() && !stable_for_removal(&path, entry) {
        return Ok(Outcome::Deferred("strict mode: waiting until the file is settled"));
    }

    let mut remote_after = remote.clone();
    let mut uploaded = false;
    if plan.changes_remote() {
        match client
            .change_tags(entry.file_id, &plan.remote_add, &plan.remote_remove)
            .await
        {
            Ok(result) => {
                state.set_remote_tags(&folder.account, entry.file_id, &result.tags)?;
                remote_after = result.tags;
                uploaded = true;
            }
            Err(ApiError::NotFound) => return Ok(Outcome::Skipped("the server does not know the file")),
            Err(error) => return Err(error.into()),
        }
    }

    let mut local_after = local.clone();
    let mut wrote_local = false;
    if let Some(new_local) = &plan.new_local {
        // Do not overwrite a change the user made since the tags were read.
        match local::read(&path, folder.format) {
            Ok(current) if current == local => match local::write(&path, new_local, folder.format) {
                Ok(()) => {
                    local_after = new_local.clone();
                    wrote_local = true;
                }
                Err(error) => tracing::warn!(path = %path.display(), %error, "cannot write local tags"),
            },
            Ok(current) => local_after = current,
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "local tags became unreadable");
                return Ok(Outcome::Deferred("the local tags became unreadable"));
            }
        }
    }

    let base = reconcile::updated_base(
        if plan.base_used { saved.base.as_ref() } else { None },
        &local_after,
        &remote_after,
        &storable,
    );
    let identity = FileIdentity::of(&path).unwrap_or(identity);
    state.save_file_state(
        &folder.account,
        entry.file_id,
        &FileState {
            base: Some(base),
            identity: Some(identity),
        },
    )?;
    if uploaded || wrote_local {
        tracing::info!(path = %path.display(), tags = ?plan.result, "reconciled tags");
    }
    Ok(Outcome::Synced { uploaded, wrote_local })
}

/// In strict mode, a removal is only uploaded once the file matches the desktop client's record
/// and has not changed for a while.
fn stable_for_removal(path: &Path, entry: &JournalEntry) -> bool {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return false;
    };
    let Ok(modified) = metadata.modified() else {
        return false;
    };
    let modtime = modified
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default();
    let matches_record = modtime == entry.modtime && (entry.is_directory || metadata.len() as i64 == entry.size);
    let settled = SystemTime::now()
        .duration_since(modified)
        .is_ok_and(|age| age >= STRICT_STABLE_FOR);
    matches_record && settled
}

#[cfg(test)]
mod tests;
