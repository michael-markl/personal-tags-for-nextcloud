// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The daemon's own records: per account the change feed revision and the server's tags as of that
//! revision, and per file the base (tags both sides last agreed on) and the file identity.

use crate::identity::FileIdentity;
use crate::tags::TagSet;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

/// What the daemon remembers about one file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileState {
    /// The tags both sides last agreed on; `None` if never agreed.
    pub base: Option<TagSet>,
    /// The identity of the local file when the base was saved.
    pub identity: Option<FileIdentity>,
}

pub struct State {
    connection: Connection,
}

fn encode(tags: &TagSet) -> String {
    serde_json::to_string(tags).expect("a set of strings always serializes")
}

fn decode(text: &str) -> rusqlite::Result<TagSet> {
    serde_json::from_str(text)
        .map_err(|error| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error)))
}

impl State {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(connection: Connection) -> rusqlite::Result<Self> {
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS accounts (account TEXT PRIMARY KEY, revision INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS remote_tags (account TEXT NOT NULL, file_id INTEGER NOT NULL, tags TEXT NOT NULL,
                 PRIMARY KEY (account, file_id));
             CREATE TABLE IF NOT EXISTS files (account TEXT NOT NULL, file_id INTEGER NOT NULL, base TEXT, identity TEXT,
                 PRIMARY KEY (account, file_id));",
        )?;
        Ok(Self { connection })
    }

    /// The change feed revision the account is synced to; `None` before the first full sync.
    pub fn revision(&self, account: &str) -> rusqlite::Result<Option<u64>> {
        self.connection
            .query_row("SELECT revision FROM accounts WHERE account = ?1", [account], |row| {
                row.get::<_, i64>(0)
            })
            .optional()
            .map(|revision| revision.map(|revision| revision as u64))
    }

    /// The server's tags of a file as of the stored revision.
    pub fn remote_tags(&self, account: &str, file_id: u64) -> rusqlite::Result<TagSet> {
        let text: Option<String> = self
            .connection
            .query_row(
                "SELECT tags FROM remote_tags WHERE account = ?1 AND file_id = ?2",
                params![account, file_id as i64],
                |row| row.get(0),
            )
            .optional()?;
        text.map(|text| decode(&text))
            .transpose()
            .map(Option::unwrap_or_default)
    }

    /// Records the server's tags of files and the revision they are current at, atomically.
    pub fn apply_remote(&mut self, account: &str, changes: &[(u64, TagSet)], revision: u64) -> rusqlite::Result<()> {
        let transaction = self.connection.transaction()?;
        for (file_id, tags) in changes {
            Self::store_remote(&transaction, account, *file_id, tags)?;
        }
        transaction.execute(
            "INSERT INTO accounts (account, revision) VALUES (?1, ?2) ON CONFLICT(account) DO UPDATE SET revision = MAX(revision, ?2)",
            params![account, revision as i64],
        )?;
        transaction.commit()
    }

    /// Replaces all known server tags of the account, after a full sync from revision 0.
    pub fn replace_remote(&mut self, account: &str, all: &[(u64, TagSet)], revision: u64) -> rusqlite::Result<()> {
        let transaction = self.connection.transaction()?;
        transaction.execute("DELETE FROM remote_tags WHERE account = ?1", [account])?;
        for (file_id, tags) in all {
            Self::store_remote(&transaction, account, *file_id, tags)?;
        }
        transaction.execute(
            "INSERT INTO accounts (account, revision) VALUES (?1, ?2) ON CONFLICT(account) DO UPDATE SET revision = ?2",
            params![account, revision as i64],
        )?;
        transaction.commit()
    }

    /// Records the server's tags of one file, as returned by a change request.
    pub fn set_remote_tags(&self, account: &str, file_id: u64, tags: &TagSet) -> rusqlite::Result<()> {
        Self::store_remote(&self.connection, account, file_id, tags)
    }

    fn store_remote(connection: &Connection, account: &str, file_id: u64, tags: &TagSet) -> rusqlite::Result<()> {
        if tags.is_empty() {
            connection.execute(
                "DELETE FROM remote_tags WHERE account = ?1 AND file_id = ?2",
                params![account, file_id as i64],
            )?;
        } else {
            connection.execute(
                "INSERT INTO remote_tags (account, file_id, tags) VALUES (?1, ?2, ?3)
                 ON CONFLICT(account, file_id) DO UPDATE SET tags = ?3",
                params![account, file_id as i64, encode(tags)],
            )?;
        }
        Ok(())
    }

    pub fn file_state(&self, account: &str, file_id: u64) -> rusqlite::Result<FileState> {
        let row: Option<(Option<String>, Option<String>)> = self
            .connection
            .query_row(
                "SELECT base, identity FROM files WHERE account = ?1 AND file_id = ?2",
                params![account, file_id as i64],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((base, identity)) = row else {
            return Ok(FileState::default());
        };
        Ok(FileState {
            base: base.map(|text| decode(&text)).transpose()?,
            identity: identity.as_deref().and_then(FileIdentity::decode),
        })
    }

    pub fn save_file_state(&self, account: &str, file_id: u64, state: &FileState) -> rusqlite::Result<()> {
        self.connection.execute(
            "INSERT INTO files (account, file_id, base, identity) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(account, file_id) DO UPDATE SET base = ?3, identity = ?4",
            params![
                account,
                file_id as i64,
                state.base.as_ref().map(encode),
                state.identity.map(|identity| identity.encode())
            ],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(tags: &[&str]) -> TagSet {
        tags.iter().map(|tag| tag.to_string()).collect()
    }

    #[test]
    fn remembers_remote_tags_and_revision() {
        let mut state = State::in_memory().unwrap();
        assert_eq!(state.revision("a").unwrap(), None);
        state
            .apply_remote("a", &[(1, set(&["x"])), (2, set(&["y"]))], 5)
            .unwrap();
        assert_eq!(state.revision("a").unwrap(), Some(5));
        assert_eq!(state.remote_tags("a", 1).unwrap(), set(&["x"]));
        assert_eq!(state.remote_tags("b", 1).unwrap(), set(&[]));

        state.apply_remote("a", &[(1, set(&[]))], 6).unwrap();
        assert_eq!(state.remote_tags("a", 1).unwrap(), set(&[]));
        // An older page never moves the revision back.
        state.apply_remote("a", &[], 3).unwrap();
        assert_eq!(state.revision("a").unwrap(), Some(6));
    }

    #[test]
    fn full_sync_replaces_everything() {
        let mut state = State::in_memory().unwrap();
        state
            .apply_remote("a", &[(1, set(&["x"])), (2, set(&["y"]))], 9)
            .unwrap();
        state.replace_remote("a", &[(2, set(&["z"]))], 4).unwrap();
        assert_eq!(state.remote_tags("a", 1).unwrap(), set(&[]));
        assert_eq!(state.remote_tags("a", 2).unwrap(), set(&["z"]));
        assert_eq!(state.revision("a").unwrap(), Some(4));
    }

    #[test]
    fn remembers_file_state() {
        let state = State::in_memory().unwrap();
        assert_eq!(state.file_state("a", 1).unwrap(), FileState::default());
        let saved = FileState {
            base: Some(set(&["x"])),
            identity: Some(FileIdentity {
                device: 1,
                inode: 2,
                birth_nanos: None,
            }),
        };
        state.save_file_state("a", 1, &saved).unwrap();
        assert_eq!(state.file_state("a", 1).unwrap(), saved);
        let empty = FileState {
            base: Some(set(&[])),
            identity: None,
        };
        state.save_file_state("a", 1, &empty).unwrap();
        assert_eq!(state.file_state("a", 1).unwrap(), empty);
    }
}
