//! Rewind, end and wake: what the app shows for each on a Code session, and what it sends.

use gpui_kit::{Modifiers, MouseButton, TestAppContext, VisualTestContext};

use super::*;

/// One Code session, `cs_c`, with two turns that ended. `change` is put over its row. A turn brings a settled session
/// back, so one of those has no turns.
fn open<'a>(change: &Value, cx: &'a mut TestAppContext) -> (Entity<NexusWeb>, Server, &'a mut VisualTestContext) {
    let mut code = row("cs_c", "Fix the login", "code", "cloud", 6);
    code["agent"] = "claude".into();
    code["listing"] = json!({"pinned": false, "settled": false});
    for (name, value) in change.as_object().into_iter().flatten() {
        code[name] = value.clone();
    }
    let turn = |id: &str, asked: &str| {
        [
            json!({"kind": "user", "text": asked}),
            json!({"kind": "turnStart", "turnId": id}),
            json!({"kind": "text", "id": format!("m_{id}"), "text": "Done.", "parent": null}),
            json!({"kind": "turnEnd", "turnId": id, "status": "completed", "costUsd": 0.4, "durationMs": 9_000,
                "error": null}),
        ]
    };
    let events = if code["listing"]["settled"] == true {
        Vec::new()
    } else {
        [turn("tu_1", "Why does the login fail?"), turn("tu_2", "Fix it")].concat()
    };
    let mut setup = setup();
    let session = json!({"row": code, "events": events});
    setup.sessions.push(serde_json::from_value(session).expect("a session"));
    cx.update(|cx| cx.set_reduce_motion(true));
    let (app, server, _, cx) = signed_in_with(&setup, Some("cs_c"), cx);
    draw(cx);
    (app, server, cx)
}

fn is_drawn(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn press(selector: &'static str, server: &mut Server, cx: &mut VisualTestContext) {
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_mouse_move(at.center(), None, Modifiers::default());
    draw(cx);
    cx.simulate_click(at.center(), Modifiers::default());
    server.settle(cx);
    draw(cx);
}

/// Puts the pointer on a message, by its place in the transcript, which shows its actions.
fn point_at(item: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(item).expect("the message").center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    draw(cx);
    draw(cx);
}

/// The first and the second message.
const FIRST: &str = "code-item-0";
const SECOND: &str = "code-item-3";

fn draft(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> String {
    app.read_with(cx, |app, cx| app.composer.read(cx).value().to_string())
}

#[gpui_kit::test]
fn a_rewind_asks_first_and_brings_the_message_back(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(&json!({}), cx);
    point_at(SECOND, cx);
    press("rewind-5", &mut server, cx);
    assert!(server.calls("rewindSession").is_empty(), "it asks first");
    press("rewind-cancel", &mut server, cx);
    assert!(!is_drawn("rewind-confirm", cx) && server.calls("rewindSession").is_empty());

    point_at(SECOND, cx);
    press("rewind-5", &mut server, cx);
    press("rewind-confirm", &mut server, cx);
    let calls = server.calls("rewindSession");
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!((&calls[0]["session"], &calls[0]["to"]), (&json!("cs_c"), &json!(5)));
    assert_eq!(draft(&app, cx), "Fix it");
    assert!(!is_drawn("rewind-confirm", cx));

    // The message is out of the conversation now: it cannot be the place to go back to again.
    server.emit_in("cs_c", json!({"kind": "rewind", "before": 5, "cursor": null}), cx);
    draw(cx);
    point_at(SECOND, cx);
    assert!(!is_drawn("rewind-5", cx));
    point_at(FIRST, cx);
    assert!(is_drawn("rewind-1", cx));
}

#[gpui_kit::test]
fn a_refused_rewind_says_why_and_leaves_the_composer(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(&json!({}), cx);
    server.refuses = Some(("rewindSession", "invalid_request"));
    point_at(SECOND, cx);
    press("rewind-5", &mut server, cx);
    press("rewind-confirm", &mut server, cx);
    let code = app.read_with(cx, |app, _| app.code.clone()).expect("a Code session");
    let why = code.read_with(cx, |code, _| code.rewind_error());
    assert_eq!(why.as_deref(), Some("Refused."));
    assert!(is_drawn("rewind-confirm", cx), "it can be tried again");
    assert_eq!(draft(&app, cx), "");
}

#[gpui_kit::test]
fn a_rewind_waits_for_the_agent(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(&json!({}), cx);
    server.emit_in("cs_c", json!({"kind": "user", "text": "And a test"}), cx);
    server.emit_in("cs_c", json!({"kind": "turnStart", "turnId": "tu_3"}), cx);
    draw(cx);
    point_at(SECOND, cx);
    press("rewind-5", &mut server, cx);
    assert!(!is_drawn("rewind-confirm", cx));
}

/// Opens the menu of the row in the sidebar.
fn open_menu(server: &mut Server, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds("session-agent-cs_c").expect("the row").center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    server.settle(cx);
    draw(cx);
}

#[gpui_kit::test]
fn ending_a_session_asks_first(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(&json!({}), cx);
    assert!(!is_drawn("session-ended", cx));
    open_menu(&mut server, cx);
    press("chat-end", &mut server, cx);
    assert!(server.calls("stopSession").is_empty(), "it asks first");
    press("chat-end-it", &mut server, cx);
    let calls = server.calls("stopSession");
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["session"], "cs_c");
    assert!(!is_drawn("chat-row-menu", cx));
}

#[gpui_kit::test]
fn an_ended_session_can_only_be_read(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(&json!({"state": "stopped"}), cx);
    assert!(is_drawn("session-ended", cx) && !is_drawn("send", cx));
    point_at(SECOND, cx);
    assert!(!is_drawn("rewind-5", cx));
    open_menu(&mut server, cx);
    assert!(is_drawn("chat-delete", cx) && !is_drawn("chat-end", cx));
}

/// What the app sent to bring the session of `listing` back.
fn brought_back(listing: &Value, cx: &mut TestAppContext) -> Value {
    let (app, mut server, cx) = open(&json!({"listing": listing}), cx);
    // A session put aside is behind "Show more".
    app.update(cx, |app, cx| {
        let sidebar = app.shell.sidebar.clone();
        sidebar.update(cx, |sb, _| {
            _ = sb.section_show_all.insert(crate::chat_list::SECTION.into())
        });
        app.toggle_row_menu("cs_c", cx);
    });
    draw(cx);
    if !is_drawn("chat-bring-back", cx) {
        return Value::Null;
    }
    press("chat-bring-back", &mut server, cx);
    server.calls("updateSession").remove(0)
}

#[gpui_kit::test]
fn a_snoozed_session_wakes(cx: &mut TestAppContext) {
    let until = "2999-01-01T09:00:00Z";
    let sent = brought_back(&json!({"pinned": false, "settled": false, "snoozedUntil": until}), cx);
    assert_eq!(sent["snoozedUntil"], "1970-01-01T00:00:00Z");
    assert_eq!(sent.get("settled"), None);
}

#[gpui_kit::test]
fn a_settled_session_comes_back(cx: &mut TestAppContext) {
    let sent = brought_back(&json!({"pinned": false, "settled": true}), cx);
    assert_eq!((&sent["settled"], sent.get("snoozedUntil")), (&json!(false), None));
}

#[gpui_kit::test]
fn a_session_in_its_place_has_nothing_to_bring_back(cx: &mut TestAppContext) {
    let past = json!({"pinned": true, "settled": false, "snoozedUntil": "2020-01-01T09:00:00Z"});
    assert_eq!(brought_back(&past, cx), Value::Null);
}
