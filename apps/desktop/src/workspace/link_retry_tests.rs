//! The window sends held project links again by itself after a refusal that can clear by itself (#2061, D269), and
//! only then: once per hold, while the hold, the account and the visit stay, and at most `link_retry::TRIES` times.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use nexus_remote::engine::LinkRefusal;

use super::project_store_tests::{Sink, folder, send_pending, sent_links};
use crate::models::link_retry::TRIES;
use crate::workspace::Workspace;

/// Longer than any retry's wait: the longest step with its jitter, or the pace of an unfocused window.
const PAST_ANY_WAIT: Duration = Duration::from_secs(80);

/// A window in organization `org` that sent one folder's links through the returned sink, still unanswered.
fn sent<'a>(org: &str, cx: &'a mut TestAppContext) -> (Entity<Workspace>, Rc<Sink>, &'a mut VisualTestContext) {
    let (workspace, sink, cx) = sent_links(org, cx);
    assert_eq!(writes(&sink), 1);
    (workspace, sink, cx)
}

fn writes(sink: &Sink) -> usize {
    sink.writes.borrow().len()
}

fn busy() -> Result<(), LinkRefusal> {
    Err(LinkRefusal::Passing("workbench store: database is locked".into()))
}

fn wait(by: Duration, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(by);
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_passing_refusal_sends_the_same_links_once_after_its_wait(cx: &mut TestAppContext) {
    let (_workspace, sink, cx) = sent("retry-once", cx);
    sink.answer(busy());
    wait(Duration::from_secs(1), cx);
    assert_eq!(writes(&sink), 1, "not before its wait");
    wait(PAST_ANY_WAIT, cx);
    assert_eq!(writes(&sink), 2, "sent again after its wait");
    {
        let writes = sink.writes.borrow();
        let picks = |(scope, rows): &(String, Vec<nexus_workbench::project_links::ProjectLink>)| {
            let rows: Vec<_> = rows
                .iter()
                .map(|row| (row.local_project_id.clone(), row.gateway_project_id.clone()))
                .collect();
            (scope.clone(), rows)
        };
        assert_eq!(
            picks(&writes[1]),
            picks(&writes[0]),
            "the same links, for the same account"
        );
    }
    sink.answer(Ok(()));
    wait(PAST_ANY_WAIT, cx);
    assert_eq!(writes(&sink), 2, "taken: nothing more");
}

#[gpui_kit::test]
fn a_lasting_refusal_arms_no_retry(cx: &mut TestAppContext) {
    let (_workspace, sink, cx) = sent("retry-lasting", cx);
    sink.answer(Err(LinkRefusal::Lasting("workbench store: constraint failed".into())));
    wait(Duration::from_secs(200), cx);
    assert_eq!(writes(&sink), 1, "held until the links change, as before");
}

/// A timer armed for links since replaced, and held after a lasting refusal, leaves that newer hold alone.
#[gpui_kit::test]
fn an_older_timer_leaves_a_newer_hold(cx: &mut TestAppContext) {
    let (workspace, sink, cx) = sent("retry-older", cx);
    sink.answer(busy());
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _, cx| {
        workspace
            .projects
            .push(folder("l-two", Some("https://github.com/me/two"), false));
        workspace.groups.groups.set_gateway_link("l-two", "web");
        workspace.link_project_folders(cx);
    });
    send_pending(&workspace, &sink, cx);
    assert_eq!(writes(&sink), 2, "the changed links go");
    sink.answer(Err(LinkRefusal::Lasting("workbench store: constraint failed".into())));
    wait(PAST_ANY_WAIT, cx);
    assert_eq!(writes(&sink), 2, "the first links' timer sent nothing");
}

/// The runner answers each write on its own task, so an older write's passing refusal can come after a newer write's
/// lasting one. It arms no retry: the hold is the newer links', and their refusal does not clear by itself.
#[gpui_kit::test]
fn an_older_passing_answer_after_a_newer_lasting_one_arms_no_retry(cx: &mut TestAppContext) {
    let (workspace, sink, cx) = sent("retry-out-of-order", cx);
    workspace.update_in(cx, |workspace, _, cx| {
        workspace
            .projects
            .push(folder("l-two", Some("https://github.com/me/two"), false));
        workspace.groups.groups.set_gateway_link("l-two", "web");
        workspace.link_project_folders(cx);
    });
    send_pending(&workspace, &sink, cx);
    assert_eq!(writes(&sink), 2, "the changed links go while the first write waits");
    sink.answer_newest(Err(LinkRefusal::Lasting("workbench store: constraint failed".into())));
    cx.run_until_parked();
    sink.answer(busy());
    wait(PAST_ANY_WAIT, cx);
    assert_eq!(writes(&sink), 2, "the newer links stay held");
}

#[gpui_kit::test]
fn retries_stop_at_the_cap(cx: &mut TestAppContext) {
    let (_workspace, sink, cx) = sent("retry-cap", cx);
    for taken in 0..TRIES {
        sink.answer(busy());
        wait(PAST_ANY_WAIT, cx);
        assert_eq!(writes(&sink), taken as usize + 2, "retry {}", taken + 1);
    }
    sink.answer(busy());
    wait(Duration::from_secs(200), cx);
    assert_eq!(writes(&sink), 1 + TRIES as usize, "no retry past the cap");
}
