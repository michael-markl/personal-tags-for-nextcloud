// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Read-only access to a sync folder's database (`.sync_*.db`), which maps local paths to the
//! server's file IDs.
//!
//! The format is internal to the desktop client. The reader checks the columns it relies on and
//! refuses a database it does not recognize instead of guessing.

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

/// The desktop client's item types (`ItemType` in its `csync.h`).
const ITEM_FILE: i64 = 0;
const ITEM_DIRECTORY: i64 = 2;

const REQUIRED_COLUMNS: [&str; 6] = ["path", "fileid", "type", "md5", "modtime", "filesize"];

/// A file or folder as the desktop client last synced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntry {
    /// Path relative to the sync folder, with `/` separators.
    pub path: String,
    /// The Nextcloud file ID: the numeric prefix of the server's `oc:id`.
    pub file_id: u64,
    pub etag: String,
    pub is_directory: bool,
    pub modtime: i64,
    pub size: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    #[error("the sync database has an unknown format (missing column {0})")]
    UnknownFormat(String),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
}

pub struct Journal {
    connection: Connection,
    has_e2e_column: bool,
}

impl Journal {
    /// Opens the database read-only and checks that it has the expected columns.
    pub fn open(path: &Path) -> Result<Self, JournalError> {
        let connection =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        // The desktop client may hold a write lock; with a rollback journal readers then wait.
        connection.busy_timeout(Duration::from_secs(10))?;
        let columns: Vec<String> = connection
            .prepare("SELECT name FROM pragma_table_info('metadata')")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        if let Some(missing) = REQUIRED_COLUMNS
            .iter()
            .find(|column| !columns.iter().any(|name| name == *column))
        {
            return Err(JournalError::UnknownFormat(missing.to_string()));
        }
        let has_e2e_column = columns.iter().any(|name| name == "isE2eEncrypted");
        Ok(Self {
            connection,
            has_e2e_column,
        })
    }

    /// All files and folders whose tags the daemon synchronizes, keyed by path.
    ///
    /// Left out: symbolic links, virtual files, end-to-end encrypted items and entries without a
    /// file ID (not yet uploaded).
    pub fn entries(&self) -> Result<HashMap<String, JournalEntry>, JournalError> {
        let e2e_filter = if self.has_e2e_column {
            "AND COALESCE(isE2eEncrypted, 0) = 0"
        } else {
            ""
        };
        let sql = format!(
            "SELECT path, fileid, type, md5, modtime, filesize FROM metadata WHERE type IN (?1, ?2) {e2e_filter}"
        );
        let mut statement = self.connection.prepare(&sql)?;
        let rows = statement.query_map([ITEM_FILE, ITEM_DIRECTORY], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, Option<i64>>(5)?,
            ))
        })?;
        let mut entries = HashMap::new();
        for row in rows {
            let (path, file_id, item_type, etag, modtime, size) = row?;
            let Some(file_id) = file_id.as_deref().and_then(numeric_file_id) else {
                continue;
            };
            entries.insert(
                path.clone(),
                JournalEntry {
                    path,
                    file_id,
                    etag: etag.unwrap_or_default(),
                    is_directory: item_type == ITEM_DIRECTORY,
                    modtime: modtime.unwrap_or_default(),
                    size: size.unwrap_or_default(),
                },
            );
        }
        Ok(entries)
    }

    /// The entry for one path, if the daemon synchronizes its tags.
    pub fn entry(&self, path: &str) -> Result<Option<JournalEntry>, JournalError> {
        let e2e_filter = if self.has_e2e_column {
            "AND COALESCE(isE2eEncrypted, 0) = 0"
        } else {
            ""
        };
        let sql = format!(
            "SELECT fileid, type, md5, modtime, filesize FROM metadata WHERE path = ?1 AND type IN (?2, ?3) {e2e_filter}"
        );
        let row = self
            .connection
            .query_row(&sql, rusqlite::params![path, ITEM_FILE, ITEM_DIRECTORY], |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                ))
            })
            .optional()?;
        Ok(row.and_then(|(file_id, item_type, etag, modtime, size)| {
            Some(JournalEntry {
                path: path.to_string(),
                file_id: file_id.as_deref().and_then(numeric_file_id)?,
                etag: etag.unwrap_or_default(),
                is_directory: item_type == ITEM_DIRECTORY,
                modtime: modtime.unwrap_or_default(),
                size: size.unwrap_or_default(),
            })
        }))
    }
}

/// The file ID in an `oc:id`: the digits before the instance ID.
pub fn numeric_file_id(oc_id: &str) -> Option<u64> {
    let digits: String = oc_id.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|id| *id > 0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Creates a database with the desktop client's `metadata` table (relevant columns).
    pub(crate) fn create(path: &Path, rows: &[(&str, &str, i64, &str)]) {
        let connection = Connection::open(path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE metadata(phash INTEGER(8), pathlen INTEGER, path VARCHAR(4096), inode INTEGER, uid INTEGER,
                 gid INTEGER, mode INTEGER, modtime INTEGER(8), type INTEGER, md5 VARCHAR(32), fileid VARCHAR(128),
                 remotePerm VARCHAR(128), filesize BIGINT, isE2eEncrypted INTEGER, PRIMARY KEY(phash));",
            )
            .unwrap();
        for (index, (path, file_id, item_type, etag)) in rows.iter().enumerate() {
            connection
                .execute(
                    "INSERT INTO metadata(phash, path, type, md5, fileid, modtime, filesize, isE2eEncrypted) VALUES (?1, ?2, ?3, ?4, ?5, 1700000000, 5, 0)",
                    rusqlite::params![index as i64, path, item_type, etag, file_id],
                )
                .unwrap();
        }
    }

    #[test]
    fn maps_paths_to_file_ids() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(".sync_test.db");
        create(
            &db,
            &[
                ("a.txt", "00000123ocabc", 0, "e1"),
                ("dir", "00000124ocabc", 2, "e2"),
                ("link", "00000125ocabc", 1, "e3"),
                ("virtual.txt.nextcloud", "00000126ocabc", 4, "e4"),
                ("pending.txt", "", 0, ""),
            ],
        );
        let journal = Journal::open(&db).unwrap();
        let entries = journal.entries().unwrap();

        assert_eq!(entries.len(), 2);
        assert_eq!(entries["a.txt"].file_id, 123);
        assert_eq!(entries["a.txt"].etag, "e1");
        assert!(entries["dir"].is_directory);
        assert_eq!(journal.entry("a.txt").unwrap().unwrap().file_id, 123);
        assert_eq!(journal.entry("link").unwrap(), None);
        assert_eq!(journal.entry("missing").unwrap(), None);
    }

    #[test]
    fn leaves_out_encrypted_items() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(".sync_test.db");
        create(&db, &[("secret", "00000200ocabc", 2, "e")]);
        Connection::open(&db)
            .unwrap()
            .execute("UPDATE metadata SET isE2eEncrypted = 2", [])
            .unwrap();
        assert!(Journal::open(&db).unwrap().entries().unwrap().is_empty());
    }

    #[test]
    fn refuses_an_unknown_format() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(".sync_test.db");
        Connection::open(&db)
            .unwrap()
            .execute_batch("CREATE TABLE metadata(path TEXT, type INTEGER);")
            .unwrap();
        assert!(matches!(Journal::open(&db), Err(JournalError::UnknownFormat(column)) if column == "fileid"));
    }

    #[test]
    fn opening_never_writes() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(".sync_test.db");
        create(&db, &[("a", "1oc", 0, "e")]);
        let before = std::fs::read(&db).unwrap();
        let journal = Journal::open(&db).unwrap();
        journal.entries().unwrap();
        drop(journal);
        assert_eq!(std::fs::read(&db).unwrap(), before);
    }

    #[test]
    fn extracts_numeric_file_ids() {
        assert_eq!(numeric_file_id("00000123ocqwerty"), Some(123));
        assert_eq!(numeric_file_id("42"), Some(42));
        assert_eq!(numeric_file_id("oc123"), None);
        assert_eq!(numeric_file_id(""), None);
        assert_eq!(numeric_file_id("0000000ocx"), None);
    }
}
