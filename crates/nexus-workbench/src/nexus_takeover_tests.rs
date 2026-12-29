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
