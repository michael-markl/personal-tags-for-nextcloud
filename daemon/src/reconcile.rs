// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Three-way merge of a file's local and remote tags against the tags both sides last agreed on.
//!
//! Per tag, given the base B, local L and remote R:
//!
//! | B   | L   | R   | result                 |
//! |-----|-----|-----|------------------------|
//! | yes | yes | yes | keep                   |
//! | yes | no  | yes | remove (removed locally)  |
//! | yes | yes | no  | remove (removed remotely) |
//! | no  | yes | no  | keep (added locally)   |
//! | no  | no  | yes | keep (added remotely)  |
//! | unknown base    | | keep if L or R         |
//!
//! Safety rules: an unknown base only adds; tags the local platform cannot store count as present
//! locally; tags the server cannot hold stay local; a replaced file never causes removals.

use crate::tags::{TagSet, is_manageable, normalize};

/// Whether a tag survives storage in a local file.
pub type StorablePredicate<'a> = &'a dyn Fn(&str) -> bool;

/// The inputs for one file. Local tags must be in NFC (as `tags::local::read` returns them).
#[derive(Debug, Clone)]
pub struct Input<'a> {
    /// The tags both sides last agreed on; `None` if never agreed or forgotten.
    pub base: Option<&'a TagSet>,
    /// The local tags, including tags the server cannot hold.
    pub local: &'a TagSet,
    /// The server's tags.
    pub remote: &'a TagSet,
    /// The local file is not the file the base was saved for: it was replaced, for example by a
    /// download, so missing local tags may have been lost rather than removed.
    pub replaced: bool,
}

/// What to change for one file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// The tags both sides should have afterwards, among those the server can hold.
    pub result: TagSet,
    /// The complete new local tag set, if it differs from the current one.
    pub new_local: Option<TagSet>,
    /// Tags to add on the server.
    pub remote_add: TagSet,
    /// Tags to remove on the server.
    pub remote_remove: TagSet,
    /// The base was used. False if it was unknown or set aside because the file was replaced;
    /// the new base must then be computed without it.
    pub base_used: bool,
}

impl Plan {
    pub fn changes_remote(&self) -> bool {
        !self.remote_add.is_empty() || !self.remote_remove.is_empty()
    }
}

fn manageable(tags: &TagSet) -> TagSet {
    tags.iter()
        .filter(|tag| is_manageable(tag))
        .map(|tag| normalize(tag))
        .collect()
}

/// Adds the tags of `others` the local side cannot store: their absence locally says nothing.
fn with_unstorable(mut local: TagSet, others: &TagSet, storable: StorablePredicate) -> TagSet {
    local.extend(others.iter().filter(|tag| !storable(tag)).cloned());
    local
}

/// Whether the known sides differ from the base, so the file needs reconciling.
///
/// A side that is `None` was not observed and is not compared.
pub fn needs_reconcile(
    base: Option<&TagSet>,
    local: Option<&TagSet>,
    remote: Option<&TagSet>,
    storable: StorablePredicate,
) -> bool {
    let local = local.map(manageable);
    let remote = remote.map(manageable);
    let Some(base) = base.map(manageable) else {
        return local.is_some_and(|tags| !tags.is_empty()) || remote.is_some_and(|tags| !tags.is_empty());
    };
    let mut others = base.clone();
    if let Some(remote) = &remote {
        others.extend(remote.iter().cloned());
    }
    let local_differs = local.is_some_and(|local| with_unstorable(local, &others, storable) != base);
    let remote_differs = remote.is_some_and(|remote| remote != base);
    local_differs || remote_differs
}

/// Computes the merged tags and the changes needed on both sides.
pub fn plan(input: &Input, storable: StorablePredicate) -> Plan {
    let local: TagSet = input
        .local
        .iter()
        .filter(|tag| is_manageable(tag) && storable(tag))
        .cloned()
        .collect();
    let remote = manageable(input.remote);
    let mut base = input.base.map(manageable);

    let others_with = |base: &Option<TagSet>| {
        let mut others = remote.clone();
        if let Some(base) = base {
            others.extend(base.iter().cloned());
        }
        others
    };

    // Lost-tags guard: a replaced file that misses tags of the base lost them, it did not remove them.
    if input.replaced
        && base
            .as_ref()
            .is_some_and(|known| !known.is_subset(&with_unstorable(local.clone(), &others_with(&base), storable)))
    {
        base = None;
    }
    let others = others_with(&base);
    let effective_local = with_unstorable(local.clone(), &others, storable);

    let mut result = TagSet::new();
    for tag in effective_local.union(&others) {
        let in_local = effective_local.contains(tag);
        let in_remote = remote.contains(tag);
        let keep = match &base {
            Some(base) => (in_local && in_remote) || ((in_local || in_remote) && !base.contains(tag)),
            None => in_local || in_remote,
        };
        if keep {
            result.insert(tag.clone());
        }
    }

    // Local tags the server cannot hold stay as they are.
    let mut new_local: TagSet = input
        .local
        .iter()
        .filter(|tag| !local.contains(*tag))
        .cloned()
        .collect();
    new_local.extend(result.iter().filter(|tag| storable(tag)).cloned());

    Plan {
        base_used: base.is_some(),
        remote_add: result.difference(&remote).cloned().collect(),
        remote_remove: remote.difference(&result).cloned().collect(),
        new_local: (new_local != *input.local).then_some(new_local),
        result,
    }
}

/// The new base after a run, from the tags each side actually has afterwards.
///
/// A tag is agreed if both sides have it. A tag of the old base that only one side has stays in
/// the base, so the next run still sees it as removed on the other side.
pub fn updated_base(
    old_base: Option<&TagSet>,
    local_after: &TagSet,
    remote_after: &TagSet,
    storable: StorablePredicate,
) -> TagSet {
    let remote = manageable(remote_after);
    let base = old_base.map(manageable).unwrap_or_default();
    // After a run, tags the local side cannot store are exactly those the server has.
    let local = with_unstorable(manageable(local_after), &remote, storable);

    let mut new_base: TagSet = local.intersection(&remote).cloned().collect();
    new_base.extend(
        base.iter()
            .filter(|tag| local.contains(*tag) != remote.contains(*tag))
            .cloned(),
    );
    new_base
}

#[cfg(test)]
mod tests;
