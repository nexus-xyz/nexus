//! Usage in the window: what shows while it reads, after it, and when the person leaves.

use nexus_client_core::usage::{Month, Totals};

use super::*;
use crate::gateway::Unread;
use crate::usage::Usage;

fn month() -> Month {
    Month {
        from: "2030-01-01".into(),
        to: "2030-01-02".into(),
        totals: Totals {
            spent_usd_decimal: Some("0.002814".into()),
            calls: Some(11),
        },
        overspend_prevented: None,
    }
}

/// Usage answers each read with the next of `answers`, once the test lets it.
fn serve(
    app: &Entity<NexusWeb>,
    answers: Vec<Result<Month, Unread>>,
    cx: &mut VisualTestContext,
) -> futures::channel::mpsc::UnboundedSender<()> {
    let (go, gate) = futures::channel::mpsc::unbounded();
    let gate = Rc::new(futures::lock::Mutex::new(gate));
    let answers = Rc::new(std::cell::RefCell::new(answers.into_iter()));
    app.update(cx, |app, _| {
        app.usage.read = Some(Rc::new(move |org| {
            assert_eq!(org, "acme");
            let (gate, answers) = (gate.clone(), answers.clone());
            async move {
                gate.lock().await.next().await;
                let answer = answers.borrow_mut().next();
                answer.expect("an answer for each read")
            }
            .boxed_local()
        }));
    });
    go
}

fn open(app: &Entity<NexusWeb>, path: &str, cx: &mut VisualTestContext) {
    app.update(cx, |app, cx| app.show(Route::parse("", path), cx));
    draw(cx);
}

fn drawn(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(selector).is_some()
}

#[gpui_kit::test]
fn usage_loads_then_shows_the_month(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let go = serve(&app, vec![Ok(month())], cx);
    open(&app, "/acme/usage", cx);
    assert!(drawn("usage-loading", cx) && !drawn("usage-summary", cx));
    go.unbounded_send(()).expect("the read waits");
    draw(cx);
    assert!(drawn("usage-summary", cx) && drawn("usage-spent", cx) && !drawn("usage-loading", cx));
    let address = app.read_with(cx, |app, _| app.route_path());
    assert_eq!(address.as_deref(), Some("/acme/usage"));
}

#[gpui_kit::test]
fn a_late_answer_does_not_come_back_after_the_page_closes(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let go = serve(&app, vec![Ok(month())], cx);
    open(&app, "/acme/usage", cx);
    open(&app, "/acme/sessions/cs_1", cx);
    go.unbounded_send(()).ok();
    draw(cx);
    assert!(!drawn("usage-page", cx) && drawn("composer-surface", cx));
    app.read_with(cx, |app, _| assert_eq!(app.usage.shown, None));
}

#[gpui_kit::test]
fn a_refusal_has_no_totals_and_a_failure_can_try_again(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let go = serve(&app, vec![Err(Unread::Denied), Err(Unread::Failed), Ok(month())], cx);
    for _ in 0..3 {
        go.unbounded_send(()).expect("the reads are open");
    }
    open(&app, "/acme/usage", cx);
    assert!(drawn("usage-trouble", cx) && !drawn("usage-again", cx) && !drawn("usage-summary", cx));

    open(&app, "/acme/usage", cx);
    app.read_with(cx, |app, _| assert_eq!(app.usage.shown, Some(Usage::Failed)));
    let again = cx.debug_bounds("usage-again").expect("a way to try again").center();
    cx.simulate_click(again, gpui_kit::Modifiers::default());
    draw(cx);
    assert!(drawn("usage-summary", cx) && !drawn("usage-trouble", cx));
}

#[gpui_kit::test]
fn another_missing_page_reads_nothing(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(None, cx);
    let _go = serve(&app, vec![], cx);
    open(&app, "/acme/artifacts", cx);
    assert!(drawn("elsewhere", cx) && !drawn("usage-page", cx));
}
