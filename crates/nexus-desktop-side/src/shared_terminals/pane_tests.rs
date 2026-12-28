//! The Commands tab with a History of thousands: it draws only the rows near the screen, it scrolls, and a read that
//! changed nothing does not redraw it.
use super::SharedTerminals;
use crate::palette::{Palette, ThemeChoice};
use core::prelude::v1::test;
use futures::channel::oneshot;
use gpui_kit::*;
use serde_json::{Value, json};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const COUNT: usize = 3_000;

type Answer = oneshot::Sender<Result<Value, String>>;

struct Host(Entity<SharedTerminals>, Pixels);
impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(self.1).h(px(400.)).child(self.0.clone())
    }
}

/// `COUNT` finished commands, the last one the newest; `changed` marks one as failed.
fn history(changed: Option<usize>) -> Value {
    Value::Array(
        (0..COUNT)
            .map(|i| {
                let failed = changed == Some(i);
                json!({"id": format!("cmd-{i}"), "name": "", "command": format!("echo {i}"), "cwd": "/fixture",
                    "status": if failed { "failed" } else { "completed" }, "owner": "agent", "private": false,
                    "exitCode": if failed { 1 } else { 0 }, "createdAt": 1_000 + i as i64})
            })
            .collect(),
    )
}

/// The rows the last frame drew. The selectors are made once: `debug_bounds` takes a `'static` name.
fn drawn(cx: &mut VisualTestContext) -> Vec<usize> {
    static SELECTORS: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    let selectors = SELECTORS.get_or_init(|| (0..COUNT).map(|i| &*format!("command-row-cmd-{i}").leak()).collect());
    (0..COUNT)
        .filter(|&i| cx.debug_bounds(selectors[i]).is_some())
        .collect()
}

fn answer_list(lists: &Arc<Mutex<Vec<Answer>>>, value: Value) {
    let answer = lists.lock().unwrap().pop().expect("a list read is waiting");
    answer.send(Ok(value)).unwrap();
}

const SHORT_COMMAND: &str = r"printf '%s\n' one two three four five six seven eight nine ten";

fn pending_command(id: &str, command: &str) -> Value {
    json!({"id":id, "name":"", "command":command, "cwd":"/fixture",
        "status":"awaitingUser", "owner":"agent", "private":false})
}

fn draw_pending_commands(
    cx: &mut TestAppContext,
    in_pane: bool,
    entries: Vec<Value>,
) -> (Entity<SharedTerminals>, &mut VisualTestContext, tempfile::TempDir) {
    cx.update(gpui_kit::init);
    let data = tempfile::tempdir().expect("commands test folder");
    let (runner, _events) = crate::code_run::test_runner(data.path().into(), "scope");
    let lists: Arc<Mutex<Vec<Answer>>> = Arc::default();
    let waiting = lists.clone();
    runner.fixture_terminal(move |_, op, _, _| {
        let (answer, receive) = oneshot::channel();
        if op == "list" {
            waiting.lock().unwrap().push(answer);
        }
        receive
    });
    let (host, cx) = cx.add_window_view(|window, cx| {
        cx.set_global(crate::pages::Theme(Palette::for_choice(
            ThemeChoice::Light,
            WindowAppearance::Light,
        )));
        let view = cx.new(|cx| {
            let mut view = SharedTerminals::new(Rc::new(runner), "session".into(), window, cx);
            view.history_allowed = in_pane;
            view
        });
        Host(view, px(280.))
    });
    cx.run_until_parked();
    answer_list(&lists, Value::Array(entries));
    cx.run_until_parked();
    let view = host.read_with(cx, |host, _| host.0.clone());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (view, cx, data)
}

#[gpui_kit::test]
fn a_short_pending_command_wraps_in_a_narrow_pane(cx: &mut TestAppContext) {
    let (_, cx, _data) = draw_pending_commands(cx, true, vec![pending_command("short", SHORT_COMMAND)]);
    let row = cx
        .debug_bounds("command-row-short")
        .expect("the command row is visible");
    assert!(
        row.size.height > px(super::rows::ROW),
        "the whole command wraps in the row"
    );
    assert!(cx.debug_bounds("row-run-short").is_some(), "Run stays on the row");
}

#[gpui_kit::test]
fn a_short_pending_command_wraps_in_a_narrow_tray(cx: &mut TestAppContext) {
    let (_, cx, _data) = draw_pending_commands(cx, false, vec![pending_command("short", SHORT_COMMAND)]);
    let row = cx
        .debug_bounds("pending-command-short")
        .expect("the closed request is visible");
    assert!(row.size.height > px(28.), "the whole command wraps in the tray");
    assert!(cx.debug_bounds("native-run-short").is_some(), "Run stays on the row");
}

fn review_long_command(cx: &mut TestAppContext, in_pane: bool) {
    let command = format!("printf '{}'\nprintf second\nprintf third", "one ".repeat(26));
    let (view, cx, _data) = draw_pending_commands(cx, in_pane, vec![pending_command("long", &command)]);
    let (review, run, code) = if in_pane {
        ("row-review-long", "row-run-long", "command-text")
    } else {
        ("native-review-long", "native-run-long", "pending-command-code")
    };
    let button = cx.debug_bounds(review).expect("Review is visible on the closed row");
    assert!(cx.debug_bounds(run).is_none(), "Run waits for review");
    assert!(cx.debug_bounds(code).is_none(), "the command details are closed");

    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds(review).is_none());
    assert!(cx.debug_bounds(run).is_some(), "Run is available in the open request");
    let command = cx.debug_bounds(code).expect("the full command block is visible");
    assert!(command.size.height >= px(54.), "the block shows every command line");
    if !in_pane {
        assert!(cx.update(|window, cx| view.read(cx).inline_focus.is_focused(window)));
    }
}

#[gpui_kit::test]
fn review_opens_the_command_and_run_in_the_pane(cx: &mut TestAppContext) {
    review_long_command(cx, true);
}

#[gpui_kit::test]
fn review_opens_the_command_and_run_in_the_tray(cx: &mut TestAppContext) {
    review_long_command(cx, false);
}

#[gpui_kit::test]
fn run_all_requires_every_waiting_command_to_be_listed(cx: &mut TestAppContext) {
    let (view, cx, _data) = draw_pending_commands(
        cx,
        false,
        vec![
            pending_command("first", "echo first"),
            pending_command("second", "echo second"),
        ],
    );
    assert!(
        cx.debug_bounds("commands-run-all").is_some(),
        "both waiting rows are listed"
    );
    for (open, limit) in [(false, 300.), (true, crate::command_tray::REVIEW_MIN - 1.)] {
        view.update(cx, |view, cx| {
            view.inline_open = open;
            view.inline_limit = limit;
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("commands-run-all").is_none());
        assert!(cx.debug_bounds("commands-decline-all").is_some());
    }

    view.update(cx, |view, cx| {
        view.history_allowed = true;
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("commands-run-all").is_some());
    view.update(cx, |view, cx| {
        view.query = "first".into();
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("command-row-first").is_some());
    assert!(cx.debug_bounds("command-row-second").is_none());
    assert!(cx.debug_bounds("commands-run-all").is_none());
    assert!(cx.debug_bounds("commands-decline-all").is_some());
}

#[gpui_kit::test]
fn a_long_history_draws_only_the_rows_near_the_screen_and_quiet_reads_do_not_redraw(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let data = std::env::temp_dir().join(format!("nexus-commands-pane-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data).unwrap();
    let (runner, _events) = crate::code_run::test_runner(data.clone(), "scope");
    let lists: Arc<Mutex<Vec<Answer>>> = Arc::default();
    let waiting = lists.clone();
    runner.fixture_terminal(move |_, op, _, _| {
        let (answer, receive) = oneshot::channel();
        if op == "list" {
            waiting.lock().unwrap().push(answer);
        }
        receive
    });
    let (host, cx) = cx.add_window_view(|window, cx| {
        cx.set_global(crate::pages::Theme(Palette::for_choice(
            ThemeChoice::Light,
            WindowAppearance::Light,
        )));
        let view = cx.new(|cx| {
            let mut view = SharedTerminals::new(Rc::new(runner), "session".into(), window, cx);
            view.history_allowed = true;
            view.tab = super::Tab::History;
            view
        });
        Host(view, px(680.))
    });
    let view = host.read_with(cx, |host, _| host.0.clone());
    cx.run_until_parked();
    answer_list(&lists, history(None));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    // Newest first: the top rows are the last commands, and only about a screen of them is drawn.
    let rows = drawn(cx);
    assert!(rows.contains(&(COUNT - 1)), "the newest command is on top");
    assert!((5..40).contains(&rows.len()), "drew {} rows", rows.len());

    let list = cx.debug_bounds("commands-pane-list").unwrap();
    for _ in 0..10 {
        cx.simulate_event(ScrollEvent {
            position: list.center(),
            delta: ScrollDelta::Pixels(point(px(0.), px(-360.))),
            ..Default::default()
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    let rows = drawn(cx);
    assert!(!rows.contains(&(COUNT - 1)), "the top scrolled away");
    assert!((5..40).contains(&rows.len()), "drew {} rows", rows.len());
    // 3,600px of 36px rows: the screen starts about 100 rows down.
    let top = *rows.iter().max().unwrap();
    assert!(
        (COUNT - 110..COUNT - 90).contains(&top),
        "the screen starts at command {top}"
    );

    // The pane measures its last draw in real time, and this test moves a simulated clock. On a slow machine the
    // reads would stop 2 s after the last draw, and a quiet read would redraw the ages after `AGES_REFRESH`.
    view.update(cx, |view, cx| {
        view.monitor(true, cx);
        view.last_poll_draw = std::time::Instant::now();
    });
    let redraws = Rc::new(Cell::new(0));
    let count = redraws.clone();
    let _observe = cx.update(|_, cx| cx.observe(&view, move |_, _| count.set(count.get() + 1)));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    answer_list(&lists, history(None));
    cx.run_until_parked();
    assert_eq!(redraws.get(), 0, "a read that changed nothing redrew the pane");

    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    answer_list(&lists, history(Some(5)));
    cx.run_until_parked();
    assert!(redraws.get() > 0, "a changed command redraws the pane");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let rows = drawn(cx);
    assert!(rows.contains(&top), "the reader stays where they were");

    let _ = std::fs::remove_dir_all(&data);
}
