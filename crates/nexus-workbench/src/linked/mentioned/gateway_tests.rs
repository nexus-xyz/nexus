use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use nexus_client::sessions::{Ref, State};
use serde_json::{Value, json};

use super::*;
use crate::linked::cloud::{CloudRefusal, CloudStart};

/// A Gateway that answers each session and each thread's history after a delay, and keeps which sessions were read.
#[derive(Default)]
struct FakeGateway {
    /// Each session by id, and how many seconds its read takes. Any other id is not found.
    sessions: HashMap<String, (u64, CloudSession)>,
    /// Each thread's history page, and how many seconds its read takes. Any other thread fails.
    history: HashMap<String, (u64, Value)>,
    reads: Mutex<Vec<String>>,
}

fn refusal() -> CloudRefusal {
    CloudRefusal {
        status: 404,
        code: Some("not_found".into()),
        message: "No such session".into(),
    }
}

async fn after<T>(seconds: u64, answer: Option<T>) -> Result<T, CloudRefusal> {
    tokio::time::sleep(Duration::from_secs(seconds)).await;
    answer.ok_or_else(refusal)
}

impl CloudSessions for Arc<FakeGateway> {
    fn start(&self, _: CloudStart) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        Box::pin(async { Err(refusal()) })
    }

    fn read(&self, id: String) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        self.reads.lock().expect("reads").push(id.clone());
        let found = self.sessions.get(&id).cloned();
        let delay = found.as_ref().map_or(0, |(delay, _)| *delay);
        Box::pin(after(delay, found.map(|(_, session)| session)))
    }

    fn message(&self, _: String, _: String) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        Box::pin(async { Err(refusal()) })
    }

    fn stop(&self, _: String) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        Box::pin(async { Err(refusal()) })
    }

    fn history(&self, _machine: String, thread: String) -> BoxFuture<'static, Result<Value, CloudRefusal>> {
        let found = self.history.get(&thread).cloned();
        let delay = found.as_ref().map_or(0, |(delay, _)| *delay);
        Box::pin(after(delay, found.map(|(_, page)| page)))
    }
}

/// A valid cloud session id made of one hex digit.
fn cs(digit: char) -> String {
    format!("cs_{}", digit.to_string().repeat(40))
}

fn on_machine(id: &str, thread: &str) -> CloudSession {
    CloudSession {
        id: id.into(),
        state: State::Running,
        title: Some(format!("Session {thread}")),
        machine: Some(json!({"id": "cm_1"})),
        thread_id: Some(thread.into()),
        ..CloudSession::default()
    }
}

fn prompt_and_answer() -> Value {
    json!({"events": [
        {"seq": 1, "body": json!({"kind": "user", "text": "Port it", "images": []}).to_string()},
        {"seq": 2, "body": json!({"kind": "text", "id": "m", "text": "Ported.", "parent": null}).to_string()},
    ]})
}

#[tokio::test(start_paused = true)]
async fn only_cloud_ids_are_read_at_once_and_a_late_one_is_left_out() {
    let (fast, late_history, slow, gone) = (cs('a'), cs('b'), cs('c'), cs('d'));
    let gateway = Arc::new(FakeGateway {
        sessions: HashMap::from([
            (fast.clone(), (1, on_machine(&fast, "th_a"))),
            (late_history.clone(), (1, on_machine(&late_history, "th_b"))),
            (slow.clone(), (5, on_machine(&slow, "th_c"))),
        ]),
        history: HashMap::from([
            ("th_a".to_string(), (1, prompt_and_answer())),
            ("th_b".to_string(), (5, prompt_and_answer())),
        ]),
        ..FakeGateway::default()
    });
    let started = Instant::now();
    let ids = [
        fast.as_str(),
        "t_local",
        late_history.as_str(),
        slow.as_str(),
        gone.as_str(),
    ];
    let read = read_all(&gateway, &ids, Duration::from_secs(3)).await;
    assert!(started.elapsed() <= Duration::from_secs(3), "{:?}", started.elapsed());
    assert_eq!(
        *gateway.reads.lock().expect("reads"),
        [fast.clone(), late_history.clone(), slow, gone]
    );
    let mut found: Vec<_> = read.keys().cloned().collect();
    found.sort();
    assert_eq!(found, [fast.clone(), late_history.clone()]);
    assert_eq!(
        read[&fast].said,
        Some(vec![("Port it".to_string(), Some("Ported.".to_string()))])
    );
    assert_eq!(read[&late_history].said, None);
}

fn link(id: &str) -> SessionLink {
    SessionLink {
        id: id.into(),
        title: Some("Port it".into()),
    }
}

#[test]
fn a_cloud_session_gateway_answered_takes_the_links_title_when_it_has_none() {
    let id = cs('e');
    let read = Read {
        session: CloudSession {
            id: id.clone(),
            agent: Some("codex".into()),
            repo: Some("acme/site".into()),
            ..CloudSession::default()
        },
        said: Some(vec![("Port it".into(), Some("Ported.".into()))]),
    };
    assert_eq!(
        cloud_entry(&link(&id), &read, Some(Reach::Unreachable)),
        format!(
            "<session id=\"{id}\" where=\"cloud\" reach=\"none\">\nTitle: Port it\nIts agent: codex\n\
             Status: starting\nProject: acme/site\nIts last 1 exchange(s), oldest first:\nPerson: Port it\n\
             Agent: Ported.\n</session>"
        )
    );
}

#[test]
fn a_session_gateway_runs_on_a_computer_names_that_computer() {
    let id = cs('f');
    let read = Read {
        session: CloudSession {
            id: id.clone(),
            title: Some("Fix the build".into()),
            location: Some(Location::Local),
            computer: Some(Ref { id: "cmp_1".into() }),
            ..CloudSession::default()
        },
        said: None,
    };
    let entry = cloud_entry(&link(&id), &read, None);
    assert!(
        entry.starts_with(&format!(
            "<session id=\"{id}\" where=\"cmp_1\">\nTitle: Fix the build\n"
        )),
        "{entry}"
    );
    assert!(entry.contains("Its conversation stays on that computer"), "{entry}");
}

#[test]
fn a_session_no_one_knows_keeps_its_links_title() {
    let id = cs('a');
    assert_eq!(
        render(&link(&id), Known::Unknown(None), &HashMap::new()),
        format!("<session id=\"{id}\" unavailable=\"true\">\nTitle (as the message links it): Port it\n</session>")
    );
    let known = Known::Entry("<session id=\"t_1\" where=\"local\">\n</session>".into());
    assert_eq!(
        render(&link("t_1"), known, &HashMap::new()),
        "<session id=\"t_1\" where=\"local\">\n</session>"
    );
}
