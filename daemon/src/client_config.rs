// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Nextcloud desktop client's configuration: its accounts and sync folders.
//!
//! The file is written by Qt's `QSettings` in INI format. Accounts live in the `[Accounts]` group as
//! keys like `0\url` and `0\Folders\1\localPath`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The keys and values of one account or folder.
type Values = BTreeMap<String, String>;

/// A sync folder of the desktop client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncFolder {
    /// Absolute local path, without a trailing slash.
    pub local_path: PathBuf,
    /// The folder's sync database, absolute.
    pub journal_path: PathBuf,
    /// The folder's path on the server, starting with `/`.
    pub remote_path: String,
    /// Virtual files are enabled; the daemon does not handle such folders yet.
    pub virtual_files: bool,
    pub paused: bool,
}

/// An account of the desktop client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientAccount {
    pub server_url: String,
    pub user: String,
    pub folders: Vec<SyncFolder>,
}

impl ClientAccount {
    /// A stable identifier for the daemon's own records.
    pub fn key(&self) -> String {
        format!("{}@{}", self.user, self.server_url.trim_end_matches('/'))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("cannot read the desktop client configuration {path}: {source}")]
    Read { path: PathBuf, source: std::io::Error },
}

/// Where the desktop client keeps its configuration on this platform.
pub fn default_path() -> Option<PathBuf> {
    let base = if cfg!(target_os = "macos") {
        directories::BaseDirs::new()?.home_dir().join("Library/Preferences")
    } else {
        directories::BaseDirs::new()?.config_dir().to_path_buf()
    };
    Some(base.join("Nextcloud/nextcloud.cfg"))
}

pub fn load(path: &Path) -> Result<Vec<ClientAccount>, ConfigError> {
    let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(parse(&text))
}

/// Reads the accounts and folders from the configuration text.
///
/// Entries that lack required keys are left out.
pub fn parse(text: &str) -> Vec<ClientAccount> {
    let accounts_group = group(text, "Accounts");

    // account id -> key -> value, and account id -> folder group -> folder id -> key -> value
    let mut accounts: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut folders: BTreeMap<String, BTreeMap<(String, String), Values>> = BTreeMap::new();
    for (key, value) in accounts_group {
        let parts: Vec<&str> = key.split('\\').collect();
        match parts.as_slice() {
            [account, name] => {
                accounts
                    .entry(account.to_string())
                    .or_default()
                    .insert(name.to_string(), value);
            }
            [
                account,
                kind @ ("Folders" | "FoldersWithPlaceholders" | "Multifolders"),
                folder,
                name,
            ] => {
                folders
                    .entry(account.to_string())
                    .or_default()
                    .entry((kind.to_string(), folder.to_string()))
                    .or_default()
                    .insert(name.to_string(), value);
            }
            _ => {}
        }
    }

    accounts
        .into_iter()
        .filter_map(|(id, values)| {
            let server_url = values.get("url").filter(|url| !url.is_empty())?.clone();
            let user = values
                .get("dav_user")
                .or_else(|| values.get("webflow_user"))
                .or_else(|| values.get("http_user"))
                .filter(|user| !user.is_empty())?
                .clone();
            let folders = folders
                .remove(&id)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|((kind, _), values)| folder(&kind, &values))
                .collect();
            Some(ClientAccount {
                server_url,
                user,
                folders,
            })
        })
        .collect()
}

fn folder(kind: &str, values: &BTreeMap<String, String>) -> Option<SyncFolder> {
    let local = values.get("localPath").filter(|path| !path.is_empty())?;
    let local_path = PathBuf::from(local.trim_end_matches('/'));
    let journal = values.get("journalPath").map(String::as_str).unwrap_or_default();
    let journal_path = if journal.is_empty() {
        find_journal(&local_path)?
    } else if Path::new(journal).is_absolute() {
        PathBuf::from(journal)
    } else {
        local_path.join(journal)
    };
    let mut remote_path = values.get("targetPath").cloned().unwrap_or_else(|| "/".into());
    if !remote_path.starts_with('/') {
        remote_path.insert(0, '/');
    }
    let mode = values.get("virtualFilesMode").map(String::as_str).unwrap_or("off");
    Some(SyncFolder {
        local_path,
        journal_path,
        remote_path,
        virtual_files: kind == "FoldersWithPlaceholders" || (mode != "off" && !mode.is_empty()),
        paused: values.get("paused").is_some_and(|paused| paused == "true"),
    })
}

/// The sync database of a folder whose configuration does not name it: the only `.sync_*.db` file.
fn find_journal(local_path: &Path) -> Option<PathBuf> {
    let mut found = std::fs::read_dir(local_path)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(".sync_") && name.ends_with(".db"))
        });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// The key/value pairs of an INI group, with QSettings escaping undone.
fn group(text: &str, name: &str) -> Vec<(String, String)> {
    let header = format!("[{name}]");
    let mut inside = false;
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            inside = line == header;
            continue;
        }
        if !inside || line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            entries.push((key.trim().to_string(), unescape_value(value.trim())));
        }
    }
    entries
}

/// Undoes QSettings' value escaping: optional double quotes and backslash escapes.
fn unescape_value(raw: &str) -> String {
    let mut result = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {}
            '\\' => match chars.next() {
                Some('n') => result.push('\n'),
                Some('t') => result.push('\t'),
                Some('r') => result.push('\r'),
                Some('0') => result.push('\0'),
                Some('x') => {
                    let mut hex = String::new();
                    while let Some(digit) = chars.peek().filter(|digit| digit.is_ascii_hexdigit()) {
                        hex.push(*digit);
                        chars.next();
                    }
                    if let Some(decoded) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        result.push(decoded);
                    }
                }
                Some(other) => result.push(other),
                None => {}
            },
            other => result.push(other),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"[General]
clientVersion=4.0.0

[Accounts]
0\Folders\1\journalPath=.sync_abc123.db
0\Folders\1\localPath=/home/alice/Nextcloud/
0\Folders\1\paused=false
0\Folders\1\targetPath=/
0\Folders\1\virtualFilesMode=off
0\Folders\2\journalPath=.sync_def456.db
0\Folders\2\localPath="/home/alice/Work, Shared/"
0\Folders\2\paused=true
0\Folders\2\targetPath=/Work
0\FoldersWithPlaceholders\3\journalPath=.sync_vfs.db
0\FoldersWithPlaceholders\3\localPath=/home/alice/Virtual/
0\FoldersWithPlaceholders\3\targetPath=/
0\FoldersWithPlaceholders\3\virtualFilesMode=suffix
0\dav_user=alice
0\url=https://cloud.example.com
1\url=https://other.example.org/nextcloud
1\dav_user=bob
2\url=https://incomplete.example
version=13
"#;

    #[test]
    fn reads_accounts_and_folders() {
        let accounts = parse(CONFIG);
        assert_eq!(accounts.len(), 2);

        let alice = &accounts[0];
        assert_eq!(alice.server_url, "https://cloud.example.com");
        assert_eq!(alice.user, "alice");
        assert_eq!(alice.key(), "alice@https://cloud.example.com");
        assert_eq!(alice.folders.len(), 3);

        let home = &alice.folders[0];
        assert_eq!(home.local_path, PathBuf::from("/home/alice/Nextcloud"));
        assert_eq!(
            home.journal_path,
            PathBuf::from("/home/alice/Nextcloud/.sync_abc123.db")
        );
        assert_eq!(home.remote_path, "/");
        assert!(!home.virtual_files && !home.paused);

        let work = &alice.folders[1];
        assert_eq!(work.local_path, PathBuf::from("/home/alice/Work, Shared"));
        assert_eq!(work.remote_path, "/Work");
        assert!(work.paused);

        assert!(alice.folders[2].virtual_files);
        assert!(accounts[1].folders.is_empty());
    }

    #[test]
    fn undoes_qsettings_escaping() {
        assert_eq!(unescape_value(r#""a \"quoted\" \\ path""#), r#"a "quoted" \ path"#);
        assert_eq!(unescape_value(r"caf\xe9"), "café");
        assert_eq!(unescape_value("plain"), "plain");
    }

    #[test]
    fn finds_the_journal_when_the_configuration_does_not_name_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".sync_0123.db"), b"").unwrap();
        let config = format!(
            "[Accounts]\n0\\url=https://x\n0\\dav_user=u\n0\\Folders\\1\\localPath={}\n",
            dir.path().display()
        );
        let folder = &parse(&config)[0].folders[0];
        assert_eq!(folder.journal_path, dir.path().join(".sync_0123.db"));

        std::fs::write(dir.path().join(".sync_4567.db"), b"").unwrap();
        assert!(
            parse(&config)[0].folders.is_empty(),
            "ambiguous journals are not guessed"
        );
    }
}
