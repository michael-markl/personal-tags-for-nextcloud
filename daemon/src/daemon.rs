// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The running daemon: watches the sync folders, follows the change feed and reconciles files.

use crate::api;
use crate::client_config::{self, ClientAccount};
use crate::engine::{self, Folder, Outcome};
use crate::identity;
use crate::journal::Journal;
use crate::push::{self, PushEvent};
use crate::secrets::{SecretStore, StoredLogin};
use crate::socket::{self, ClientMessage, SyncActivity};
use crate::state::State;
use crate::tags::local::{self, Format};
use notify::{RecursiveMode, Watcher};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

/// How long local events must be quiet before files are processed.
const DEBOUNCE: Duration = Duration::from_secs(2);
/// How often the change feed is polled while notify_push delivers changes.
const POLL_WITH_PUSH: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone)]
pub struct Options {
    pub client_config: PathBuf,
    pub state_path: PathBuf,
    pub socket_path: Option<PathBuf>,
    /// How often the change feed is polled without notify_push.
    pub poll_interval: Duration,
    /// How often all files are checked, as a safety net for missed events.
    pub scan_interval: Duration,
    /// Sync once and exit.
    pub once: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error(transparent)]
    Config(#[from] client_config::ConfigError),
    #[error("state database: {0}")]
    State(#[from] rusqlite::Error),
    #[error("no sync folder can be handled; see the messages above")]
    NothingToSync,
    #[error("cannot watch the sync folders: {0}")]
    Watch(#[from] notify::Error),
}

struct AccountRuntime {
    key: String,
    client: api::Client,
    push: Option<(String, String)>,
}

struct FolderRuntime {
    account: usize,
    folder: Folder,
    journal_path: PathBuf,
    /// Paths the desktop client was syncing when they were due.
    deferred: BTreeSet<String>,
    /// The ETags in the sync database when it was last read, to find what the client changed.
    known_etags: HashMap<String, String>,
}

enum Event {
    Local(PathBuf),
    Client(ClientMessage),
    Push(usize, PushEvent),
}

/// What the daemon can sync with the desktop client's current configuration.
pub struct Plan {
    accounts: Vec<AccountRuntime>,
    folders: Vec<FolderRuntime>,
}

/// Reads the configuration and checks which accounts and folders can be synced.
pub async fn prepare(options: &Options, secrets: &dyn SecretStore) -> Result<Plan, DaemonError> {
    let mut accounts = Vec::new();
    let mut folders = Vec::new();
    for account in client_config::load(&options.client_config)? {
        let Some(runtime) = prepare_account(&account, secrets).await else {
            continue;
        };
        let index = accounts.len();
        for folder in &account.folders {
            if let Some(folder) = prepare_folder(index, &runtime.key, folder) {
                folders.push(folder);
            }
        }
        accounts.push(runtime);
    }
    if folders.is_empty() {
        return Err(DaemonError::NothingToSync);
    }
    Ok(Plan { accounts, folders })
}

async fn prepare_account(account: &ClientAccount, secrets: &dyn SecretStore) -> Option<AccountRuntime> {
    let key = account.key();
    let stored = match secrets.get(&key) {
        Ok(Some(secret)) => StoredLogin::decode(&secret, &account.user),
        Ok(None) => {
            tracing::warn!(account = key, "not logged in; run `personal-tags login`");
            return None;
        }
        Err(error) => {
            tracing::warn!(account = key, %error, "cannot read the stored credentials");
            return None;
        }
    };
    let client = api::Client::new(&account.server_url, &stored.login, &stored.password).ok()?;
    let capabilities = match client.capabilities().await {
        Ok(capabilities) => capabilities,
        Err(api::ApiError::Unauthorized) => {
            tracing::warn!(
                account = key,
                "the server refused the stored app password; run `personal-tags login` again"
            );
            return None;
        }
        Err(error) => {
            tracing::warn!(account = key, %error, "cannot reach the server");
            return None;
        }
    };
    if capabilities.api_version != Some(api::API_VERSION) {
        tracing::warn!(account = key, version = ?capabilities.api_version, "the server does not run a compatible personal tags app");
        return None;
    }
    let push = capabilities.push_websocket.zip(capabilities.push_message);
    tracing::info!(account = key, push = push.is_some(), "account ready");
    Some(AccountRuntime { key, client, push })
}

fn prepare_folder(account: usize, account_key: &str, folder: &client_config::SyncFolder) -> Option<FolderRuntime> {
    let path = folder.local_path.display().to_string();
    if folder.virtual_files {
        tracing::warn!(folder = path, "folders with virtual files are not supported yet");
        return None;
    }
    if !folder.local_path.is_dir() || !folder.journal_path.is_file() {
        tracing::warn!(folder = path, "the folder or its sync database is missing");
        return None;
    }
    let format = Format::native();
    if !local::is_supported(&folder.local_path, format) {
        tracing::warn!(folder = path, "the file system does not store tags");
        return None;
    }
    if let Err(error) = Journal::open(&folder.journal_path) {
        tracing::warn!(folder = path, %error, "cannot use the sync database");
        return None;
    }
    let strict = !identity::identities_trustworthy(&folder.local_path);
    if strict {
        tracing::info!(
            folder = path,
            "network or FUSE file system: tag removals wait until files are settled"
        );
    }
    tracing::info!(folder = path, "folder ready");
    Some(FolderRuntime {
        account,
        folder: Folder {
            account: account_key.to_string(),
            local_path: folder.local_path.clone(),
            format,
            strict,
        },
        journal_path: folder.journal_path.clone(),
        deferred: BTreeSet::new(),
        known_etags: HashMap::new(),
    })
}

/// Runs the daemon until interrupted, or for one pass with `options.once`.
pub async fn run(options: Options, mut plan: Plan) -> Result<(), DaemonError> {
    let mut state = State::open(&options.state_path)?;
    let mut activity = SyncActivity::default();

    let mut pulled = vec![false; plan.accounts.len()];
    for (index, account) in plan.accounts.iter().enumerate() {
        pulled[index] = pull(account, &mut state).await.is_some();
    }
    for index in 0..plan.folders.len() {
        if pulled[plan.folders[index].account] {
            scan_folder(&mut plan, index, &state, &activity, true).await;
        }
    }
    if options.once {
        return Ok(());
    }

    let (sender, mut events) = mpsc::channel::<Event>(1024);
    let watch_sender = sender.clone();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        if let Ok(event) = result {
            for path in event.paths {
                let _ = watch_sender.blocking_send(Event::Local(path));
            }
        }
    })?;
    for folder in &plan.folders {
        watcher.watch(&folder.folder.local_path, RecursiveMode::Recursive)?;
    }

    if let Some(socket_path) = options.socket_path.clone() {
        let (client_sender, mut client_events) = mpsc::channel(256);
        tokio::spawn(socket::listen(socket_path, client_sender));
        let forward = sender.clone();
        tokio::spawn(async move {
            while let Some(message) = client_events.recv().await {
                if forward.send(Event::Client(message)).await.is_err() {
                    return;
                }
            }
        });
    }
    let mut has_push = false;
    for (index, account) in plan.accounts.iter().enumerate() {
        let Some((url, message)) = account.push.clone() else {
            continue;
        };
        has_push = true;
        let (push_sender, mut push_events) = mpsc::channel(64);
        tokio::spawn(push::listen(
            url,
            account.client.user().to_string(),
            account.client.password().to_string(),
            message,
            push_sender,
        ));
        let forward = sender.clone();
        tokio::spawn(async move {
            while let Some(event) = push_events.recv().await {
                if forward.send(Event::Push(index, event)).await.is_err() {
                    return;
                }
            }
        });
    }
    drop(sender);

    let poll_every = if has_push {
        POLL_WITH_PUSH
    } else {
        options.poll_interval
    };
    let mut next_poll = tokio::time::Instant::now() + jitter(poll_every);
    let mut next_scan = tokio::time::Instant::now() + options.scan_interval;
    let mut dirty: HashMap<usize, BTreeSet<String>> = HashMap::new();
    let mut journal_changed: HashSet<usize> = HashSet::new();
    let mut process_at: Option<tokio::time::Instant> = None;

    loop {
        let wake = process_at.map_or(next_poll.min(next_scan), |at| at.min(next_poll).min(next_scan));
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("stopping");
                return Ok(());
            }
            event = events.recv() => {
                let Some(event) = event else { return Ok(()) };
                match event {
                    Event::Local(path) => {
                        if let Some((index, relative)) = locate(&plan, &path) {
                            match relative {
                                Located::Journal => { journal_changed.insert(index); }
                                Located::File(relative) => { dirty.entry(index).or_default().insert(relative); }
                            }
                            process_at = Some(tokio::time::Instant::now() + DEBOUNCE);
                        }
                    }
                    Event::Client(message) => {
                        if let Some(released) = activity.apply(&message) {
                            for (index, folder) in plan.folders.iter_mut().enumerate() {
                                let ready: Vec<String> = folder.deferred.iter()
                                    .filter(|relative| folder.folder.absolute(relative).starts_with(&released))
                                    .cloned().collect();
                                for relative in ready {
                                    folder.deferred.remove(&relative);
                                    dirty.entry(index).or_default().insert(relative);
                                }
                            }
                            process_at = Some(tokio::time::Instant::now() + DEBOUNCE);
                        }
                    }
                    Event::Push(index, PushEvent::TagsChanged(revision)) => {
                        let known = state.revision(&plan.accounts[index].key).ok().flatten();
                        if revision.is_none() || revision > known {
                            pull_and_mark(&plan, index, &mut state, &mut pulled, &mut dirty).await;
                            process_at = Some(tokio::time::Instant::now());
                        }
                    }
                    Event::Push(..) => {}
                }
            }
            _ = tokio::time::sleep_until(wake) => {
                let now = tokio::time::Instant::now();
                if now >= next_poll {
                    for index in 0..plan.accounts.len() {
                        pull_and_mark(&plan, index, &mut state, &mut pulled, &mut dirty).await;
                    }
                    next_poll = now + jitter(poll_every);
                    process_at.get_or_insert(now);
                }
                if now >= next_scan {
                    for index in 0..plan.folders.len() {
                        if pulled[plan.folders[index].account] {
                            scan_folder(&mut plan, index, &state, &activity, true).await;
                        }
                    }
                    next_scan = now + options.scan_interval;
                }
                if process_at.is_some_and(|at| now >= at) {
                    process_at = None;
                    for index in journal_changed.drain() {
                        if pulled[plan.folders[index].account] {
                            scan_folder(&mut plan, index, &state, &activity, false).await;
                        }
                    }
                    for (index, paths) in std::mem::take(&mut dirty) {
                        if pulled[plan.folders[index].account] {
                            let failed = sync_paths(&mut plan, index, paths, &state, &activity).await;
                            if !failed.is_empty() {
                                // Retried with the next poll, when the server is likely reachable again.
                                dirty.entry(index).or_default().extend(failed);
                            }
                        }
                    }
                }
            }
        }
    }
}

enum Located {
    Journal,
    File(String),
}

fn locate(plan: &Plan, path: &Path) -> Option<(usize, Located)> {
    plan.folders.iter().enumerate().find_map(|(index, folder)| {
        let journal = folder.journal_path.as_os_str();
        if path.as_os_str() == journal
            || path
                .as_os_str()
                .to_string_lossy()
                .starts_with(&*journal.to_string_lossy())
        {
            return Some((index, Located::Journal));
        }
        folder
            .folder
            .relative(path)
            .map(|relative| (index, Located::File(relative)))
    })
}

async fn pull(account: &AccountRuntime, state: &mut State) -> Option<Vec<u64>> {
    match engine::pull(&account.key, &account.client, state).await {
        Ok(changed) => Some(changed),
        Err(error) => {
            tracing::warn!(account = account.key, %error, "cannot fetch tag changes");
            None
        }
    }
}

async fn pull_and_mark(
    plan: &Plan,
    account: usize,
    state: &mut State,
    pulled: &mut [bool],
    dirty: &mut HashMap<usize, BTreeSet<String>>,
) {
    let Some(changed) = pull(&plan.accounts[account], state).await else {
        return;
    };
    pulled[account] = true;
    if changed.is_empty() {
        return;
    }
    let changed: HashSet<u64> = changed.into_iter().collect();
    for (index, folder) in plan
        .folders
        .iter()
        .enumerate()
        .filter(|(_, folder)| folder.account == account)
    {
        let Ok(entries) = Journal::open(&folder.journal_path).and_then(|journal| journal.entries()) else {
            continue;
        };
        for entry in entries.into_values().filter(|entry| changed.contains(&entry.file_id)) {
            dirty.entry(index).or_default().insert(entry.path);
        }
    }
}

/// Reconciles the files of a folder: all of them, or those the desktop client changed since the
/// last read of its sync database, plus deferred ones.
async fn scan_folder(plan: &mut Plan, index: usize, state: &State, activity: &SyncActivity, all: bool) {
    let folder = &plan.folders[index];
    let entries = match Journal::open(&folder.journal_path).and_then(|journal| journal.entries()) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(folder = %folder.folder.local_path.display(), %error, "cannot read the sync database");
            return;
        }
    };
    let mut paths: BTreeSet<String> = entries
        .values()
        .filter(|entry| all || folder.known_etags.get(&entry.path) != Some(&entry.etag))
        .map(|entry| entry.path.clone())
        .collect();
    paths.extend(folder.deferred.iter().cloned());
    let folder = &mut plan.folders[index];
    folder.known_etags = entries.into_iter().map(|(path, entry)| (path, entry.etag)).collect();
    folder.deferred.clear();
    let _ = sync_paths(plan, index, paths, state, activity).await;
}

/// Reconciles the given paths of a folder; returns those that failed and should be retried.
async fn sync_paths(
    plan: &mut Plan,
    index: usize,
    paths: BTreeSet<String>,
    state: &State,
    activity: &SyncActivity,
) -> BTreeSet<String> {
    let account = &plan.accounts[plan.folders[index].account];
    let folder = &plan.folders[index];
    let journal = match Journal::open(&folder.journal_path) {
        Ok(journal) => journal,
        Err(error) => {
            tracing::warn!(folder = %folder.folder.local_path.display(), %error, "cannot read the sync database");
            return paths;
        }
    };
    let busy = |path: &Path| activity.is_busy(path);
    let mut deferred = Vec::new();
    let mut failed = BTreeSet::new();
    for relative in paths {
        // Paths the desktop client does not know yet (new files, temporary files) are not synced.
        let Ok(Some(entry)) = journal.entry(&relative) else {
            continue;
        };
        match engine::reconcile_file(&folder.folder, &entry, &account.client, state, &busy).await {
            Ok(Outcome::Deferred(reason)) => {
                tracing::debug!(path = relative, reason, "deferred");
                deferred.push(relative);
            }
            Ok(Outcome::Skipped(reason)) => tracing::debug!(path = relative, reason, "skipped"),
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(path = relative, %error, "cannot sync tags");
                failed.insert(relative);
            }
        }
    }
    plan.folders[index].deferred.extend(deferred);
    failed
}

/// The interval with up to ±10 % random variation, so that many clients do not poll in lockstep.
fn jitter(interval: Duration) -> Duration {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.subsec_nanos())
        .unwrap_or_default();
    let factor = 0.9 + 0.2 * f64::from(nanos % 1000) / 1000.0;
    interval.mul_f64(factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jitter_stays_within_ten_percent() {
        for _ in 0..100 {
            let value = jitter(Duration::from_secs(60));
            assert!(
                value >= Duration::from_secs(54) && value <= Duration::from_secs(66),
                "{value:?}"
            );
        }
    }
}
