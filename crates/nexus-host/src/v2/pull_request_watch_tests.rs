//! What a client that follows the watch gets, over a connection. The watch itself is off, and each test puts on its
//! board what a read would.

use std::sync::{Arc, Mutex};

use nexus_desktop_core::settings::Settings;
use nexus_protocol::conformance::AsyncTarget;
use nexus_pull_requests::pull_request::{Check, PullRequestStatus, Review};
use nexus_pull_requests::watch::{News, PullWatch, Remark};
use serde_json::{Value, json};

use super::super::conformance_tests::{Host, on_a_still_clock};
use super::super::watch_tests::{call, frame, made};
use crate::pull_watch::{Heard, PullRequests, Told, WatchSettings};

const PULL: &str = "https://github.com/owner/name/pull/7";

/// The app's settings, kept in memory. The watch is off.
struct Kept(Mutex<Settings>);

impl WatchSettings for Kept {
    fn load(&self) -> Settings {
        self.0.lock().expect("settings").clone()
    }

    fn update(&self, change: &mut dyn FnMut(&mut Settings)) -> Result<Settings, String> {
        let mut settings = self.0.lock().expect("settings");
        change(&mut settings);
        Ok(settings.clone())
    }
}

/// A computer's service with `sessions` and its watch, and an app that said hello.
async fn service(sessions: &[&str]) -> (Host, Arc<PullRequests>) {
    let mut host = made(sessions, json!({})).await;
    host.signs_out();
    let settings = Settings {
        watch_pull_requests: Some(false),
        ..Settings::default()
    };
    let settings = Arc::new(Kept(Mutex::new(settings)));
    let workbench = host.server.api.workbench().clone();
    // A folder with no `gh`, so a read that a change starts ends at once.
    let nowhere = || "/nowhere".to_owned();
    let pulls = PullRequests::start(workbench, host.server.hub.clone(), settings, nowhere);
    host.server
        .local
        .as_ref()
        .expect("the service")
        .set_pull_watch(pulls.clone());
    host.settle().await;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    let hello = frame(&mut host).await;
    let features = hello["hello"]["features"].as_array().expect("features").clone();
    assert!(features.contains(&json!("pullRequestWatch")), "{hello}");
    (host, pulls)
}

fn status() -> PullRequestStatus {
    PullRequestStatus {
        number: 7,
        title: "Faster start".into(),
        url: PULL.into(),
        state: "OPEN".into(),
        draft: false,
        checks: Vec::new(),
        review_decision: None,
        reviews: Vec::new(),
        mergeable: "UNKNOWN".into(),
        host: nexus_workbench::source_host::Host::default(),
        head_branch: String::new(),
        base_branch: String::new(),
        comments: Vec::new(),
    }
}

fn read(session: &str) -> PullWatch {
    PullWatch {
        thread_id: session.into(),
        status: Some(status()),
        pulls: vec![status()],
        watching: true,
        read_at: Some(0),
        ..PullWatch::default()
    }
}

async fn follow(host: &mut Host) -> Value {
    let opened = call(host, "watchPullRequests", json!({})).await;
    assert_eq!(opened["ok"]["sub"], 1, "{opened}");
    let first = frame(host).await;
    assert_eq!(
        (&first["event"], &first["payload"]["reset"]),
        (&json!("pullRequestsChanged"), &json!(true))
    );
    first["payload"].clone()
}

fn ids(payload: &Value) -> Vec<&str> {
    let sessions = payload["sessions"].as_array().expect("sessions");
    sessions
        .iter()
        .filter_map(|session| session["session"].as_str())
        .collect()
}

#[test]
fn an_app_gets_what_was_read_then_each_change_once() {
    on_a_still_clock(async {
        let (mut host, pulls) = service(&["a", "b", "c"]).await;
        pulls.board.keep(&read("a"));
        // A branch with no pull request, and a session this host does not show.
        pulls.board.keep(&PullWatch {
            thread_id: "b".into(),
            problem: Some("no pull requests found".into()),
            ..PullWatch::default()
        });
        pulls.board.keep(&read("gone"));
        let first = follow(&mut host).await;
        assert_eq!(ids(&first), ["a"]);
        let row = &first["sessions"][0];
        assert_eq!((&row["shown"], &row["watching"]), (&json!(PULL), &json!(true)));
        assert_eq!(row["readAt"], "1970-01-01T00:00:00.000Z");
        assert_eq!(row["pullRequests"][0]["number"], 7);

        pulls.board.keep(&read("a"));
        pulls.board.keep(&read("c"));
        let next = frame(&mut host).await;
        assert_eq!(next["payload"]["reset"], false);
        assert_eq!(ids(&next["payload"]), ["c"], "the same read again is no change: {next}");

        // Its pull request was taken off.
        pulls.board.keep(&PullWatch {
            thread_id: "c".into(),
            ..PullWatch::default()
        });
        assert_eq!(frame(&mut host).await["payload"]["removed"], json!(["c"]));
    });
}

#[test]
fn a_deleted_session_leaves_the_watch() {
    on_a_still_clock(async {
        let (mut host, pulls) = service(&["a", "b"]).await;
        pulls.board.keep(&read("a"));
        assert_eq!(ids(&follow(&mut host).await), ["a"]);
        host.send(json!({"id": 2, "call": "deleteSession", "args": {"session": "a", "idempotencyKey": "k"}}))
            .await;
        let frames = [frame(&mut host).await, frame(&mut host).await];
        let push = frames.iter().find(|frame| frame["event"] == "pullRequestsChanged");
        assert_eq!(push.expect("a push")["payload"]["removed"], json!(["a"]), "{frames:?}");
    });
}

#[test]
fn news_comes_after_the_state_it_is_about() {
    on_a_still_clock(async {
        let (mut host, pulls) = service(&["a"]).await;
        assert!(ids(&follow(&mut host).await).is_empty());
        let heard = |session: &str, news: News| {
            pulls.board.tell(Told::News(Arc::new(Heard {
                session: session.into(),
                status: status(),
                news,
                agent_told: true,
            })));
        };
        let said = |said: &'static str| Remark {
            author: "bo".into(),
            writer: true,
            said,
            body: "Hm.".into(),
        };
        pulls.board.keep(&read("a"));
        heard(
            "gone",
            News {
                passed: true,
                ..News::default()
            },
        );
        heard(
            "a",
            News {
                failed: vec![Check {
                    name: "tests".into(),
                    state: "failure".into(),
                    url: Some("https://ci.invalid/1".into()),
                }],
                reviews: vec![Review {
                    author: "ana".into(),
                    writer: true,
                    state: "CHANGES_REQUESTED".into(),
                    body: "No.".into(),
                    id: "R_1".into(),
                    submitted_at: None,
                }],
                conflict: true,
                passed: true,
                remarks: vec![said("approved"), said("reviewed"), said("commented")],
                ended: Some("CLOSED".into()),
            },
        );
        assert_eq!(ids(&frame(&mut host).await["payload"]), ["a"]);
        let news = frame(&mut host).await;
        assert_eq!(news["event"], "pullRequestNews");
        assert_eq!(
            news["payload"],
            json!({"session": "a", "url": PULL, "agentTold": true, "news": [
                {"kind": "checkFailed", "name": "tests", "url": "https://ci.invalid/1"},
                {"kind": "reviewed", "author": "ana", "state": "changesRequested", "body": "No."},
                {"kind": "reviewed", "author": "bo", "state": "approved", "body": "Hm."},
                {"kind": "reviewed", "author": "bo", "state": "commented", "body": "Hm."},
                {"kind": "commented", "author": "bo", "body": "Hm."},
                {"kind": "conflicts"},
                {"kind": "checksPassed"},
                {"kind": "closed"},
            ]})
        );
    });
}

#[test]
fn the_person_changes_the_watch_of_one_session() {
    on_a_still_clock(async {
        let (mut host, pulls) = service(&["a"]).await;
        let mut change = async |change: Value, key: &str| {
            let args = json!({"session": "a", "change": change, "idempotencyKey": key});
            call(&mut host, "changePullRequestWatch", args).await
        };
        let told = change(json!({"kind": "tellAgent", "on": true}), "k1").await;
        assert_eq!(
            told["ok"]["asked"],
            json!({"byAgent": false, "byPerson": false, "tellsAgent": true}),
            "{told}"
        );
        let off = change(json!({"kind": "tellAgent", "on": false}), "k2").await;
        assert_eq!(off["ok"]["asked"]["tellsAgent"], false, "{off}");
        assert_eq!(off["ok"]["session"], "a");
        pulls.board.keep(&PullWatch {
            needs_you: true,
            ..read("a")
        });
        let seen = change(json!({"kind": "seen"}), "k3").await;
        assert_eq!(seen["ok"]["shown"], PULL, "{seen}");
        let _older = host.server.hub.app_joined();
        host.settle().await;
        let args = json!({"session": "a", "change": {"kind": "seen"}, "idempotencyKey": "k4"});
        let refused = call(&mut host, "changePullRequestWatch", args).await;
        assert_eq!(refused["error"]["code"], "watch_elsewhere", "{refused}");
    });
}

#[test]
fn a_server_with_no_watch_does_not_offer_it() {
    on_a_still_clock(async {
        let mut host = super::super::watch_tests::host(&["a"], json!({})).await;
        let refused = call(&mut host, "watchPullRequests", json!({})).await;
        assert_eq!(refused["error"]["code"], "unknown_call", "{refused}");
    });
}
