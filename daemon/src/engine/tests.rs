// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::journal::Journal;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

fn set(tags: &[&str]) -> TagSet {
    tags.iter().map(|tag| tag.to_string()).collect()
}

/// A stateful stand-in for the personal tags app's API.
#[derive(Default)]
struct ServerState {
    tags: HashMap<u64, TagSet>,
    file_revisions: HashMap<u64, u64>,
    revision: u64,
    purged: u64,
    unknown_files: Vec<u64>,
    patches: Vec<(u64, TagSet, TagSet)>,
}

impl ServerState {
    fn change(&mut self, file_id: u64, add: &TagSet, remove: &TagSet) {
        let tags = self.tags.entry(file_id).or_default();
        let before = tags.clone();
        tags.extend(add.iter().cloned());
        tags.retain(|tag| !remove.contains(tag));
        if *tags != before {
            self.revision += 1;
            self.file_revisions.insert(file_id, self.revision);
        }
    }
}

#[derive(Clone, Default)]
struct FakeServer(Arc<Mutex<ServerState>>);

fn ocs(data: serde_json::Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({ "ocs": { "data": data } }))
}

impl Respond for FakeServer {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let mut state = self.0.lock().unwrap();
        if request.method.as_str() == "GET" {
            let query: HashMap<String, String> = request.url.query_pairs().into_owned().collect();
            let since: u64 = query["since"].parse().unwrap();
            let limit: usize = query["limit"].parse().unwrap();
            if since > 0 && since < state.purged {
                return ResponseTemplate::new(410);
            }
            let mut changes: Vec<(u64, u64)> = state
                .file_revisions
                .iter()
                .filter(|(_, revision)| **revision > since)
                .map(|(file_id, revision)| (*file_id, *revision))
                .collect();
            changes.sort_by_key(|(_, revision)| *revision);
            let has_more = changes.len() > limit;
            changes.truncate(limit);
            let next = changes.last().map_or(since, |(_, revision)| *revision);
            let changes: Vec<_> = changes
                .iter()
                .map(|(file_id, revision)| {
                    serde_json::json!({ "fileId": file_id, "revision": revision, "tags": state.tags.get(file_id).cloned().unwrap_or_default() })
                })
                .collect();
            return ocs(serde_json::json!({ "revision": next, "hasMore": has_more, "changes": changes }));
        }
        let file_id: u64 = request.url.path().split('/').nth_back(1).unwrap().parse().unwrap();
        if state.unknown_files.contains(&file_id) {
            return ResponseTemplate::new(404);
        }
        let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
        let add: TagSet = serde_json::from_value(body["add"].clone()).unwrap();
        let remove: TagSet = serde_json::from_value(body["remove"].clone()).unwrap();
        state.patches.push((file_id, add.clone(), remove.clone()));
        state.change(file_id, &add, &remove);
        let revision = state.file_revisions.get(&file_id).copied().unwrap_or_default();
        ocs(serde_json::json!({ "tags": state.tags.get(&file_id).cloned().unwrap_or_default(), "revision": revision }))
    }
}

struct Setup {
    _dir: tempfile::TempDir,
    folder: Folder,
    journal_path: PathBuf,
    server: FakeServer,
    _mock: MockServer,
    client: api::Client,
    state: State,
}

impl Setup {
    async fn new(files: &[(&str, u64)]) -> Option<Self> {
        let dir = tempfile::tempdir().unwrap();
        if !local::is_supported(dir.path(), Format::Xdg) {
            eprintln!("skipping: no user extended attributes in {}", dir.path().display());
            return None;
        }
        let local_path = dir.path().join("Nextcloud");
        std::fs::create_dir(&local_path).unwrap();
        for (name, _) in files {
            std::fs::write(local_path.join(name), b"content").unwrap();
        }
        let journal_path = local_path.join(".sync_test.db");
        let rows: Vec<(String, String)> = files
            .iter()
            .map(|(name, id)| (name.to_string(), format!("{id:08}ocinstance")))
            .collect();
        let rows: Vec<(&str, &str, i64, &str)> = rows
            .iter()
            .map(|(name, id)| (name.as_str(), id.as_str(), 0, "etag"))
            .collect();
        crate::journal::tests::create(&journal_path, &rows);

        let mock = MockServer::start().await;
        let server = FakeServer::default();
        Mock::given(method("GET"))
            .and(path("/ocs/v2.php/apps/personal_tags/api/v1/changes"))
            .respond_with(server.clone())
            .mount(&mock)
            .await;
        Mock::given(method("PATCH"))
            .and(path_regex(r"^/ocs/v2.php/apps/personal_tags/api/v1/files/\d+/tags$"))
            .respond_with(server.clone())
            .mount(&mock)
            .await;
        let client = api::Client::new(&mock.uri(), "alice", "pw").unwrap();
        let folder = Folder {
            account: "alice@test".into(),
            local_path,
            format: Format::Xdg,
            strict: false,
        };
        Some(Self {
            _dir: dir,
            folder,
            journal_path,
            server,
            _mock: mock,
            client,
            state: State::in_memory().unwrap(),
        })
    }

    fn entry(&self, name: &str) -> JournalEntry {
        Journal::open(&self.journal_path).unwrap().entry(name).unwrap().unwrap()
    }

    fn local(&self, name: &str) -> TagSet {
        local::read(&self.folder.absolute(name), Format::Xdg).unwrap()
    }

    fn set_local(&self, name: &str, tags: &[&str]) {
        local::write(&self.folder.absolute(name), &set(tags), Format::Xdg).unwrap();
    }

    fn remote(&self, file_id: u64) -> TagSet {
        self.server
            .0
            .lock()
            .unwrap()
            .tags
            .get(&file_id)
            .cloned()
            .unwrap_or_default()
    }

    fn set_remote(&self, file_id: u64, add: &[&str], remove: &[&str]) {
        self.server.0.lock().unwrap().change(file_id, &set(add), &set(remove));
    }

    fn patches(&self) -> usize {
        self.server.0.lock().unwrap().patches.len()
    }

    async fn pull(&mut self) -> Vec<u64> {
        pull(&self.folder.account, &self.client, &mut self.state).await.unwrap()
    }

    async fn sync(&mut self, name: &str) -> Outcome {
        self.pull().await;
        let entry = self.entry(name);
        reconcile_file(&self.folder, &entry, &self.client, &self.state, &|_| false)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn first_run_unites_both_sides() {
    let Some(mut setup) = Setup::new(&[("a.txt", 11)]).await else {
        return;
    };
    setup.set_local("a.txt", &["Local", "Both"]);
    setup.set_remote(11, &["Remote", "Both"], &[]);

    let outcome = setup.sync("a.txt").await;

    assert_eq!(
        outcome,
        Outcome::Synced {
            uploaded: true,
            wrote_local: true
        }
    );
    assert_eq!(setup.local("a.txt"), set(&["Both", "Local", "Remote"]));
    assert_eq!(setup.remote(11), set(&["Both", "Local", "Remote"]));
    assert_eq!(
        setup.state.file_state(&setup.folder.account, 11).unwrap().base,
        Some(set(&["Both", "Local", "Remote"]))
    );

    assert_eq!(setup.sync("a.txt").await, Outcome::Unchanged);
}

#[tokio::test]
async fn changes_on_either_side_propagate() {
    let Some(mut setup) = Setup::new(&[("a.txt", 11)]).await else {
        return;
    };
    setup.set_local("a.txt", &["one", "two"]);
    setup.sync("a.txt").await;

    setup.set_local("a.txt", &["one", "three"]);
    assert_eq!(
        setup.sync("a.txt").await,
        Outcome::Synced {
            uploaded: true,
            wrote_local: false
        }
    );
    assert_eq!(setup.remote(11), set(&["one", "three"]));

    setup.set_remote(11, &["four"], &["one"]);
    assert_eq!(
        setup.sync("a.txt").await,
        Outcome::Synced {
            uploaded: false,
            wrote_local: true
        }
    );
    assert_eq!(setup.local("a.txt"), set(&["four", "three"]));
    assert_eq!(setup.sync("a.txt").await, Outcome::Unchanged);
}

#[tokio::test]
async fn replaced_file_gets_its_tags_back() {
    let Some(mut setup) = Setup::new(&[("a.txt", 11)]).await else {
        return;
    };
    setup.set_local("a.txt", &["a", "b"]);
    setup.sync("a.txt").await;

    // A download writes a new file and renames it over the old one, dropping the attribute.
    let path = setup.folder.absolute("a.txt");
    let temp = setup.folder.absolute(".a.txt.~1234abcd");
    std::fs::write(&temp, b"new content").unwrap();
    std::fs::rename(&temp, &path).unwrap();
    let patches = setup.patches();

    assert_eq!(
        setup.sync("a.txt").await,
        Outcome::Synced {
            uploaded: false,
            wrote_local: true
        }
    );
    assert_eq!(setup.local("a.txt"), set(&["a", "b"]));
    assert_eq!(setup.remote(11), set(&["a", "b"]));
    assert_eq!(setup.patches(), patches, "nothing was removed on the server");
    assert_eq!(setup.sync("a.txt").await, Outcome::Unchanged);
}

#[tokio::test]
async fn replaced_file_that_kept_its_tags_follows_normal_rules() {
    let Some(mut setup) = Setup::new(&[("a.txt", 11)]).await else {
        return;
    };
    setup.set_local("a.txt", &["a", "b"]);
    setup.sync("a.txt").await;

    let path = setup.folder.absolute("a.txt");
    let temp = setup.folder.absolute(".a.txt.~tmp");
    std::fs::write(&temp, b"new").unwrap();
    local::write(&temp, &set(&["a", "b"]), Format::Xdg).unwrap();
    std::fs::rename(&temp, &path).unwrap();
    setup.set_remote(11, &[], &["b"]);

    setup.sync("a.txt").await;
    assert_eq!(setup.local("a.txt"), set(&["a"]));
}

#[tokio::test]
async fn busy_files_are_deferred_without_requests() {
    let Some(mut setup) = Setup::new(&[("a.txt", 11)]).await else {
        return;
    };
    setup.set_local("a.txt", &["x"]);
    setup.pull().await;
    let entry = setup.entry("a.txt");

    let outcome = reconcile_file(&setup.folder, &entry, &setup.client, &setup.state, &|_| true)
        .await
        .unwrap();

    assert_eq!(outcome, Outcome::Deferred("the desktop client is syncing it"));
    assert_eq!(setup.patches(), 0);
    assert_eq!(
        setup.state.file_state(&setup.folder.account, 11).unwrap(),
        FileState::default()
    );
}

#[tokio::test]
async fn unknown_file_on_the_server_is_skipped_and_nothing_recorded() {
    let Some(mut setup) = Setup::new(&[("a.txt", 11)]).await else {
        return;
    };
    setup.server.0.lock().unwrap().unknown_files.push(11);
    setup.set_local("a.txt", &["x"]);

    assert_eq!(
        setup.sync("a.txt").await,
        Outcome::Skipped("the server does not know the file")
    );
    assert_eq!(setup.state.file_state(&setup.folder.account, 11).unwrap().base, None);
    assert_eq!(setup.local("a.txt"), set(&["x"]));
}

#[tokio::test]
async fn server_errors_keep_the_base_for_a_retry() {
    let Some(mut setup) = Setup::new(&[("a.txt", 11)]).await else {
        return;
    };
    setup.set_local("a.txt", &["x"]);
    setup.pull().await;
    let entry = setup.entry("a.txt");
    let broken = api::Client::new("http://127.0.0.1:9", "alice", "pw").unwrap();

    assert!(
        reconcile_file(&setup.folder, &entry, &broken, &setup.state, &|_| false)
            .await
            .is_err()
    );
    assert_eq!(setup.state.file_state(&setup.folder.account, 11).unwrap().base, None);

    assert_eq!(
        setup.sync("a.txt").await,
        Outcome::Synced {
            uploaded: true,
            wrote_local: false
        }
    );
}

#[tokio::test]
async fn tags_the_platform_cannot_store_stay_on_the_server() {
    let Some(mut setup) = Setup::new(&[("a.txt", 11)]).await else {
        return;
    };
    setup.set_remote(11, &["a,b", " padded", "plain"], &[]);

    setup.sync("a.txt").await;
    assert_eq!(setup.local("a.txt"), set(&["plain"]));

    setup.set_local("a.txt", &["plain", "added"]);
    setup.sync("a.txt").await;
    assert_eq!(setup.remote(11), set(&[" padded", "a,b", "added", "plain"]));
    assert_eq!(setup.sync("a.txt").await, Outcome::Unchanged);
}

#[tokio::test]
async fn purged_revisions_trigger_a_full_resync() {
    let Some(mut setup) = Setup::new(&[("a.txt", 11), ("b.txt", 12)]).await else {
        return;
    };
    setup.set_remote(11, &["x"], &[]);
    assert_eq!(setup.pull().await, vec![11]);

    setup.set_remote(12, &["y"], &[]);
    {
        let mut server = setup.server.0.lock().unwrap();
        server.purged = server.revision + 1;
    }
    let mut changed = setup.pull().await;
    changed.sort();
    assert_eq!(changed, vec![11, 12]);
    assert_eq!(setup.state.remote_tags(&setup.folder.account, 12).unwrap(), set(&["y"]));
}

#[tokio::test]
async fn pull_pages_through_large_feeds() {
    let Some(mut setup) = Setup::new(&[]).await else { return };
    for file_id in 1..=1200 {
        setup.set_remote(file_id, &["t"], &[]);
    }
    assert_eq!(setup.pull().await.len(), 1200);
    assert_eq!(setup.state.revision(&setup.folder.account).unwrap(), Some(1200));
    setup.set_remote(5, &["u"], &[]);
    assert_eq!(setup.pull().await, vec![5]);
}

#[tokio::test]
async fn strict_mode_waits_before_uploading_removals() {
    let Some(mut setup) = Setup::new(&[("a.txt", 11)]).await else {
        return;
    };
    setup.set_local("a.txt", &["a", "b"]);
    setup.sync("a.txt").await;
    setup.folder.strict = true;

    setup.set_local("a.txt", &["a"]);
    // The file's modification time does not match the record, and it changed just now.
    assert_eq!(
        setup.sync("a.txt").await,
        Outcome::Deferred("strict mode: waiting until the file is settled")
    );
    assert_eq!(setup.remote(11), set(&["a", "b"]));

    // Additions are not held back.
    setup.set_local("a.txt", &["a", "b", "c"]);
    assert_eq!(
        setup.sync("a.txt").await,
        Outcome::Synced {
            uploaded: true,
            wrote_local: false
        }
    );
}

#[test]
fn relative_paths() {
    let folder = Folder {
        account: String::new(),
        local_path: "/n".into(),
        format: Format::Xdg,
        strict: false,
    };
    assert_eq!(folder.relative(Path::new("/n/dir/a.txt")).as_deref(), Some("dir/a.txt"));
    assert_eq!(folder.relative(Path::new("/n")), None);
    assert_eq!(folder.relative(Path::new("/other/a.txt")), None);
    assert_eq!(folder.absolute("dir/a.txt"), PathBuf::from("/n/dir/a.txt"));
}
