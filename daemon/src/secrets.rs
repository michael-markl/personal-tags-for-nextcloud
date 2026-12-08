// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Storage of app passwords: the system keyring in production, memory in tests.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

const SERVICE: &str = "personal-tags-daemon";

/// An app password and the login name it was created for.
///
/// Nextcloud accepts an app password only with that login name, which can differ from the user ID
/// (for example an e-mail address).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StoredLogin {
    pub login: String,
    pub password: String,
}

impl StoredLogin {
    pub fn encode(&self) -> String {
        serde_json::to_string(self).expect("two strings always serialize")
    }

    /// Reads a stored secret. A plain password, as stored by earlier versions, is paired with
    /// `default_login`.
    pub fn decode(secret: &str, default_login: &str) -> Self {
        serde_json::from_str(secret).unwrap_or_else(|_| Self {
            login: default_login.to_string(),
            password: secret.to_string(),
        })
    }
}

pub trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>, String>;
    fn set(&self, account: &str, secret: &str) -> Result<(), String>;
    fn delete(&self, account: &str) -> Result<(), String>;
}

/// The Secret Service on Linux, the Keychain on macOS.
pub struct KeyringStore;

impl SecretStore for KeyringStore {
    fn get(&self, account: &str) -> Result<Option<String>, String> {
        let entry = keyring::Entry::new(SERVICE, account).map_err(|error| error.to_string())?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        keyring::Entry::new(SERVICE, account)
            .and_then(|entry| entry.set_password(secret))
            .map_err(|error| error.to_string())
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(SERVICE, account).map_err(|error| error.to_string())?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}

/// App passwords in a file readable only by its owner, for systems without a keyring.
///
/// Each line is `account<TAB>password`.
pub struct FileStore {
    pub path: PathBuf,
}

impl FileStore {
    fn load(&self) -> Result<HashMap<String, String>, String> {
        use std::os::unix::fs::PermissionsExt;
        let metadata = match std::fs::metadata(&self.path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
            Err(error) => return Err(error.to_string()),
        };
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(format!(
                "{} must be readable by its owner only (chmod 600)",
                self.path.display()
            ));
        }
        let text = std::fs::read_to_string(&self.path).map_err(|error| error.to_string())?;
        Ok(text
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .map(|(account, secret)| (account.to_string(), secret.to_string()))
            .collect())
    }

    fn save(&self, secrets: &HashMap<String, String>) -> Result<(), String> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut text = String::new();
        for (account, secret) in secrets {
            text.push_str(&format!("{account}\t{secret}\n"));
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&self.path)
            .map_err(|error| error.to_string())?;
        file.write_all(text.as_bytes()).map_err(|error| error.to_string())
    }
}

impl SecretStore for FileStore {
    fn get(&self, account: &str) -> Result<Option<String>, String> {
        Ok(self.load()?.remove(account))
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        let mut secrets = self.load()?;
        secrets.insert(account.to_string(), secret.to_string());
        self.save(&secrets)
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        let mut secrets = self.load()?;
        if secrets.remove(account).is_some() {
            self.save(&secrets)?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryStore {
    secrets: Mutex<HashMap<String, String>>,
}

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>, String> {
        Ok(self.secrets.lock().unwrap().get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        self.secrets
            .lock()
            .unwrap()
            .insert(account.to_string(), secret.to_string());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        self.secrets.lock().unwrap().remove(account);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn stored_login_keeps_the_login_name() {
        let stored = StoredLogin {
            login: "michael@example.com".into(),
            password: "app pw".into(),
        };
        assert_eq!(StoredLogin::decode(&stored.encode(), "Michael"), stored);
    }

    #[test]
    fn plain_passwords_use_the_default_login() {
        assert_eq!(
            StoredLogin::decode("legacy-password", "Michael"),
            StoredLogin {
                login: "Michael".into(),
                password: "legacy-password".into()
            }
        );
    }

    #[test]
    fn file_store_round_trips_and_stays_private() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore {
            path: dir.path().join("credentials"),
        };
        assert_eq!(store.get("a").unwrap(), None);
        store.set("alice@https://x", "secret one").unwrap();
        store.set("bob@https://y", "two").unwrap();
        assert_eq!(store.get("alice@https://x").unwrap().as_deref(), Some("secret one"));
        assert_eq!(
            std::fs::metadata(&store.path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        store.delete("alice@https://x").unwrap();
        assert_eq!(store.get("alice@https://x").unwrap(), None);
        assert_eq!(store.get("bob@https://y").unwrap().as_deref(), Some("two"));
    }

    #[test]
    fn file_store_refuses_a_readable_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("credentials");
        std::fs::write(&path, "a\tb\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(FileStore { path }.get("a").is_err());
    }
}
