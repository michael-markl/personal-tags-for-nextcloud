// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! notify_push: the server announces tag changes over a WebSocket.
//!
//! After connecting, the client sends its user name and password as two text messages. The server
//! answers `authenticated` and then sends messages such as `personal_tags_changed {"revision": 12}`.

use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushEvent {
    Authenticated,
    /// Tags changed; the revision is the server's latest, if given.
    TagsChanged(Option<u64>),
    /// The server refused the credentials; reconnecting will not help.
    InvalidCredentials,
    Other,
}

pub fn parse(text: &str, tag_message: &str) -> PushEvent {
    if text == "authenticated" {
        return PushEvent::Authenticated;
    }
    if text.starts_with("err: Invalid credentials") {
        return PushEvent::InvalidCredentials;
    }
    let (name, body) = text.split_once(' ').unwrap_or((text, ""));
    if name != tag_message {
        return PushEvent::Other;
    }
    let revision = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|body| body["revision"].as_u64());
    PushEvent::TagsChanged(revision)
}

/// Connects and forwards tag change events, reconnecting while `sender` is open.
pub async fn listen(url: String, user: String, password: String, tag_message: String, sender: mpsc::Sender<PushEvent>) {
    let mut delay = Duration::from_secs(1);
    loop {
        match connect_and_read(&url, &user, &password, &tag_message, &sender).await {
            Ok(Some(PushEvent::InvalidCredentials)) => {
                tracing::warn!("notify_push refused the credentials, relying on polling");
                return;
            }
            Ok(_) => delay = Duration::from_secs(1),
            Err(error) => tracing::debug!(%url, %error, "notify_push not reachable"),
        }
        if sender.is_closed() {
            return;
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(Duration::from_secs(300));
    }
}

async fn connect_and_read(
    url: &str,
    user: &str,
    password: &str,
    tag_message: &str,
    sender: &mpsc::Sender<PushEvent>,
) -> Result<Option<PushEvent>, tokio_tungstenite::tungstenite::Error> {
    let (mut socket, _) = tokio_tungstenite::connect_async(url).await?;
    socket.send(Message::text(user)).await?;
    socket.send(Message::text(password)).await?;
    while let Some(message) = socket.next().await {
        let Message::Text(text) = message? else { continue };
        match parse(text.as_str(), tag_message) {
            PushEvent::InvalidCredentials => return Ok(Some(PushEvent::InvalidCredentials)),
            PushEvent::Other => {}
            event => {
                if sender.send(event).await.is_err() {
                    return Ok(None);
                }
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_messages() {
        assert_eq!(
            parse("authenticated", "personal_tags_changed"),
            PushEvent::Authenticated
        );
        assert_eq!(
            parse(r#"personal_tags_changed {"revision":12}"#, "personal_tags_changed"),
            PushEvent::TagsChanged(Some(12))
        );
        assert_eq!(
            parse("personal_tags_changed", "personal_tags_changed"),
            PushEvent::TagsChanged(None)
        );
        assert_eq!(
            parse("personal_tags_changed {bad", "personal_tags_changed"),
            PushEvent::TagsChanged(None)
        );
        assert_eq!(parse("notify_file", "personal_tags_changed"), PushEvent::Other);
        assert_eq!(
            parse("err: Invalid credentials", "personal_tags_changed"),
            PushEvent::InvalidCredentials
        );
    }

    #[tokio::test]
    async fn authenticates_and_forwards_tag_changes() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
            let user = socket.next().await.unwrap().unwrap();
            let password = socket.next().await.unwrap().unwrap();
            assert_eq!(user.into_text().unwrap().as_str(), "alice");
            assert_eq!(password.into_text().unwrap().as_str(), "secret");
            socket.send(Message::text("authenticated")).await.unwrap();
            socket.send(Message::text("notify_file")).await.unwrap();
            socket
                .send(Message::text(r#"personal_tags_changed {"revision":7}"#))
                .await
                .unwrap();
            socket.next().await;
        });

        let (sender, mut receiver) = mpsc::channel(4);
        let client = tokio::spawn(listen(
            format!("ws://{address}"),
            "alice".into(),
            "secret".into(),
            "personal_tags_changed".into(),
            sender,
        ));

        assert_eq!(receiver.recv().await, Some(PushEvent::Authenticated));
        assert_eq!(receiver.recv().await, Some(PushEvent::TagsChanged(Some(7))));
        drop(receiver);
        client.abort();
        server.abort();
    }
}
