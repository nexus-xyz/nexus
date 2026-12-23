//! A Code session started from the browser, on the protocol's fake server.

use gpui_kit::{Modifiers, MouseMoveEvent, TestAppContext, VisualTestContext};

use super::*;

/// The setup's chats, and two projects with no session: a new one runs on a cloud machine, with Claude.
fn projects() -> Setup {
    let mut setup = setup();
    setup.projects = serde_json::from_value(json!([
        {"id": "pr_1", "name": "website", "org": "org_1"},
        {"id": "pr_2", "name": "docs", "org": "org_1"},
    ]))
    .expect("projects");
    setup.start = serde_json::from_value(json!({
        "projects": {"pr_1": {}, "pr_2": {}},
        "person": {"agent": "claude"},
        "choices": {"where": [{"kind": "cloud"}], "agent": ["claude"]},
    }))
    .expect("a start");
    setup
}

fn press(selector: &'static str, server: &mut Server, cx: &mut VisualTestContext) {
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(at.center(), Modifiers::default());
    settle(server, cx);
}

/// The menus and the buttons are at rest at once.
fn open<'a>(
    chat: Option<&str>,
    cx: &'a mut TestAppContext,
) -> (Entity<NexusWeb>, Server, Rc<Cell<u32>>, &'a mut VisualTestContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    signed_in_with(&projects(), chat, cx)
}

fn settle(server: &mut Server, cx: &mut VisualTestContext) {
    server.settle(cx);
    draw(cx);
}

fn drawn(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

fn project(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Option<String> {
    app.read_with(cx, |app, cx| app.start_project(cx).map(|project| project.name.clone()))
}

/// Picks "website" for the open new chat.
fn pick(server: &mut Server, cx: &mut VisualTestContext) {
    press("launch-project", server, cx);
    press("launch-opens-pr_1", server, cx);
}

#[gpui_kit::test]
fn the_first_message_in_a_project_starts_a_code_session(cx: &mut TestAppContext) {
    let (app, mut server, made, cx) = open(None, cx);
    assert!(!drawn("launch-machine", cx), "a chat has no machine to name");
    pick(&mut server, cx);
    assert_eq!(project(&app, cx).as_deref(), Some("website"));
    assert!(!drawn("launch-project-menu", cx), "a pick closes the menu");
    assert!(drawn("launch-machine", cx));
    // The caret is back in the composer. A second message goes out before the session is there.
    cx.simulate_input("Fix the login");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Then the docs");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    draw(cx);
    assert_eq!(made.get(), 0, "no chat is made");
    let mut calls = server.calls("createSession");
    assert_eq!(calls.len(), 1, "one session: {calls:?}");
    let key = calls[0].as_object_mut().and_then(|call| call.remove("idempotencyKey"));
    assert!(key.is_some(), "a call sent twice must start one session");
    assert_eq!(
        calls[0],
        json!({"project": "pr_1", "text": "Fix the login", "where": {"kind": "cloud"}})
    );
    let sent = server.calls("sendSessionMessage");
    assert_eq!(sent.len(), 1, "the first message went with the start: {sent:?}");
    assert_eq!(sent[0]["text"], "Then the docs");
    app.read_with(cx, |app, _| {
        assert!(app.open().code, "it opens as a Code session");
        assert_eq!(app.open().title, "Fix the login");
        assert_eq!(app.open().id.as_deref(), sent[0]["session"].as_str());
    });
    assert_eq!(shown(&app, cx), ["Fix the login"], "it shows once");
    assert!(
        !drawn("launch-project", cx),
        "a session that started has no project to pick"
    );
}

#[gpui_kit::test]
fn a_new_session_is_a_chat_until_the_person_picks_a_project(cx: &mut TestAppContext) {
    let (app, mut server, made, cx) = open(None, cx);
    assert_eq!(project(&app, cx), None);
    assert!(drawn("composer-attach", cx), "a chat takes files");
    pick(&mut server, cx);
    assert!(
        !drawn("composer-attach", cx),
        "a Code session takes none in the browser"
    );
    press("launch-project", &mut server, cx);
    press("launch-no-project", &mut server, cx);
    assert!(drawn("composer-attach", cx));
    cx.simulate_input("Where to eat?");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(made.get(), 1);
    assert_eq!(server.calls("createSession").len(), 0);
}

#[gpui_kit::test]
fn a_projects_plus_starts_a_session_there(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = open(Some("cs_1"), cx);
    let head = cx.debug_bounds("project-pr_2").expect("the empty project shows");
    cx.simulate_event(MouseMoveEvent {
        position: head.center(),
        pressed_button: None,
        modifiers: Modifiers::default(),
    });
    settle(&mut server, cx);
    press("project-new-pr_2", &mut server, cx);
    assert_eq!(project(&app, cx).as_deref(), Some("docs"));
    app.read_with(cx, |app, _| assert!(app.open().is_empty(), "a new session is open"));
    cx.simulate_input("Write the guide");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(server.calls("createSession")[0]["project"], "pr_2");
}

#[gpui_kit::test]
fn a_start_that_is_refused_gives_the_message_back(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = open(None, cx);
    pick(&mut server, cx);
    server.refuses = Some(("createSession", "start_refused"));
    cx.simulate_input("Fix the login");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(error(&app, cx).as_deref(), Some("Refused."));
    assert_eq!(draft(&app, cx), "Fix the login");
    assert_eq!(project(&app, cx).as_deref(), Some("website"), "its project too");
    // Again, now that the server lets it.
    server.refuses = None;
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert!(app.read_with(cx, |app, _| app.open().code));
}

#[gpui_kit::test]
fn escape_closes_the_project_menu(cx: &mut TestAppContext) {
    let (_, mut server, _, cx) = open(None, cx);
    press("launch-project", &mut server, cx);
    assert!(drawn("launch-project-menu", cx));
    cx.simulate_keystrokes("escape");
    settle(&mut server, cx);
    assert!(!drawn("launch-project-menu", cx));
}

/// What the page keeps when it goes away. The next one starts from it.
#[gpui_kit::test]
fn a_reload_gives_back_the_project_and_what_did_not_go_out(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = open(None, cx);
    let kept = |cx: &mut VisualTestContext| app.read_with(cx, |app, cx| app.to_keep(cx));
    pick(&mut server, cx);
    assert_eq!(kept(cx).project.as_deref(), Some("pr_1"));
    server.drop_connection(cx);
    cx.simulate_input("Fix the login");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Then the docs");
    draw(cx);
    assert_eq!(shown(&app, cx)[0], "Fix the login", "it waits for the connection");
    assert_eq!(kept(cx).texts[""], "Fix the login\n\nThen the docs");
    cx.executor().advance_clock(std::time::Duration::from_secs(30));
    server.settle(cx);
    let id = app.read_with(cx, |app, _| app.open().id.clone()).expect("it started");
    assert_eq!(kept(cx).texts[&id], "Then the docs", "the server has the first one");
}

/// The server says that it starts a session without a project, which none does yet: the message that made a chat then
/// starts a session, on the machine that the page names.
#[gpui_kit::test]
fn with_no_project_a_server_that_offers_it_starts_a_session(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut setup = projects();
    let start = setup.start.as_mut().expect("a start");
    start.projects.insert(String::new(), serde_json::Map::new());
    let (app, mut server, made, cx) = signed_in_with(&setup, None, cx);
    assert_eq!(project(&app, cx), None);
    assert!(drawn("launch-machine", cx), "it runs on a machine of its own");
    assert!(
        !drawn("composer-attach", cx),
        "a session takes no files in the browser yet"
    );
    cx.simulate_input("Where to eat?");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    draw(cx);
    assert_eq!(made.get(), 0, "no chat is made");
    let calls = server.calls("createSession");
    assert_eq!(calls.len(), 1, "one session: {calls:?}");
    assert_eq!(
        (&calls[0]["project"], &calls[0]["text"]),
        (&json!(""), &json!("Where to eat?"))
    );
    app.read_with(cx, |app, _| assert!(app.open().code, "it opens as a session"));
    assert_eq!(shown(&app, cx), ["Where to eat?"]);
}

/// Such as a Gateway with no cloud machines, or an account with no project.
#[gpui_kit::test]
fn a_server_with_nothing_to_start_in_offers_no_project(cx: &mut TestAppContext) {
    let (_, _server, _, cx) = signed_in(None, cx);
    assert!(!drawn("launch-project", cx));
}
