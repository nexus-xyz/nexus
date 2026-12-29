use std::sync::Mutex;

use futures::future::BoxFuture;

use super::*;
use crate::event::PermissionMode;
use crate::{CONTINUE, Config, Host, Launch, LaunchRequest, NewThread, ProcessEnd, Store};

#[test]
fn only_a_refusal_ends_the_keys_turn_for_good() {
    assert!(refused(
        r#"API Error: 402 {"error":{"message":"The organization's budget is used up."}}"#
    ));
    assert!(refused("API Error: 404 model not found"));
    assert!(!refused("API Error: 529 Overloaded"));
    assert!(!refused("The tool failed."));
}

/// Starts no agent, and keeps who was to pay for each start.
#[derive(Default)]
struct NoStarts(Mutex<Vec<Via>>);

impl Host for NoStarts {
    fn launch(&self, request: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        self.0.lock().expect("starts").push(request.via);
        Box::pin(async { Err("The stand-in starts nothing.".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &crate::Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
    fn own_key_pays(&self, _: SessionAgent) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
}

fn open(file: &std::path::Path, host: &std::sync::Arc<NoStarts>) -> Workbench {
    Workbench::attach(Store::open(file).expect("store"), host.clone(), Config::default()).expect("workbench")
}

/// The app ends after the key was saved as the payer and before the Continue went. The next app sends it once. The key's
/// start fails there, so the session waits for its plan again, with its own account and model.
#[tokio::test]
async fn a_crash_before_the_continue_sends_it_once() {
    let folder = tempfile::tempdir().expect("folder");
    let (file, host) = (
        folder.path().join("workbench.sqlite3"),
        std::sync::Arc::new(NoStarts::default()),
    );
    let resets_at = now_ms() + 3_600_000;
    let workbench = open(&file, &host);
    let project = workbench.add_project(folder.path()).expect("project");
    let id = workbench
        .create_thread(new_thread(&project.id, SessionAgent::Claude))
        .await
        .expect("session")
        .id;
    until(|| workbench.record(&id).is_ok_and(|record| !record.summary.status.busy())).await;
    let stop = LimitStop {
        resets_at: Some(resets_at),
        scheduled: true,
    };
    workbench
        .change(&id, |record| record.summary.limited = Some(stop))
        .expect("the stop");
    let ran = || Some("claude-opus-5-6".to_string());
    assert!(!workbench.pay_with_key(&id, resets_at - 1, ran()).expect("another stop"));
    assert!(!workbench.pay_with_key(&id, resets_at, None).expect("no known model"));
    assert!(workbench.pay_with_key(&id, resets_at, ran()).expect("the key"));
    // A second answer finds the session moved.
    assert!(!workbench.pay_with_key(&id, resets_at, ran()).expect("again"));
    let moved = workbench.record(&id).expect("record").summary;
    assert_eq!((moved.via, moved.model), (Via::Nexus, ran()));
    // What it starts meanwhile is the plan's.
    assert_eq!(
        workbench
            .lasting_payer(&workbench.record(&id).expect("record").summary)
            .0,
        Via::Subscription
    );
    workbench.shutdown().await;
    drop(workbench);

    let again = open(&file, &host);
    let soon = now_ms() + 60_000;
    tokio::join!(again.continue_at_resets(soon), again.continue_at_resets(soon));
    until(|| {
        again
            .record(&id)
            .is_ok_and(|record| record.summary.limited == Some(stop))
    })
    .await;
    again.continue_at_resets(soon).await;
    let events = again.events(&id, 0).expect("events");
    let continues = |e: &&crate::event::StoredEvent| matches!(&e.event, WbEvent::User { text, .. } if text == CONTINUE);
    assert_eq!(events.iter().filter(continues).count(), 1);
    assert_eq!(*host.0.lock().expect("starts"), [Via::Subscription, Via::Nexus]);
    let back = again.record(&id).expect("record").summary;
    assert_eq!((back.via, back.model), (Via::Subscription, None));
}

/// Codex keeps a conversation with the provider it began on, so its session waits for the plan. Claude Code's goes on.
#[tokio::test]
async fn only_an_agent_that_keeps_its_conversation_goes_on_with_the_key() {
    let folder = tempfile::tempdir().expect("folder");
    let workbench = open(&folder.path().join("workbench.sqlite3"), &Default::default());
    let project = workbench.add_project(folder.path()).expect("project");
    let stop = LimitStop {
        resets_at: Some(now_ms() + 3_600_000),
        scheduled: true,
    };
    let mut ids = Vec::new();
    for agent in [SessionAgent::Codex, SessionAgent::Claude] {
        let started = workbench.create_thread(new_thread(&project.id, agent)).await;
        let id = started.expect("session").id;
        until(|| workbench.record(&id).is_ok_and(|record| !record.summary.status.busy())).await;
        workbench
            .change(&id, |record| record.summary.limited = Some(stop))
            .expect("the stop");
        workbench.go_on_with_key(&id, stop.resets_at.expect("reset"), Some("a-model".into()));
        ids.push(id);
    }
    let noticed = |id: &str| {
        let events = workbench.events(id, 0).expect("events");
        events
            .iter()
            .any(|e| format!("{:?}", e.event).contains("key pays until"))
    };
    until(|| noticed(&ids[1])).await;
    let codex = workbench.record(&ids[0]).expect("record").summary;
    assert_eq!((codex.via, codex.limited), (Via::Subscription, Some(stop)));
    assert!(!noticed(&ids[0]));
}

async fn until(met: impl Fn() -> bool) {
    for _ in 0..500 {
        if met() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("it never came");
}

fn new_thread(project: &str, agent: SessionAgent) -> NewThread {
    NewThread {
        name: None,
        project_id: project.into(),
        agent,
        model: None,
        permission_mode: PermissionMode::Default,
        effort: None,
        via: Via::Subscription,
        provider: None,
        text: "hello".into(),
        images: vec![],
        worktree: None,
        parent: None,
        orchestration: false,
        fast: false,
    }
}
