//! A start that Gateway queues for this computer runs here: a fake Gateway queues a local child, one pass takes it,
//! runs it in a new worktree with the stand-in agent, and confirms the start with its thread. A session that is not
//! this computer's is confirmed with an error and runs nothing.

mod support;

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use nexus_workbench::event::{PermissionMode, WbEvent};
use nexus_workbench::linked::cloud::CloudRefusal;
use nexus_workbench::linked::local_child::{Delivered, LocalChildren, Queued, thread_request_id};
use serde_json::{Value, json};

#[derive(Default)]
struct FakeGateway {
    computer: String,
    queue: Mutex<Vec<Value>>,
    takes: Mutex<Vec<(String, String)>>,
    delivered: Mutex<Vec<(String, Delivered)>>,
}

impl LocalChildren for FakeGateway {
    fn queue(&self, computer: String) -> BoxFuture<'static, Result<Vec<Queued>, CloudRefusal>> {
        assert_eq!(computer, self.computer, "this computer reads its own queue");
        let queue = Value::Array(self.queue.lock().expect("queue").clone());
        Box::pin(async move { Ok(serde_json::from_value(queue).expect("queue")) })
    }
    fn take(&self, session: String, computer: String) -> BoxFuture<'static, Result<i64, CloudRefusal>> {
        self.takes.lock().expect("takes").push((session, computer));
        Box::pin(async { Ok(41) })
    }
    fn delivered(&self, session: String, delivered: Delivered) -> BoxFuture<'static, Result<(), CloudRefusal>> {
        let mut queue = self.queue.lock().expect("queue");
        for entry in queue
            .iter_mut()
            .filter(|entry| entry["session"]["id"] == session.as_str())
        {
            if let Some(inputs) = entry["inputs"].as_array_mut() {
                inputs.retain(|input| input["seq"] != delivered.seq);
            }
        }
        queue.retain(|entry| entry["inputs"].as_array().is_some_and(|inputs| !inputs.is_empty()));
        self.delivered.lock().expect("delivered").push((session, delivered));
        Box::pin(async { Ok(()) })
    }
}

fn session(id: &str, computer: &str) -> Value {
    json!({"id": id, "state": "starting", "location": "local", "computer": {"id": computer, "name": "here"},
           "repo": "acme/site", "agent": "claude", "title": "Child", "payer": "nexus", "machine": null})
}

fn start(id: &str, computer: &str, prompt: &str) -> Value {
    json!({"session": session(id, computer), "inputs": [{"seq": 1, "kind": "start", "text": prompt}]})
}

#[tokio::test]
async fn a_start_from_gateway_runs_here_in_a_worktree_and_is_confirmed_once() {
    let s = support::setup("local-child-start", support::bounded());
    let repo = s.root.join("repo");
    support::git(&repo, &["remote", "add", "origin", "https://github.com/Acme/Site.git"]);
    let computer = s.workbench.computer_id().expect("this computer's id");
    let gateway = Arc::new(FakeGateway {
        computer: computer.clone(),
        ..FakeGateway::default()
    });
    *s.host.local_children.lock().expect("host") = Some(gateway.clone());
    gateway.queue.lock().expect("queue").extend([
        start("cs_mine", &computer, "Write the login tests."),
        start("cs_theirs", "another-computer", "Not for here."),
    ]);

    s.workbench.local_children_once().await;

    let delivered = gateway.delivered.lock().expect("delivered").clone();
    assert_eq!(delivered.len(), 2, "each start is confirmed");
    let (_, mine) = delivered.iter().find(|(id, _)| id == "cs_mine").expect("mine");
    let thread = mine.thread_id.clone().expect("a thread for this computer's child");
    assert_eq!((mine.fencing_token, mine.seq, mine.error.as_deref()), (41, 1, None));
    assert_eq!(thread, format!("t_{}", thread_request_id("cs_mine")));
    let (_, theirs) = delivered.iter().find(|(id, _)| id == "cs_theirs").expect("theirs");
    assert_eq!(theirs.thread_id, None);
    assert!(theirs.error.is_some(), "another computer's child is refused");
    assert_eq!(
        gateway.takes.lock().expect("takes").first().map(|(_, c)| c.as_str()),
        Some(computer.as_str()),
        "this computer takes the session as its runner"
    );

    // The child runs: the stand-in agent answers the prompt in a worktree, with Auto permissions.
    let events = support::wait_for(&s.workbench, &thread, |events| {
        events.iter().any(|e| matches!(e.event, WbEvent::TurnEnd { .. }))
    })
    .await;
    assert!(
        events
            .iter()
            .any(|e| matches!(&e.event, WbEvent::User { text, .. } if text == "Write the login tests."))
    );
    let summary = support::thread(&s.workbench, &thread);
    assert_eq!(summary.permission_mode, PermissionMode::Auto);
    assert!(summary.worktree.is_some(), "a worktree of its own");
    assert_eq!(s.workbench.local_child_session(&thread).as_deref(), Some("cs_mine"));

    // A start sent again (its confirmation was lost) is the same thread.
    gateway
        .queue
        .lock()
        .expect("queue")
        .push(start("cs_mine", &computer, "Write the login tests."));
    s.workbench.local_children_once().await;
    let again = gateway
        .delivered
        .lock()
        .expect("delivered")
        .last()
        .cloned()
        .expect("again");
    assert_eq!(again.1.thread_id.as_deref(), Some(thread.as_str()));
    let threads = s.workbench.threads().expect("threads");
    assert_eq!(threads.iter().filter(|t| t.id == thread).count(), 1);
}
