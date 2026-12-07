// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Client for the personal tags app's OCS API.

use crate::tags::TagSet;
use reqwest::StatusCode;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::time::Duration;

/// The API version this daemon speaks.
pub const API_VERSION: u64 = 1;

/// The largest page the server accepts.
pub const PAGE_SIZE: u32 = 500;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    /// The file does not exist or the user cannot access it.
    #[error("file not found")]
    NotFound,
    /// The requested revision is older than purged records; sync again from revision 0.
    #[error("revision purged")]
    Gone,
    #[error("the server refused the credentials")]
    Unauthorized,
    #[error("unexpected HTTP status {0}")]
    Status(StatusCode),
    #[error(transparent)]
    Transport(#[from] reqwest::Error),
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct PersonalTags {
    pub tags: TagSet,
    pub revision: u64,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub file_id: u64,
    pub revision: u64,
    pub tags: TagSet,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChangesPage {
    /// The revision to request the next page from.
    pub revision: u64,
    pub has_more: bool,
    pub changes: Vec<Change>,
}

/// What the server offers, from its capabilities.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// The personal tags app's API version; `None` if the app is not enabled.
    pub api_version: Option<u64>,
    /// The notify_push WebSocket, if notify_push is installed.
    pub push_websocket: Option<String>,
    /// The notify_push message the app sends on tag changes.
    pub push_message: Option<String>,
}

#[derive(Deserialize)]
struct Ocs<T> {
    ocs: OcsBody<T>,
}

#[derive(Deserialize)]
struct OcsBody<T> {
    data: T,
}

#[derive(Clone)]
pub struct Client {
    base: String,
    user: String,
    password: String,
    http: reqwest::Client,
}

impl Client {
    /// A client for the server at `server_url`, logging in with an app password.
    pub fn new(server_url: &str, user: &str, password: &str) -> Result<Self, ApiError> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("personal-tags-daemon/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self {
            base: server_url.trim_end_matches('/').to_string(),
            user: user.to_string(),
            password: password.to_string(),
            http,
        })
    }

    pub fn user(&self) -> &str {
        &self.user
    }

    pub fn password(&self) -> &str {
        &self.password
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.http
            .request(method, format!("{}/ocs/v2.php{path}", self.base))
            .basic_auth(&self.user, Some(&self.password))
            .header("OCS-APIRequest", "true")
            .header("Accept", "application/json")
    }

    async fn send<T: DeserializeOwned>(&self, request: reqwest::RequestBuilder) -> Result<T, ApiError> {
        let response = request.send().await?;
        match response.status() {
            status if status.is_success() => Ok(response.json::<Ocs<T>>().await?.ocs.data),
            StatusCode::NOT_FOUND => Err(ApiError::NotFound),
            StatusCode::GONE => Err(ApiError::Gone),
            StatusCode::UNAUTHORIZED => Err(ApiError::Unauthorized),
            status => Err(ApiError::Status(status)),
        }
    }

    pub async fn capabilities(&self) -> Result<Capabilities, ApiError> {
        let value: serde_json::Value = self
            .send(self.request(reqwest::Method::GET, "/cloud/capabilities"))
            .await?;
        let capabilities = &value["capabilities"];
        Ok(Capabilities {
            api_version: capabilities["personal_tags"]["api-version"].as_u64(),
            push_websocket: capabilities["notify_push"]["endpoints"]["websocket"]
                .as_str()
                .map(str::to_string),
            push_message: capabilities["personal_tags"]["push-message"]
                .as_str()
                .map(str::to_string),
        })
    }

    /// The ID of the logged-in user.
    pub async fn user_id(&self) -> Result<String, ApiError> {
        #[derive(Deserialize)]
        struct User {
            id: String,
        }
        Ok(self
            .send::<User>(self.request(reqwest::Method::GET, "/cloud/user"))
            .await?
            .id)
    }

    /// One page of the change feed after `since`.
    pub async fn changes(&self, since: u64) -> Result<ChangesPage, ApiError> {
        let request = self
            .request(reqwest::Method::GET, "/apps/personal_tags/api/v1/changes")
            .query(&[("since", since.to_string()), ("limit", PAGE_SIZE.to_string())]);
        self.send(request).await
    }

    pub async fn personal_tags(&self, file_id: u64) -> Result<PersonalTags, ApiError> {
        self.send(self.request(
            reqwest::Method::GET,
            &format!("/apps/personal_tags/api/v1/files/{file_id}/tags"),
        ))
        .await
    }

    /// Adds and removes tags atomically on the server; returns the resulting tags.
    pub async fn change_tags(&self, file_id: u64, add: &TagSet, remove: &TagSet) -> Result<PersonalTags, ApiError> {
        let request = self
            .request(
                reqwest::Method::PATCH,
                &format!("/apps/personal_tags/api/v1/files/{file_id}/tags"),
            )
            .json(&serde_json::json!({ "add": add, "remove": remove }));
        self.send(request).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{basic_auth, body_json, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn ocs(data: serde_json::Value) -> ResponseTemplate {
        ResponseTemplate::new(200)
            .set_body_json(serde_json::json!({ "ocs": { "meta": { "status": "ok" }, "data": data } }))
    }

    fn set(tags: &[&str]) -> TagSet {
        tags.iter().map(|tag| tag.to_string()).collect()
    }

    #[tokio::test]
    async fn sends_authenticated_ocs_requests() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/ocs/v2.php/apps/personal_tags/api/v1/changes"))
            .and(query_param("since", "7"))
            .and(query_param("limit", "500"))
            .and(basic_auth("alice", "app-password"))
            .and(header("OCS-APIRequest", "true"))
            .respond_with(ocs(serde_json::json!({
                "revision": 9, "hasMore": false,
                "changes": [{ "fileId": 12, "revision": 9, "tags": ["b", "a"] }]
            })))
            .mount(&server)
            .await;

        let client = Client::new(&format!("{}/", server.uri()), "alice", "app-password").unwrap();
        let page = client.changes(7).await.unwrap();

        assert_eq!(page.revision, 9);
        assert_eq!(
            page.changes,
            vec![Change {
                file_id: 12,
                revision: 9,
                tags: set(&["a", "b"])
            }]
        );
    }

    #[tokio::test]
    async fn sends_only_additions_and_removals() {
        let server = MockServer::start().await;
        Mock::given(method("PATCH"))
            .and(path("/ocs/v2.php/apps/personal_tags/api/v1/files/5/tags"))
            .and(body_json(serde_json::json!({ "add": ["new"], "remove": ["old"] })))
            .respond_with(ocs(serde_json::json!({ "tags": ["keep", "new"], "revision": 3 })))
            .mount(&server)
            .await;

        let client = Client::new(&server.uri(), "alice", "pw").unwrap();
        let result = client.change_tags(5, &set(&["new"]), &set(&["old"])).await.unwrap();
        assert_eq!(
            result,
            PersonalTags {
                tags: set(&["keep", "new"]),
                revision: 3
            }
        );
    }

    #[tokio::test]
    async fn maps_error_statuses() {
        let server = MockServer::start().await;
        Mock::given(path("/ocs/v2.php/apps/personal_tags/api/v1/files/1/tags"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        Mock::given(path("/ocs/v2.php/apps/personal_tags/api/v1/changes"))
            .respond_with(ResponseTemplate::new(410))
            .mount(&server)
            .await;
        Mock::given(path("/ocs/v2.php/cloud/user"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        Mock::given(path("/ocs/v2.php/apps/personal_tags/api/v1/files/2/tags"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;

        let client = Client::new(&server.uri(), "alice", "pw").unwrap();
        assert!(matches!(client.personal_tags(1).await, Err(ApiError::NotFound)));
        assert!(matches!(client.changes(1).await, Err(ApiError::Gone)));
        assert!(matches!(client.user_id().await, Err(ApiError::Unauthorized)));
        assert!(matches!(
            client.personal_tags(2).await,
            Err(ApiError::Status(StatusCode::SERVICE_UNAVAILABLE))
        ));
    }

    #[tokio::test]
    async fn reads_capabilities() {
        let server = MockServer::start().await;
        Mock::given(path("/ocs/v2.php/cloud/capabilities"))
            .respond_with(ocs(serde_json::json!({ "capabilities": {
                "personal_tags": { "api-version": 1, "notify-push": true, "push-message": "personal_tags_changed" },
                "notify_push": { "endpoints": { "websocket": "wss://cloud.example/push/ws" } }
            }})))
            .mount(&server)
            .await;

        let capabilities = Client::new(&server.uri(), "a", "b")
            .unwrap()
            .capabilities()
            .await
            .unwrap();
        assert_eq!(capabilities.api_version, Some(1));
        assert_eq!(
            capabilities.push_websocket.as_deref(),
            Some("wss://cloud.example/push/ws")
        );
        assert_eq!(capabilities.push_message.as_deref(), Some("personal_tags_changed"));
    }

    #[tokio::test]
    async fn missing_app_has_no_api_version() {
        let server = MockServer::start().await;
        Mock::given(path("/ocs/v2.php/cloud/capabilities"))
            .respond_with(ocs(serde_json::json!({ "capabilities": { "core": {} } })))
            .mount(&server)
            .await;
        let capabilities = Client::new(&server.uri(), "a", "b")
            .unwrap()
            .capabilities()
            .await
            .unwrap();
        assert_eq!(capabilities, Capabilities::default());
    }
}
