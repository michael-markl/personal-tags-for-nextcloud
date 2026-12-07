// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Synchronizes the tags of files synced by the Nextcloud desktop client with the personal tags
//! Nextcloud app. See `doc/design.md` in the repository.

pub mod api;
pub mod client_config;
pub mod daemon;
pub mod engine;
pub mod identity;
pub mod journal;
pub mod login;
pub mod push;
pub mod reconcile;
pub mod secrets;
pub mod socket;
pub mod state;
pub mod tags;
