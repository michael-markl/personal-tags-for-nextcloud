// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The desktop client's file manager integration socket, which announces which files and folders
//! are being synced.
//!
//! The client broadcasts lines such as `STATUS:SYNC:/home/alice/Nextcloud/a.txt` to every connected
//! listener. The protocol is not formally documented; unknown lines are ignored.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;

/// Where the desktop client listens on this platform, if known.
pub fn default_path() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let containers = directories::BaseDirs::new()?
            .home_dir()
            .join("Library/Group Containers");
        find_mac_socket(&containers)
    } else {
        std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join("Nextcloud/socket"))
    }
}

/// The client's socket on macOS: `s` in its app group container `<team ID>.com.nextcloud.desktopclient`.
///
/// The team ID depends on who signed the client, so the container is searched for. Returns `None`
/// unless exactly one candidate exists.
fn find_mac_socket(containers: &Path) -> Option<PathBuf> {
    let mut candidates = std::fs::read_dir(containers)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .ends_with(".com.nextcloud.desktopclient")
        })
        .map(|entry| entry.path().join("s"))
        .filter(|socket| socket.exists());
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientMessage {
    /// The sync status of a file or folder.
    Status {
        status: String,
        path: PathBuf,
    },
    /// The client registered a sync folder; sent on connect.
    RegisterPath(PathBuf),
    /// Sent on connect and reconnect: forget all statuses.
    Connected,
    Other,
}

pub fn parse(line: &str) -> ClientMessage {
    let line = line.trim_end_matches(['\r', '\n']);
    if let Some(rest) = line.strip_prefix("STATUS:")
        && let Some((status, path)) = rest.split_once(':')
    {
        return ClientMessage::Status {
            status: status.to_string(),
            path: PathBuf::from(path),
        };
    }
    if let Some(path) = line.strip_prefix("REGISTER_PATH:") {
        return ClientMessage::RegisterPath(PathBuf::from(path));
    }
    ClientMessage::Other
}

/// Which paths the desktop client is syncing right now.
#[derive(Debug, Default)]
pub struct SyncActivity {
    syncing: HashSet<PathBuf>,
}

impl SyncActivity {
    /// Applies a message; returns the path that stopped syncing, if any.
    pub fn apply(&mut self, message: &ClientMessage) -> Option<PathBuf> {
        match message {
            ClientMessage::Status { status, path } => {
                if status.starts_with("SYNC") || status.starts_with("NEW") {
                    self.syncing.insert(path.clone());
                    None
                } else {
                    self.syncing.remove(path).then(|| path.clone())
                }
            }
            ClientMessage::Connected => {
                self.syncing.clear();
                None
            }
            _ => None,
        }
    }

    /// Whether the file or one of its folders is being synced.
    pub fn is_busy(&self, path: &Path) -> bool {
        self.syncing.iter().any(|syncing| path.starts_with(syncing))
    }
}

/// Connects to the socket and forwards messages, reconnecting while `sender` is open.
pub async fn listen(path: PathBuf, sender: mpsc::Sender<ClientMessage>) {
    let mut delay = Duration::from_secs(1);
    loop {
        match connect_and_read(&path, &sender).await {
            Ok(()) => delay = Duration::from_secs(1),
            Err(error) => tracing::debug!(socket = %path.display(), %error, "desktop client socket not available"),
        }
        if sender.is_closed() {
            return;
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(Duration::from_secs(60));
    }
}

#[cfg(unix)]
async fn connect_and_read(path: &Path, sender: &mpsc::Sender<ClientMessage>) -> std::io::Result<()> {
    let stream = tokio::net::UnixStream::connect(path).await?;
    tracing::info!(socket = %path.display(), "connected to the desktop client");
    if sender.send(ClientMessage::Connected).await.is_err() {
        return Ok(());
    }
    let mut lines = BufReader::new(stream).lines();
    while let Some(line) = lines.next_line().await? {
        let message = parse(&line);
        if message != ClientMessage::Other && sender.send(message).await.is_err() {
            return Ok(());
        }
    }
    // The client closed the connection (quit or restarted): nothing it reported is current anymore.
    let _ = sender.send(ClientMessage::Connected).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_mac_socket_in_the_app_group_container() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(find_mac_socket(dir.path()), None);
        let container = dir.path().join("ABCDE12345.com.nextcloud.desktopclient");
        std::fs::create_dir(&container).unwrap();
        std::fs::create_dir(dir.path().join("other.app.group")).unwrap();
        assert_eq!(
            find_mac_socket(dir.path()),
            None,
            "the container exists but the client is not running"
        );
        std::fs::write(container.join("s"), b"").unwrap();
        assert_eq!(find_mac_socket(dir.path()), Some(container.join("s")));
        let second = dir.path().join("FGHIJ67890.com.nextcloud.desktopclient");
        std::fs::create_dir(&second).unwrap();
        std::fs::write(second.join("s"), b"").unwrap();
        assert_eq!(
            find_mac_socket(dir.path()),
            None,
            "ambiguous containers are not guessed"
        );
    }

    #[test]
    fn parses_status_lines() {
        assert_eq!(
            parse("STATUS:SYNC:/home/a/Nextcloud/x: y.txt\n"),
            ClientMessage::Status {
                status: "SYNC".into(),
                path: PathBuf::from("/home/a/Nextcloud/x: y.txt")
            }
        );
        assert_eq!(
            parse("REGISTER_PATH:/home/a/Nextcloud"),
            ClientMessage::RegisterPath("/home/a/Nextcloud".into())
        );
        assert_eq!(parse("UPDATE_VIEW:/home/a/Nextcloud"), ClientMessage::Other);
        assert_eq!(parse("garbage"), ClientMessage::Other);
    }

    #[test]
    fn tracks_busy_files_and_folders() {
        let mut activity = SyncActivity::default();
        let status = |status: &str, path: &str| ClientMessage::Status {
            status: status.into(),
            path: path.into(),
        };

        activity.apply(&status("SYNC", "/n/dir"));
        assert!(activity.is_busy(Path::new("/n/dir/a.txt")));
        assert!(!activity.is_busy(Path::new("/n/other.txt")));
        assert!(
            !activity.is_busy(Path::new("/n/dirx/a.txt")),
            "only real ancestors count"
        );

        assert_eq!(activity.apply(&status("OK", "/n/dir")), Some(PathBuf::from("/n/dir")));
        assert!(!activity.is_busy(Path::new("/n/dir/a.txt")));
        assert_eq!(
            activity.apply(&status("OK", "/n/dir")),
            None,
            "only a change is reported"
        );

        activity.apply(&status("NEW+SWM", "/n/new.txt"));
        assert!(activity.is_busy(Path::new("/n/new.txt")));
        activity.apply(&ClientMessage::Connected);
        assert!(!activity.is_busy(Path::new("/n/new.txt")));
    }

    #[tokio::test]
    async fn reads_broadcasts_from_the_client() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("socket");
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        let (sender, mut receiver) = mpsc::channel(16);
        let task = tokio::spawn(listen(path, sender));

        let (mut stream, _) = listener.accept().await.unwrap();
        use tokio::io::AsyncWriteExt;
        stream
            .write_all(b"REGISTER_PATH:/n\nSTATUS:SYNC:/n/a\nUPDATE_VIEW:/n\nSTATUS:OK:/n/a\n")
            .await
            .unwrap();

        assert_eq!(receiver.recv().await, Some(ClientMessage::Connected));
        assert_eq!(receiver.recv().await, Some(ClientMessage::RegisterPath("/n".into())));
        assert_eq!(
            receiver.recv().await,
            Some(ClientMessage::Status {
                status: "SYNC".into(),
                path: "/n/a".into()
            })
        );
        assert_eq!(
            receiver.recv().await,
            Some(ClientMessage::Status {
                status: "OK".into(),
                path: "/n/a".into()
            })
        );
        drop(stream);
        assert_eq!(receiver.recv().await, Some(ClientMessage::Connected));
        drop(receiver);
        task.abort();
    }
}
