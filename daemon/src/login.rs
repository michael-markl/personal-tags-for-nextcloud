// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Nextcloud Login Flow v2: the user confirms in the browser and the daemon receives an app
//! password.

use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    #[error("the server does not offer Login Flow v2 (HTTP {0})")]
    Unsupported(reqwest::StatusCode),
    #[error("the login was not confirmed in time")]
    TimedOut,
    #[error(transparent)]
    Transport(#[from] reqwest::Error),
}

/// Where the user confirms the login, and how to collect the result.
#[derive(Debug, Clone, Deserialize)]
pub struct Flow {
    /// The page to open in the browser.
    pub login: String,
    pub poll: Poll,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Poll {
    pub token: String,
    pub endpoint: String,
}

/// The result of a confirmed login.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Credentials {
    pub server: String,
    pub login_name: String,
    pub app_password: String,
}

fn http() -> Result<reqwest::Client, LoginError> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("personal-tags-daemon/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .build()?)
}

/// Starts a login at the server.
pub async fn start(server_url: &str) -> Result<Flow, LoginError> {
    let response = http()?
        .post(format!("{}/index.php/login/v2", server_url.trim_end_matches('/')))
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(LoginError::Unsupported(response.status()));
    }
    Ok(response.json().await?)
}

/// Waits until the user confirmed the login in the browser.
pub async fn wait(flow: &Flow, interval: Duration, timeout: Duration) -> Result<Credentials, LoginError> {
    let client = http()?;
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let response = client
            .post(&flow.poll.endpoint)
            .form(&[("token", &flow.poll.token)])
            .send()
            .await?;
        // 404 means the login is not confirmed yet.
        if response.status().is_success() {
            return Ok(response.json().await?);
        }
        if tokio::time::Instant::now() + interval > deadline {
            return Err(LoginError::TimedOut);
        }
        tokio::time::sleep(interval).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wiremock::matchers::{body_string, method, path};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    struct ConfirmedOnThirdPoll(AtomicUsize);

    impl Respond for ConfirmedOnThirdPoll {
        fn respond(&self, _: &Request) -> ResponseTemplate {
            if self.0.fetch_add(1, Ordering::SeqCst) < 2 {
                ResponseTemplate::new(404)
            } else {
                ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "server": "https://cloud.example", "loginName": "alice@example.com", "appPassword": "secret"
                }))
            }
        }
    }

    #[tokio::test]
    async fn completes_after_confirmation() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/index.php/login/v2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "poll": { "token": "tok", "endpoint": format!("{}/login/v2/poll", server.uri()) },
                "login": format!("{}/login/v2/flow/abc", server.uri())
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/login/v2/poll"))
            .and(body_string("token=tok"))
            .respond_with(ConfirmedOnThirdPoll(AtomicUsize::new(0)))
            .mount(&server)
            .await;

        let flow = start(&server.uri()).await.unwrap();
        assert!(flow.login.ends_with("/login/v2/flow/abc"));
        let credentials = wait(&flow, Duration::from_millis(10), Duration::from_secs(5))
            .await
            .unwrap();
        assert_eq!(credentials.login_name, "alice@example.com");
        assert_eq!(credentials.app_password, "secret");
    }

    #[tokio::test]
    async fn gives_up_after_the_timeout() {
        let server = MockServer::start().await;
        Mock::given(path("/poll"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let flow = Flow {
            login: String::new(),
            poll: Poll {
                token: "t".into(),
                endpoint: format!("{}/poll", server.uri()),
            },
        };
        assert!(matches!(
            wait(&flow, Duration::from_millis(20), Duration::from_millis(50)).await,
            Err(LoginError::TimedOut)
        ));
    }

    #[tokio::test]
    async fn reports_servers_without_login_flow() {
        let server = MockServer::start().await;
        Mock::given(path("/index.php/login/v2"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        assert!(matches!(start(&server.uri()).await, Err(LoginError::Unsupported(_))));
    }
}
