//! Work that starts by itself on a person's own computer goes on for the person who ran it: a turn a stop cut, with the
//! messages behind it, a message between sessions and "Continue at reset". Two people of one organization share the
//! computer here. A small Gateway names each sign-in.

use crate::support;

use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

use nexus_workbench::event::{NoticeKind, StoredEvent, TurnStatus, Via, WbEvent};
use nexus_workbench::session_choice::sign_in_identity;
use nexus_workbench::store::Store;
use nexus_workbench::{Config, NewThread, Workbench};
use support::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// How long nothing starts, for a step that must start nothing.
const QUIET: Duration = Duration::from_millis(400);

/// Two people, whose tokens start with their names, and the computer they share.
struct Shared {
    s: Setup,
    gateway: String,
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.s.root);
    }
}

/// Answers whose the token is: `ada_2` is Ada's.
async fn gateway() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    nexus_task::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            nexus_task::spawn(async move {
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    match stream.read_u8().await {
                        Ok(byte) => head.push(byte),
                        Err(_) => return,
                    }
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let token = head.split_once("Bearer ").map_or("", |(_, rest)| rest);
                let person = token.split('_').next().unwrap_or_default();
                let body = format!(r#"{{"kind":"person","userId":"{person}"}}"#);
                let answer = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(answer.as_bytes()).await;
            });
        }
    });
    url
}

impl Shared {
    async fn new(name: &str) -> Shared {
        let s = setup(name, bounded());
        s.workbench.shutdown().await;
        s.host.person.store(true, SeqCst);
        let slow = ("FAKE_CLAUDE_SLOW_MS".to_owned(), "1500".to_owned());
        s.host.extra.lock().expect("extra").extend([slow]);
        Shared {
            s,
            gateway: gateway().await,
        }
    }

    /// Nexus starts with the sign-in `token`, as after an update, and Gateway has named it when this returns.
    async fn start(&self, token: &str) -> Workbench {
        let identity = sign_in_identity(token);
        *self.s.host.choice_identity.lock().expect("identity") = Some(identity.clone());
        *self.s.host.gateway.lock().expect("gateway") = Some(nexus_client::Client::new(nexus_client::ClientOptions {
            api_key: Some(token.into()),
            ..nexus_client::ClientOptions::new(&self.gateway)
        }));
        let config = Config {
            scope: "gw|org".into(),
            worktrees: Some(self.s.root.join("worktrees")),
            orchestration: bounded(),
            shell: nexus_workbench::process::Shell::sh(),
            resume_cut_turns: true,
            ..Config::default()
        };
        let store = Store::open(&self.s.root.join("workbench.sqlite3")).expect("store");
        let workbench = Workbench::new(store, self.s.host.clone(), config).expect("workbench");
        let names = workbench.clone();
        nexus_task::spawn(async move { names.delete_copies_until_shutdown().await });
        until("Gateway names the sign-in", || {
            let named = "select count(*) from sign_in_people where identity = ?1";
            let named: i64 = self
                .db()
                .query_row(named, [&identity], |row| row.get(0))
                .expect("reads");
            named == 1
        })
        .await;
        workbench
    }

    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.s.root.join("workbench.sqlite3")).expect("database")
    }

    fn launches(&self) -> usize {
        self.s.host.launches.lock().expect("launches").len()
    }

    /// Nexus's credits pay `text`'s session, whose turn is under way when this returns.
    async fn at_work(&self, workbench: &Workbench, text: &str) -> String {
        let new = NewThread {
            via: Via::Nexus,
            ..new_root(&self.s.project, text)
        };
        let id = workbench.create_thread(new).await.expect("session").id;
        wait_for(workbench, &id, |events| reads(events) == 1).await;
        id
    }

    /// Nexus stops in the middle of Ada's turn, with a message that waits behind it. The session.
    async fn cut(&self) -> String {
        let workbench = self.start("ada_1").await;
        let id = self.at_work(&workbench, "slow work").await;
        workbench
            .queue_message(&id, "and then this", vec![])
            .await
            .expect("queued");
        workbench.shutdown().await;
        id
    }
}

fn reads(events: &[StoredEvent]) -> usize {
    let read = |event: &&StoredEvent| matches!(event.event, WbEvent::Read { .. });
    events.iter().filter(read).count()
}

fn resumes(events: &[StoredEvent]) -> usize {
    let resumed = |event: &&StoredEvent| matches!(event.event.notice_kind(), Some(NoticeKind::Resumed { .. }));
    events.iter().filter(resumed).count()
}

/// How often the agent read the message that waited.
fn waited_read(events: &[StoredEvent]) -> usize {
    let mut said = events.iter().filter_map(|event| match &event.event {
        WbEvent::User { text, .. } if text == "and then this" => Some(event.seq),
        _ => None,
    });
    let seq = said.next().expect("the message is in the log");
    assert_eq!(said.next(), None, "the message is there once");
    let read = |event: &&StoredEvent| matches!(event.event, WbEvent::Read { seq: read } if read == seq);
    events.iter().filter(read).count()
}

#[tokio::test]
async fn a_cut_turn_goes_on_when_its_own_person_is_back() {
    let shared = Shared::new("owner-cut").await;
    let id = shared.cut().await;
    let before = shared.launches();

    // Bea signs in to the same organization: nothing starts on Bea's credits.
    let bea = shared.start("bea_1").await;
    tokio::time::sleep(QUIET).await;
    let events = bea.events(&id, 0).expect("events");
    assert_eq!((resumes(&events), waited_read(&events)), (0, 0));
    assert_eq!(shared.launches(), before);
    bea.shutdown().await;

    // Ada signs in anew: the turn goes on, then the message, once each.
    let ada = shared.start("ada_2").await;
    let events = wait_for(&ada, &id, |events| turn_ends(events).len() == 3).await;
    assert_eq!((resumes(&events), waited_read(&events)), (1, 1));
    let done = TurnStatus::Completed;
    assert_eq!(turn_ends(&events), [TurnStatus::Interrupted, done, done]);
    ada.shutdown().await;

    let ada = shared.start("ada_2").await;
    tokio::time::sleep(QUIET).await;
    let events = ada.events(&id, 0).expect("events");
    assert_eq!(
        (resumes(&events), waited_read(&events)),
        (1, 1),
        "nothing is left to go on"
    );
    ada.shutdown().await;
}

#[tokio::test]
async fn a_cut_turn_of_nobody_known_waits_for_a_press() {
    let shared = Shared::new("owner-unknown").await;
    let id = shared.cut().await;
    shared
        .db()
        .execute("update threads set owner_identity = null", [])
        .expect("an earlier version's row");
    let ada = shared.start("ada_1").await;
    tokio::time::sleep(QUIET).await;
    let events = ada.events(&id, 0).expect("events");
    assert_eq!((resumes(&events), waited_read(&events)), (0, 0));

    ada.resume(&id).await.expect("the press");
    let events = wait_for(&ada, &id, |events| turn_ends(events).len() == 3).await;
    assert_eq!((resumes(&events), waited_read(&events)), (0, 1));
    ada.shutdown().await;
}

#[tokio::test]
async fn a_message_between_sessions_waits_for_their_person() {
    let shared = Shared::new("owner-inbox").await;
    let ada = shared.start("ada_1").await;
    let lead = ada
        .create_thread(new_root(&shared.s.project, "Lead"))
        .await
        .expect("lead")
        .id;
    wait_for(&ada, &lead, |events| turn_ends(events).len() == 1).await;
    let worker = shared.at_work(&ada, "slow work").await;
    ada.message_session(&lead, &worker, "Review the summary.")
        .await
        .expect("queued");
    ada.shutdown().await;
    let before = shared.launches();

    let bea = shared.start("bea_1").await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(shared.launches(), before);
    bea.shutdown().await;

    let ada = shared.start("ada_2").await;
    answered(&ada, &worker, "Review the summary.").await;
    ada.shutdown().await;
}

#[tokio::test]
async fn continue_at_reset_waits_for_its_person() {
    let shared = Shared::new("owner-reset").await;
    let ada = shared.start("ada_1").await;
    let new = NewThread {
        via: Via::Subscription,
        ..new_root(&shared.s.project, "hitlimit")
    };
    let id = ada.create_thread(new).await.expect("session").id;
    let stop = || thread(&ada, &id).limited.filter(|stop| stop.scheduled);
    until("the plan's limit stops it", || stop().is_some()).await;
    let after = stop().and_then(|stop| stop.resets_at).expect("a reset") + 3_600_000;
    ada.shutdown().await;
    let before = shared.launches();

    let bea = shared.start("bea_1").await;
    bea.continue_at_resets(after).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(shared.launches(), before);
    bea.shutdown().await;

    let ada = shared.start("ada_2").await;
    ada.continue_at_resets(after).await;
    until("it goes on", || shared.launches() == before + 1).await;
    ada.shutdown().await;
}
