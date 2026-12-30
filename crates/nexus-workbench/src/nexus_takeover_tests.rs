use super::*;
use crate::CONTINUE;
use crate::plan_then_key::tests::{NoStarts, open, starts, stop_at, until, waiting};
use crate::plan_then_key::{helpers_payer, lasting_payer};

/// The app ends after the press was saved and before the Continue went. The next app sends it once. Nexus cannot start
/// there, so the session waits for its plan again, with its own agent.
#[tokio::test]
async fn a_crash_after_the_press_sends_the_continue_once() {
    let folder = tempfile::tempdir().expect("folder");
    let (file, host) = (
        folder.path().join("workbench.sqlite3"),
        std::sync::Arc::new(NoStarts::default()),
    );
    let resets_at = now_ms() + 3_600_000;
    let workbench = open(&file, &host);
    let project = workbench.add_project(folder.path()).expect("project");
    let id = waiting(&workbench, &project.id, SessionAgent::Claude, resets_at).await;
    take_over(&workbench, &id, None).await.expect("the press");
    workbench.shutdown().await;
    drop(workbench);

    let again = open(&file, &host);
    let soon = now_ms() + 1_000;
    tokio::join!(again.continue_at_resets(soon), again.continue_at_resets(soon));
    until(|| {
        again
            .record(&id)
            .is_ok_and(|record| record.summary.agent == SessionAgent::Claude)
    })
    .await;
    again.continue_at_resets(soon).await;
    let events = again.events(&id, 0).expect("events");
    let continues = |e: &&crate::event::StoredEvent| matches!(&e.event, WbEvent::User { text, .. } if text == CONTINUE);
    assert_eq!(events.iter().filter(continues).count(), 1);
    assert_eq!(starts(&host), [Via::Subscription, Via::Nexus]);
    let back = again.record(&id).expect("record").summary;
    assert_eq!((back.via, back.limited), (Via::Subscription, Some(stop_at(resets_at))));
}

/// Starts no agent. The person switched to another organization, and it keeps the sign-ins these name for the runs of
/// the ones left, by scope and identity.
#[derive(Default)]
struct Switched(std::sync::Mutex<Vec<(String, String)>>);

impl crate::Host for Switched {
    fn launch(&self, _: crate::LaunchRequest) -> futures::future::BoxFuture<'static, Result<crate::Launch>> {
        Box::pin(async { Err("The stand-in starts nothing.".into()) })
    }
    fn ended(&self, _: String, _: crate::ProcessEnd) -> futures::future::BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &crate::Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: crate::Emit) {}
    fn own_key_pays(&self, _: SessionAgent) -> futures::future::BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn kept_sign_ins(&self) -> Option<&dyn crate::sign_ins::KeptSignIns> {
        Some(self)
    }
}

impl crate::sign_ins::KeptSignIns for Switched {
    fn background_sign_ins(&self) -> Vec<(String, String)> {
        self.0.lock().expect("kept").clone()
    }
}

/// A session Nexus took over in `gw|a` gets its own agent back while the person is in `gw|b` and the host keeps their
/// sign-in to `gw|a`: the switch back is this computer's, and its next run starts on that organization's sign-in.
#[tokio::test]
async fn a_session_of_the_organization_left_gets_its_agent_back() {
    let folder = tempfile::tempdir().expect("folder");
    let host = std::sync::Arc::new(Switched::default());
    let config = crate::Config {
        scope: "gw|a".into(),
        ..crate::Config::default()
    };
    let store = crate::Store::open(&folder.path().join("workbench.sqlite3")).expect("store");
    let workbench = Workbench::attach(store, host.clone(), config).expect("workbench");
    let project = workbench.add_project(folder.path()).expect("project");
    let id = waiting(&workbench, &project.id, SessionAgent::Claude, now_ms() + 3_600_000).await;
    take_over(&workbench, &id, None).await.expect("the press");
    *host.0.lock().expect("kept") = vec![("gw|a".into(), "a1".into())];
    workbench.set_scope("gw|b");
    hand_back(&workbench, &id, false).await.expect("back on the plan");
    let back = workbench.record(&id).expect("record").summary;
    assert_eq!((back.agent, back.via), (SessionAgent::Claude, Via::Subscription));
}

/// Nexus may start its own helpers on the credits. They hand over at the same reset. Another agent, and what outlives
/// the session, are on the plan.
#[tokio::test]
async fn only_nexuss_own_helpers_use_the_credits() {
    let folder = tempfile::tempdir().expect("folder");
    let workbench = open(&folder.path().join("workbench.sqlite3"), &Default::default());
    let project = workbench.add_project(folder.path()).expect("project");
    let resets_at = now_ms() + 3_600_000;
    let id = waiting(&workbench, &project.id, SessionAgent::Claude, resets_at).await;
    take_over(&workbench, &id, None).await.expect("the press");
    let mut summary = workbench.record(&id).expect("record").summary;
    assert_eq!(
        helpers_payer(&workbench, &summary, SessionAgent::Claude).via,
        Via::Subscription
    );
    assert_eq!(lasting_payer(&workbench, &summary).via, Via::Subscription);
    let side = workbench.side_chat(&id).await.expect("a side chat");
    let back = taken_over(&workbench, &side).expect("its way back");
    assert_eq!((back.agent, back.resets_at), (SessionAgent::Claude, resets_at));
    as_on_the_plan(&workbench, &mut summary);
    assert_eq!((summary.agent, summary.via), (SessionAgent::Claude, Via::Subscription));
}
