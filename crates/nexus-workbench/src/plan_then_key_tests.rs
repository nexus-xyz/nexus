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
pub(crate) struct NoStarts(Mutex<Vec<Via>>);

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

pub(crate) fn open(file: &std::path::Path, host: &std::sync::Arc<NoStarts>) -> Workbench {
    Workbench::attach(Store::open(file).expect("store"), host.clone(), Config::default()).expect("workbench")
}

pub(crate) fn stop_at(resets_at: i64) -> LimitStop {
    LimitStop {
        resets_at: Some(resets_at),
        scheduled: true,
        credits: false,
    }
}

/// A session of `agent` on the plan that waits for its reset at `resets_at`.
pub(crate) async fn waiting(workbench: &Workbench, project: &str, agent: SessionAgent, resets_at: i64) -> String {
    let started = workbench.create_thread(new_thread(project, agent)).await;
    let id = started.expect("session").id;
    until(|| workbench.record(&id).is_ok_and(|record| !record.summary.status.busy())).await;
    workbench
        .change(&id, |record| record.summary.limited = Some(stop_at(resets_at)))
        .expect("the stop");
    id
}

pub(crate) fn starts(host: &NoStarts) -> Vec<Via> {
    host.0.lock().expect("starts").clone()
}

/// The organization has a key, and nobody pressed: a restart, a message and the reset all stay on the plan.
#[tokio::test]
async fn a_restart_while_it_waits_never_changes_who_pays() {
    let folder = tempfile::tempdir().expect("folder");
    let (file, host) = (
        folder.path().join("workbench.sqlite3"),
        std::sync::Arc::new(NoStarts::default()),
    );
    let resets_at = now_ms() + 3_600_000;
    let workbench = open(&file, &host);
    let project = workbench.add_project(folder.path()).expect("project");
    let id = waiting(&workbench, &project.id, SessionAgent::Claude, resets_at).await;
    workbench.shutdown().await;
    drop(workbench);

    let again = open(&file, &host);
    again.continue_at_resets(now_ms()).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let summary = again.record(&id).expect("record").summary;
    assert_eq!(
        (summary.via, summary.limited),
        (Via::Subscription, Some(stop_at(resets_at)))
    );
    assert_eq!(starts(&host), [Via::Subscription]);

    again.continue_at_resets(resets_at + RESET_GRACE_MS).await;
    until(|| starts(&host).len() == 2).await;
    assert_eq!(starts(&host), [Via::Subscription; 2]);
}

/// The app ends after the person's press was saved and before the Continue went. The next app sends it once. The key's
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
    let id = waiting(&workbench, &project.id, SessionAgent::Claude, resets_at).await;
    let ran = WbEvent::Session {
        nexus_session_id: None,
        native_id: None,
        model: Some("claude-opus-5-6".into()),
        via: Via::Subscription,
        resumed: false,
    };
    workbench.append(&id, ran).expect("the model that ran");
    assert!(pay_with_key(&workbench, &id, resets_at).expect("the key"));
    let moved = workbench.record(&id).expect("record").summary;
    assert_eq!(
        (moved.via, moved.model.as_deref()),
        (Via::Nexus, Some("claude-opus-5-6"))
    );
    workbench.shutdown().await;
    drop(workbench);

    let again = open(&file, &host);
    let soon = now_ms() + 1_000;
    tokio::join!(again.continue_at_resets(soon), again.continue_at_resets(soon));
    until(|| {
        again
            .record(&id)
            .is_ok_and(|record| record.summary.limited == Some(stop_at(resets_at)))
    })
    .await;
    again.continue_at_resets(soon).await;
    let events = again.events(&id, 0).expect("events");
    let continues = |e: &&crate::event::StoredEvent| matches!(&e.event, WbEvent::User { text, .. } if text == CONTINUE);
    assert_eq!(events.iter().filter(continues).count(), 1);
    assert_eq!(starts(&host), [Via::Subscription, Via::Nexus]);
    let back = again.record(&id).expect("record").summary;
    assert_eq!((back.via, back.model), (Via::Subscription, None));
}

/// What works for a session has the key only while the person has that session on it, and goes back when it does. What
/// outlives it, and another agent, are on the plan.
#[tokio::test]
async fn only_helpers_of_a_switched_session_get_the_key() {
    let folder = tempfile::tempdir().expect("folder");
    let workbench = open(&folder.path().join("workbench.sqlite3"), &Default::default());
    let project = workbench.add_project(folder.path()).expect("project");
    let resets_at = now_ms() + 3_600_000;
    let id = waiting(&workbench, &project.id, SessionAgent::Claude, resets_at).await;
    let summary = || workbench.record(&id).expect("record").summary;
    let of = |agent| helpers_payer(&workbench, &summary(), agent).via;
    assert_eq!(of(SessionAgent::Claude), Via::Subscription);

    pay_with_key(&workbench, &id, resets_at).expect("the key");
    assert_eq!(of(SessionAgent::Claude), Via::Nexus);
    assert_eq!(of(SessionAgent::Codex), Via::Subscription);
    assert_eq!(lasting_payer(&workbench, &summary()).via, Via::Subscription);
    let side = workbench.side_chat(&id).await.expect("a side chat");
    assert_eq!(side.via, Via::Nexus);
    assert_eq!(way_back(&workbench, &side).expect("its way back").resets_at, resets_at);

    // The plan has reset, and the session's agent still works on the key.
    let mut due = way_back(&workbench, &summary()).expect("the way back");
    due.resets_at = 1;
    workbench.store().save_plan_back(&id, &due).expect("saved");
    assert_eq!(of(SessionAgent::Claude), Via::Subscription);
}

/// Codex keeps a conversation with the provider it began on, so its session refuses the press and waits for the plan.
#[tokio::test]
async fn only_an_agent_that_keeps_its_conversation_takes_the_key() {
    let folder = tempfile::tempdir().expect("folder");
    let workbench = open(&folder.path().join("workbench.sqlite3"), &Default::default());
    let project = workbench.add_project(folder.path()).expect("project");
    let resets_at = now_ms() + 3_600_000;
    let codex = waiting(&workbench, &project.id, SessionAgent::Codex, resets_at).await;
    let refusal = person_picks_key(&workbench, &codex).await.expect_err("refused");
    assert!(refusal.contains("keeps the payer"), "{refusal}");
    let summary = workbench.record(&codex).expect("record").summary;
    assert_eq!(
        (summary.via, summary.limited),
        (Via::Subscription, Some(stop_at(resets_at)))
    );
    let claude = waiting(&workbench, &project.id, SessionAgent::Claude, resets_at).await;
    person_picks_key(&workbench, &claude).await.expect("the key");
}

pub(crate) async fn until(met: impl Fn() -> bool) {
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
