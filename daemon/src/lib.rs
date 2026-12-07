// SPDX-FileCopyrightText: 2026 File tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Synchronizes the tags of files synced by the Nextcloud desktop client with the file tags
//! Nextcloud app. See `doc/design.md` in the repository.

pub mod identity;
pub mod reconcile;
pub mod tags;
