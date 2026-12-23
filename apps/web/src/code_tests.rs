//! A Code session in the browser, on the protocol's fake server: what shows, what the agent asks, and what the app
//! sends for each answer.

use gpui_kit::{
    ClipboardItem, EntityInputHandler, Modifiers, MouseButton, TestAppContext, VisualTestContext, px, size,
};

use super::*;
use crate::code::{Side, Terminal};

/// One cloud Code session, `cs_c`, whose first turn ended and whose second one runs.
fn code_setup() -> Setup {
    let mut code = row("cs_c", "Fix the login", "code", "cloud", 6);
    code["agent"] = "claude".into();
    code["busy"] = true.into();
    code["project"] = "pr_1".into();
    let events = json!([
        {"kind": "user", "text": "Why does the login fail?"},
        {"kind": "turnStart", "turnId": "tu_1"},
        {"kind": "tool", "id": "t_1", "name": "Bash", "input": {"command": "npm test"}, "summary": "npm test"},
        {"kind": "toolResult", "id": "t_1", "output": "1 failed", "isError": true, "truncated": false},
        {"kind": "text", "id": "m_1", "text": "The token is read too late.", "parent": null},
        {"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "costUsd": 0.4, "durationMs": 62_000,
         "error": null},
        {"kind": "user", "text": "Fix it"},
        {"kind": "turnStart", "turnId": "tu_2"},
    ]);
    let mut setup = setup();
    setup.projects = serde_json::from_value(json!([
        {"id": "pr_1", "name": "website", "org": "org_1"},
        {"id": "pr_2", "name": "empty", "org": "org_1"},
    ]))
    .expect("projects");
    setup
        .sessions
        .push(serde_json::from_value(json!({"row": code, "events": events})).expect("a session"));
    setup
}

fn open(cx: &mut TestAppContext) -> (Entity<NexusWeb>, Server, &mut VisualTestContext) {
    let (app, server, _, cx) = signed_in_with(&code_setup(), Some("cs_c"), cx);
    draw(cx);
    (app, server, cx)
}

fn asks(server: &mut Server, id: &str, tool: &str, input: Value, cx: &mut VisualTestContext) {
    let ask = json!({"kind": "approval", "requestId": id, "toolUseId": null, "tool": tool, "input": input,
        "description": null, "suggestions": []});
    server.emit_in("cs_c", ask, cx);
    // The fields of a card are made in its first frame, and the keys go to it in the next.
    draw(cx);
    draw(cx);
}

fn press(selector: &'static str, server: &mut Server, cx: &mut VisualTestContext) {
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(at.center(), Modifiers::default());
    server.settle(cx);
    draw(cx);
}

/// What the app sent for one answer, without its key.
fn answer(server: &Server) -> Value {
    let mut calls = server.calls("answerSessionPrompt");
    assert_eq!(calls.len(), 1, "one answer goes out: {calls:?}");
    let mut call = calls.remove(0);
    let key = call.as_object_mut().and_then(|call| call.remove("idempotencyKey"));
    assert!(key.is_some(), "a call sent twice must count once");
    call
}

#[gpui_kit::test]
fn a_code_session_reads_as_on_desktop(cx: &mut TestAppContext) {
    let (app, _server, cx) = open(cx);
    assert!(app.read_with(cx, |app, _| app.open().code));
    let said = shown(&app, cx);
    assert_eq!(
        said,
        [
            "Why does the login fail?",
            "Bash npm test failed: 1 failed",
            "The token is read too late.",
            "Fix it",
        ]
    );
    // Desktop's own rows, not a chat's messages.
    assert!(cx.debug_bounds("code-item-0").is_some());
    assert!(cx.debug_bounds("message-0").is_none());
    assert!(app.read_with(cx, |app, _| app.open().stoppable), "its second turn runs");
}

/// The to-do list is in the bar over the composer, and not in the conversation too.
#[gpui_kit::test]
fn the_agents_to_do_list_shows_once(cx: &mut TestAppContext) {
    let (_app, mut server, cx) = open(cx);
    let todos = json!([{"content": "Read the tests", "status": "in_progress", "activeForm": "Reading the tests"}]);
    let call = json!({"kind": "tool", "id": "t_9", "name": "TodoWrite", "input": {"todos": todos}, "summary": ""});
    server.emit_in("cs_c", call, cx);
    draw(cx);
    assert!(drawn("todo-bar", cx), "the bar is over the composer");
    assert!(!drawn("plan-steps", cx), "the conversation has no second list");
}

#[gpui_kit::test]
fn a_session_on_a_computer_does_not_show(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(cx);
    assert_eq!(
        listed(&app, cx),
        ["Trip to Lisbon", "Release plan", "Fix the login"],
        "cloud chats and cloud Code sessions, and nothing local"
    );
    app.update(cx, |app, cx| app.open_chat("cs_4".into(), cx));
    server.settle(cx);
    draw(cx);
    app.read_with(cx, |app, _| {
        assert!(app.open().missing);
        assert!(app.open().messages.is_empty());
    });
}

/// Whether `selector` is drawn.
fn drawn(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

#[gpui_kit::test]
fn a_session_sits_under_its_project_with_its_subsessions(cx: &mut TestAppContext) {
    let mut setup = code_setup();
    let mut child = row("cs_d", "Write the test", "code", "cloud", 6);
    child["project"] = "pr_1".into();
    child["parent"] = "cs_c".into();
    setup
        .sessions
        .push(serde_json::from_value(json!({"row": child})).expect("a session"));
    let (_app, mut server, _, cx) = signed_in_with(&setup, Some("cs_c"), cx);
    assert!(drawn("project-pr_1", cx) && drawn("project-count-pr_1", cx));
    assert!(drawn("projects-head", cx), "Projects is over them");
    assert!(drawn("session-agent-cs_c", cx), "the row has its agent's logo");
    assert!(
        drawn("project-pr_2", cx) && !drawn("project-count-pr_2", cx),
        "an empty project is here to start in, with no count"
    );
    let bounds = |selector: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(selector).expect(selector);
    let (parent, child) = (bounds("code-cs_c-title", cx), bounds("code-cs_d-title", cx));
    assert!(
        child.top() > parent.top() && child.left() > parent.left(),
        "under it, and in"
    );
    // The parent's caret folds its subsessions, and the project's head folds them all.
    press("session-fold-cs_c", &mut server, cx);
    assert!(drawn("code-cs_c-title", cx) && !drawn("code-cs_d-title", cx));
    press("project-pr_1", &mut server, cx);
    assert!(!drawn("code-cs_c-title", cx));
}

#[gpui_kit::test]
fn a_server_that_tells_no_projects_leaves_the_sessions_in_general(cx: &mut TestAppContext) {
    let mut setup = code_setup();
    setup.projects.clear();
    let (app, _server, _, cx) = signed_in_with(&setup, None, cx);
    assert!(drawn("code-cs_c-title", cx) && !drawn("project-pr_1", cx));
    assert!(!drawn("projects-head", cx), "a head over nothing");
    assert_eq!(listed(&app, cx), ["Fix the login", "Trip to Lisbon", "Release plan"]);
}

#[gpui_kit::test]
fn a_permission_goes_out_once_and_its_card_goes(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(cx);
    // Only a request whose agent suggests it can be allowed for the rest of the session.
    let ask = json!({"kind": "approval", "requestId": "rq_1", "toolUseId": null, "tool": "Bash",
        "input": {"command": "npm test"}, "description": null,
        "suggestions": [{"type": "acceptForSession", "label": "Allow npm test", "raw": "acceptForSession"}]});
    server.emit_in("cs_c", ask, cx);
    draw(cx);
    draw(cx);
    for shows in [
        "permission-allow-rq_1",
        "permission-session-rq_1",
        "permission-deny-rq_1",
    ] {
        assert!(cx.debug_bounds(shows).is_some(), "{shows}");
    }
    assert!(
        cx.debug_bounds("permission-always-rq_1").is_none(),
        "the protocol has no \"Allow always\""
    );
    press("permission-session-rq_1", &mut server, cx);
    assert_eq!(
        answer(&server),
        json!({"session": "cs_c", "requestId": "rq_1", "decision": "allowSession"})
    );
    assert!(cx.debug_bounds("permission-allow-rq_1").is_none());
}

#[gpui_kit::test]
fn a_collapsed_browser_approval_needs_review_only_if_details_are_hidden(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(cx);
    asks(&mut server, "rq_open", "Bash", json!({"command": "git status"}), cx);
    asks(&mut server, "rq_ready", "Bash", json!({"command": "git diff"}), cx);
    asks(
        &mut server,
        "rq_hidden",
        "Bash",
        json!({"command": "make", "args": ["check"]}),
        cx,
    );

    assert!(!drawn("permission-quick-allow-rq_hidden", cx));
    assert!(!drawn("permission-allow-rq_hidden", cx));
    press("permission-quick-allow-rq_ready", &mut server, cx);
    let first = json!({"session": "cs_c", "requestId": "rq_ready", "decision": "allow"});
    assert_eq!(answer(&server), first);

    press("permission-quick-review-rq_hidden", &mut server, cx);
    assert!(drawn("permission-allow-rq_hidden", cx));
    assert_eq!(answer(&server), first, "opening the full request sends no answer");
}

/// The server knows the prompt before this browser sees its full event.
fn summary_only(server: &mut Server, omit: bool, cx: &mut VisualTestContext) -> Value {
    let event = json!({
        "kind": "approval", "requestId": "rq_waiting", "toolUseId": null,
        "tool": "Bash", "input": {"command": "make check"},
        "description": "Run the checks", "suggestions": []
    });
    server.fake.emit(&json!({"session": "cs_c", "event": event}));
    let side = server.side.as_mut().expect("a connection");
    let mut approval = None;
    while let Received::Frame(frame) = server.fake.receive() {
        if frame["event"] == "sessionEvents" {
            approval = Some(frame);
        } else {
            side.send(Incoming::Text(frame.to_string()));
        }
    }
    let approval = approval.expect("the stored approval frame");
    let stored = &approval["payload"]["events"][0];
    assert_eq!(stored["event"]["requestId"], "rq_waiting");
    if omit {
        let mut missing = approval.clone();
        missing["payload"]["events"][0]["event"] = json!({
            "kind": "omitted", "bytes": 33_554_433, "reason": "This event is too large to send."
        });
        side.send(Incoming::Text(missing.to_string()));
    }
    let live = json!({
        "event": "sessionLive", "sub": approval["sub"], "payload": {
            "session": "cs_c", "head": stored["seq"], "partials": [], "turn": null,
            "prompts": [{"requestId": "rq_waiting", "kind": "approval", "summary": "Run the checks", "options": [
                {"decision": "allow", "label": "Allow"},
                {"decision": "allowSession", "label": "Allow for this session"},
                {"decision": "deny", "label": "Deny"}
            ]}]
        }
    });
    side.send(Incoming::Text(live.to_string()));
    server.settle(cx);
    draw(cx);
    draw(cx);
    approval
}

fn assert_summary_only(server: &mut Server, cx: &mut VisualTestContext) {
    assert!(drawn("permission-deny-rq_waiting", cx));
    assert!(!drawn("permission-allow-rq_waiting", cx));
    assert!(!drawn("permission-session-rq_waiting", cx));
    assert!(!drawn("permission-quick-allow-rq_waiting", cx));
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert!(server.calls("answerSessionPrompt").is_empty());
}

#[gpui_kit::test]
fn a_browser_deny_leaves_the_previous_requests_reason_behind(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(cx);
    asks(&mut server, "rq_first", "Bash", json!({"command": "make clean"}), cx);
    asks(&mut server, "rq_next", "Bash", json!({"command": "make check"}), cx);
    press("permission-reason-open-rq_first", &mut server, cx);
    cx.simulate_input("Keep the build artifacts");
    server.emit_in(
        "cs_c",
        json!({"kind": "approvalResolved", "requestId": "rq_first", "decision": "deny"}),
        cx,
    );
    draw(cx);
    press("permission-deny-rq_next", &mut server, cx);
    assert_eq!(
        answer(&server),
        json!({"session": "cs_c", "requestId": "rq_next", "decision": "deny"})
    );
}

#[gpui_kit::test]
fn a_pending_browser_approval_can_be_allowed_when_its_event_arrives(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(cx);
    let approval = summary_only(&mut server, false, cx);
    assert_summary_only(&mut server, cx);
    server
        .side
        .as_mut()
        .expect("a connection")
        .send(Incoming::Text(approval.to_string()));
    server.settle(cx);
    draw(cx);
    press("permission-allow-rq_waiting", &mut server, cx);
    assert_eq!(
        answer(&server),
        json!({"session": "cs_c", "requestId": "rq_waiting", "decision": "allow"})
    );
}

#[gpui_kit::test]
fn a_browser_approval_whose_event_was_omitted_can_only_be_denied(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(cx);
    summary_only(&mut server, true, cx);
    assert_summary_only(&mut server, cx);
    press("permission-deny-rq_waiting", &mut server, cx);
    assert_eq!(answer(&server)["decision"], "deny");
}

#[gpui_kit::test]
fn an_older_pending_approval_loads_on_open_and_reconnect(cx: &mut TestAppContext) {
    let mut setup = code_setup();
    let session = setup
        .sessions
        .iter_mut()
        .find(|session| session.row["id"] == "cs_c")
        .expect("Code session");
    let notices = (0..101).map(|index| json!({"kind": "notice", "text": format!("Log item {index}")}));
    session.events.extend(notices.clone());
    session.events.push(json!({
        "kind": "approval", "requestId": "rq_older", "toolUseId": null,
        "tool": "Bash", "input": {"command": "make check"},
        "description": null, "suggestions": []
    }));
    session.events.extend(notices);
    let head = session.events.len();
    let (_, mut server, _, cx) = signed_in_with(&setup, Some("cs_c"), cx);
    assert!(
        drawn("permission-allow-rq_older", cx),
        "the full event loads between history pages"
    );
    assert_eq!(server.calls("watchSession").last().expect("fresh watch")["after"], 0);

    server.drop_connection(cx);
    cx.executor().advance_clock(Duration::from_secs(30));
    server.settle(cx);
    assert_eq!(
        server.calls("watchSession").last().expect("reopened watch")["after"],
        head
    );
    assert!(
        drawn("permission-allow-rq_older", cx),
        "the full event stays available after reconnect"
    );
}

#[gpui_kit::test]
fn an_enter_meant_for_the_composer_allows_nothing(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(cx);
    cx.simulate_input("and add a te");
    asks(&mut server, "rq_1", "Bash", json!({"command": "rm -r dist"}), cx);
    cx.simulate_input("st");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(server.calls("answerSessionPrompt"), Vec::<Value>::new());
    assert_eq!(server.calls("sendSessionMessage")[0]["text"], "and add a test");
    assert_eq!(waiting(&app, cx), ["and add a test"]);
}

/// The log has a message from the moment it waits, and so has the server's list, which also names its turn.
#[gpui_kit::test]
fn another_apps_waiting_message_shows_once_and_can_be_taken_back(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(cx);
    server.emit_in("cs_c", json!({"kind": "user", "text": "Then the docs"}), cx);
    let args = json!({"session": "cs_c", "text": "Then the docs", "idempotencyKey": "k_other"});
    server
        .fake
        .send(json!({"id": 9001, "call": "sendSessionMessage", "args": args}));
    server.settle(cx);
    assert_eq!(waiting(&app, cx), ["Then the docs"]);
    app.update(cx, |app, cx| {
        let key = app.open().waiting[0].key.clone();
        app.chat()
            .update(cx, |chat, cx| chat.change_waiting(&key, QueueChange::Cancel, cx));
    });
    server.settle(cx);
    assert_eq!(waiting(&app, cx), Vec::<String>::new());
}

#[gpui_kit::test]
fn escape_stops_the_turn_but_not_while_a_permission_waits(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(cx);
    assert!(drawn("code-working-line", cx), "the turn runs");
    asks(&mut server, "rq_1", "Bash", json!({"command": "npm test"}), cx);
    // As on Desktop, the composer offers no Stop while the agent waits for the person, and only the card says so.
    assert!(!app.read_with(cx, |app, _| app.open().stoppable));
    assert!(!drawn("code-working-line", cx));
    cx.simulate_keystrokes("escape");
    server.settle(cx);
    assert_eq!(server.calls("interruptSession"), Vec::<Value>::new());
    press("permission-deny-rq_1", &mut server, cx);
    assert_eq!(answer(&server)["decision"], "deny");
    cx.simulate_keystrokes("escape");
    server.settle(cx);
    assert_eq!(server.calls("interruptSession").len(), 1);
}

#[gpui_kit::test]
fn a_question_takes_the_composers_place_and_its_answers_go_by_question(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(cx);
    let option = |label: &str| json!({"label": label, "description": ""});
    let questions = json!({"questions": [
        {"question": "Which library?", "header": "Library", "multiSelect": false,
         "options": [option("Luxon"), option("date-fns")]},
        {"question": "Which browsers?", "header": "Browsers", "multiSelect": true,
         "options": [option("Chrome"), option("Safari")]},
    ]});
    asks(&mut server, "rq_1", "AskUserQuestion", questions, cx);
    assert!(cx.debug_bounds("composer-surface").is_none());
    // The keys pick, as on Desktop: the second library, which goes on by itself, then both browsers.
    cx.simulate_keystrokes("2");
    draw(cx);
    draw(cx);
    cx.simulate_keystrokes("1 2 enter");
    draw(cx);
    draw(cx);
    press("question-submit", &mut server, cx);
    let sent = answer(&server);
    assert_eq!(sent["decision"], "allow");
    assert_eq!(
        sent["answers"],
        json!({"Which library?": ["date-fns"], "Which browsers?": ["Chrome", "Safari"]})
    );
    assert!(cx.debug_bounds("composer-surface").is_some(), "the composer is back");
    cx.simulate_input("Thanks");
    draw(cx);
}

/// The dock scrolled the whole card, so what sends the answer was out of sight in a short window.
#[gpui_kit::test]
fn a_long_question_and_a_plan_keep_their_answers_in_view(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(cx);
    let options: Vec<Value> = (1..=6)
        .map(|n| json!({"label": format!("Library {n}"), "description": "What it is good for"}))
        .collect();
    let questions = json!({"questions": [{"question": "Which library?", "header": "Library", "options": options}]});
    asks(&mut server, "rq_1", "AskUserQuestion", questions, cx);
    let in_view = |selector: &'static str, height: f32, cx: &mut VisualTestContext| {
        cx.simulate_resize(size(px(1000.), px(height)));
        // The card takes the room of the frame before.
        draw(cx);
        draw(cx);
        let button = cx.debug_bounds(selector).expect("the card has its answers");
        assert!(button.bottom() < px(height - 28.), "{selector} at {height}: {button:?}");
    };
    in_view("question-submit", 800., cx);
    in_view("question-submit", 420., cx);
    press("question-skip", &mut server, cx);
    let steps: String = (1..=30).map(|n| format!("{n}. Do step {n}.\n")).collect();
    asks(
        &mut server,
        "rq_2",
        "ExitPlanMode",
        json!({"plan": format!("# Test it\n\n{steps}")}),
        cx,
    );
    in_view("plan-implement", 800., cx);
    in_view("plan-implement", 420., cx);
}

#[gpui_kit::test]
fn a_plans_yes_starts_it_with_edits_allowed(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(cx);
    asks(
        &mut server,
        "rq_1",
        "ExitPlanMode",
        json!({"plan": "# Fix the login\n\n1. Read the token first."}),
        cx,
    );
    press("plan-implement", &mut server, cx);
    assert_eq!(answer(&server)["decision"], "allow");
    let configured = server.calls("configureSession");
    assert_eq!(configured.len(), 1, "{configured:?}");
    assert_eq!(configured[0]["session"], "cs_c");
    assert_eq!(configured[0]["mode"], "acceptEdits");
}

#[gpui_kit::test]
fn an_answer_the_server_refuses_keeps_the_card(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(cx);
    asks(&mut server, "rq_1", "Bash", json!({"command": "npm test"}), cx);
    server.refuses = Some(("answerSessionPrompt", "internal_error"));
    press("permission-allow-rq_1", &mut server, cx);
    assert!(cx.debug_bounds("permission-allow-rq_1").is_some());
    // Another app answered it: there is nothing left to ask.
    server.refuses = Some(("answerSessionPrompt", "prompt_not_open"));
    press("permission-allow-rq_1", &mut server, cx);
    assert!(cx.debug_bounds("permission-allow-rq_1").is_none());
}

#[gpui_kit::test]
fn a_machine_that_does_not_answer_is_said_until_it_does(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(cx);
    assert!(cx.debug_bounds("machine-unreachable").is_none());
    server.refuses = Some(("sendSessionMessage", "host_offline"));
    cx.simulate_input("Are you there?");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    draw(cx);
    assert!(cx.debug_bounds("machine-unreachable").is_some());
    assert!(cx.debug_bounds("code-trouble").is_none(), "it is said once");
    assert_eq!(draft(&app, cx), "Are you there?", "the message is not lost");
    server.refuses = None;
    server.emit_in(
        "cs_c",
        json!({"kind": "text", "id": "m_2", "text": "Back.", "parent": null}),
        cx,
    );
    draw(cx);
    assert!(cx.debug_bounds("machine-unreachable").is_none());
}

#[gpui_kit::test]
fn a_session_whose_machine_starts_says_so(cx: &mut TestAppContext) {
    let mut setup = code_setup();
    for session in &mut setup.sessions {
        session.row["state"] = "starting".into();
    }
    let (_app, _server, _, cx) = signed_in_with(&setup, Some("cs_c"), cx);
    draw(cx);
    assert!(cx.debug_bounds("machine-starting").is_some());
}

/// `cs_c` with a folder: one file changed, one new, and one git ignores.
fn with_folder(cx: &mut TestAppContext, folder: Value) -> (Entity<NexusWeb>, Server, &mut VisualTestContext) {
    let mut setup = code_setup();
    let session = setup.sessions.last_mut().expect("cs_c");
    session.workspace = Some(serde_json::from_value(folder).expect("a folder"));
    let (app, mut server, _, cx) = signed_in_with(&setup, Some("cs_c"), cx);
    draw(cx);
    assert!(
        server.calls("watchSessionChanges").is_empty(),
        "closed, the pane follows nothing"
    );
    press("toggle-side-pane", &mut server, cx);
    (app, server, cx)
}

fn folder() -> Value {
    json!({"files": {
        "src/login page.ts": {"text": "one\nthree\n", "was": "one\ntwo\n", "git": "tracked"},
        "src/new.ts": {"text": "new\n", "git": "untracked"},
        "notes.txt": {"text": "mine", "git": "ignored"},
    }})
}

fn changed(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Vec<String> {
    app.read_with(cx, |app, cx| {
        let code = app.code.as_ref().expect("a Code session").read(cx);
        match code.side().expect("the pane is open") {
            Side::Changes(changes) => changes.read(cx).paths(cx),
            _ => panic!("Changes does not show"),
        }
    })
}

/// The agent writes a file, and its step ends.
fn agent_writes(path: &str, text: &str, server: &mut Server, cx: &mut VisualTestContext) {
    let step = json!({"kind": "toolResult", "id": "t_2", "output": "", "isError": false, "truncated": false});
    server
        .fake
        .emit(&json!({"session": "cs_c", "file": {"path": path, "text": text}}));
    server.fake.emit(&json!({"session": "cs_c", "event": step}));
    server.settle(cx);
    cx.executor().advance_clock(Duration::from_secs(1));
    server.settle(cx);
    draw(cx);
}

#[gpui_kit::test]
fn the_side_pane_shows_what_the_session_changed(cx: &mut TestAppContext) {
    let (app, mut server, cx) = with_folder(cx, folder());
    assert!(drawn("side-tab-Changes", cx) && drawn("changes-diff", cx));
    assert_eq!(changed(&app, cx), ["src/login page.ts", "src/new.ts"]);

    // The agent writes another file: the list and its diff come by themselves, after the pause between two readings.
    server
        .fake
        .emit(&json!({"session": "cs_c", "file": {"path": "src/later.ts", "text": "later\n"}}));
    server.settle(cx);
    cx.executor().advance_clock(Duration::from_secs(1));
    server.settle(cx);
    draw(cx);
    assert_eq!(changed(&app, cx), ["src/later.ts", "src/login page.ts", "src/new.ts"]);

    // The same number of lines: the server's list stays the same, and says nothing.
    let lists = server.calls("getSessionDiff").len();
    agent_writes("src/later.ts", "newer\n", &mut server, cx);
    assert_eq!(
        server.calls("getSessionDiff").len(),
        lists + 3,
        "each file's diff is read again"
    );

    press("close-side-pane", &mut server, cx);
    assert!(!drawn("changes", cx) && drawn("toggle-side-pane", cx));
    assert!(app.read_with(cx, |app, cx| {
        app.code.as_ref().is_some_and(|code| code.read(cx).side().is_none())
    }));
}

/// Where the pane and the conversation do not fit side by side, the pane covers it, and a press closes it again.
#[gpui_kit::test]
fn the_side_pane_closes_at_every_width(cx: &mut TestAppContext) {
    let (_app, mut server, cx) = with_folder(cx, folder());
    for (width, beside) in [
        (1000., true),
        (980., false),
        (800., false),
        (640., false),
        (390., false),
        (320., false),
    ] {
        cx.simulate_resize(size(px(width), px(800.)));
        assert_eq!(drawn("transcript", cx), beside, "the conversation at {width}");
        let close = cx.debug_bounds("close-side-pane").expect("the pane is open");
        assert!(
            close.left() >= px(0.) && close.right() <= px(width),
            "{close:?} at {width}"
        );
        press("close-side-pane", &mut server, cx);
        assert!(!drawn("changes", cx) && drawn("transcript", cx), "closed at {width}");
        press("toggle-side-pane", &mut server, cx);
        assert!(drawn("changes", cx), "open again at {width}");
    }
}

#[gpui_kit::test]
fn a_pick_asks_for_its_own_changes(cx: &mut TestAppContext) {
    let (_app, mut server, cx) = with_folder(cx, folder());
    press("changes-source", &mut server, cx);
    press("changes-pick-1", &mut server, cx);
    let against: Vec<Value> = server
        .calls("watchSessionChanges")
        .into_iter()
        .map(|call| call["against"]["kind"].clone())
        .collect();
    assert_eq!(against, ["base", "head"]);
    let diffs = server.calls("getSessionDiff");
    assert_eq!(
        diffs.last().map(|call| call["against"]["kind"].clone()),
        Some("head".into())
    );
    assert!(
        drawn("changes-diff", cx) && !drawn("changes-pick-1", cx),
        "the menu is closed"
    );
}

#[gpui_kit::test]
fn a_file_too_large_to_show_keeps_its_name(cx: &mut TestAppContext) {
    let mut setup = code_setup();
    setup.limits.insert("diffBytes".into(), 20.into());
    let big = "a line that is long\n".repeat(3);
    let files = json!({"files": {
        "big.txt": {"text": big, "git": "untracked"},
        "small.txt": {"text": "x\n", "git": "untracked"},
    }});
    setup.sessions.last_mut().expect("cs_c").workspace = Some(serde_json::from_value(files).expect("a folder"));
    let (app, mut server, _, cx) = signed_in_with(&setup, Some("cs_c"), cx);
    draw(cx);
    press("toggle-side-pane", &mut server, cx);
    assert_eq!(changed(&app, cx), ["big.txt", "small.txt"]);
    assert!(drawn("changes-cut", cx), "the pane says that it is cut short");
}

#[gpui_kit::test]
fn a_folder_with_nothing_to_show_says_why(cx: &mut TestAppContext) {
    let (_app, _server, cx) = with_folder(cx, json!({"files": {}}));
    assert!(drawn("changes-empty", cx) && drawn("changes-source", cx));
}

#[gpui_kit::test]
fn a_folder_with_no_repository_offers_no_picks(cx: &mut TestAppContext) {
    let (_app, _server, cx) = with_folder(cx, json!({"repository": false, "files": {"a.txt": {"text": "a"}}}));
    assert!(drawn("changes", cx) && !drawn("changes-source", cx));
}

fn files<T>(app: &Entity<NexusWeb>, cx: &mut VisualTestContext, read: impl Fn(&crate::code::Files) -> T) -> T {
    app.read_with(cx, |app, cx| {
        match app.code.as_ref().expect("a Code session").read(cx).side() {
            Some(Side::Files(files)) => read(files.read(cx)),
            _ => panic!("Files does not show"),
        }
    })
}

#[gpui_kit::test]
fn the_tree_reads_a_folder_when_it_opens(cx: &mut TestAppContext) {
    let (app, mut server, cx) = with_folder(cx, folder());
    press("side-tab-Files", &mut server, cx);
    assert_eq!(files(&app, cx, |files| files.tree()), ["src •", "notes.txt"]);
    assert_eq!(
        server.calls("listSessionFiles").len(),
        1,
        "the folder inside waits for its press"
    );

    press("file-src", &mut server, cx);
    assert_eq!(
        files(&app, cx, |files| files.tree()),
        ["src •", "  login page.ts M", "  new.ts A", "notes.txt"]
    );
    press("file-src/new.ts", &mut server, cx);
    assert_eq!(files(&app, cx, |files| files.text()).as_deref(), Some("new\n"));

    // The agent writes to the file that is open, with as many lines as before.
    agent_writes("src/new.ts", "newer\n", &mut server, cx);
    assert_eq!(files(&app, cx, |files| files.text()).as_deref(), Some("newer\n"));

    press("file-back", &mut server, cx);
    press("file-src", &mut server, cx);
    assert_eq!(files(&app, cx, |files| files.tree()), ["src •", "notes.txt"]);
}

#[gpui_kit::test]
fn the_filter_finds_files_in_folders_that_are_closed(cx: &mut TestAppContext) {
    let (app, mut server, cx) = with_folder(cx, folder());
    press("side-tab-Files", &mut server, cx);
    press("files-filter", &mut server, cx);
    cx.simulate_input("LOGIN");
    cx.executor().advance_clock(Duration::from_secs(1));
    server.settle(cx);
    assert_eq!(files(&app, cx, |files| files.tree()), ["src/login page.ts M"]);
}

#[gpui_kit::test]
fn a_long_file_is_read_in_ranges(cx: &mut TestAppContext) {
    let mut setup = code_setup();
    setup.limits.insert("fileBytes".into(), 10.into());
    let long = "one line of text\n".repeat(4);
    let folder = json!({"files": {"long.txt": {"text": long}, "picture.png": {"base64": "/9j/AA=="}}});
    setup.sessions.last_mut().expect("cs_c").workspace = Some(serde_json::from_value(folder).expect("a folder"));
    let (app, mut server, _, cx) = signed_in_with(&setup, Some("cs_c"), cx);
    draw(cx);
    press("toggle-side-pane", &mut server, cx);
    press("side-tab-Files", &mut server, cx);
    press("file-long.txt", &mut server, cx);
    assert_eq!(files(&app, cx, |files| files.text()), Some(long));
    press("file-back", &mut server, cx);
    press("file-picture.png", &mut server, cx);
    assert_eq!(
        files(&app, cx, |files| files.text()),
        None,
        "bytes that are not text do not show as text"
    );
}

/// `cs_c` with a shell that has printed `output`, and the Terminal tab open on it.
fn with_shell<'a>(cx: &'a mut TestAppContext, output: &str) -> (Entity<NexusWeb>, Server, &'a mut VisualTestContext) {
    let mut setup = code_setup();
    if !output.is_empty() {
        let shell = json!({"id": "tm_1", "kind": "shell", "output": output});
        let session = setup.sessions.last_mut().expect("cs_c");
        session.terminals = vec![serde_json::from_value(shell).expect("a shell")];
    }
    let (app, mut server, _, cx) = signed_in_with(&setup, Some("cs_c"), cx);
    draw(cx);
    press("toggle-side-pane", &mut server, cx);
    press("side-tab-Terminal", &mut server, cx);
    settle(&mut server, cx);
    (app, server, cx)
}

/// Draws, so the terminal learns its size, and lets the server answer.
fn settle(server: &mut Server, cx: &mut VisualTestContext) {
    for _ in 0..3 {
        draw(cx);
        server.settle(cx);
    }
    cx.executor().advance_clock(Duration::from_secs(1));
    server.settle(cx);
    draw(cx);
}

fn shell(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Entity<Terminal> {
    app.read_with(cx, |app, cx| {
        match app.code.as_ref().expect("a Code session").read(cx).side() {
            Some(Side::Terminal(terminal)) => terminal.clone(),
            _ => panic!("Terminal does not show"),
        }
    })
}

fn shell_text(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> (String, Option<String>) {
    let terminal = shell(app, cx);
    terminal.read_with(cx, |terminal, _| {
        (terminal.text(), terminal.says().map(|note| note.to_string()))
    })
}

/// What was written to the shell, in order.
fn written(server: &Server) -> String {
    use base64::Engine as _;
    let bytes = server.calls("writeTerminal").into_iter().flat_map(|call| {
        let data = call["data"].as_str().expect("base64").to_owned();
        base64::engine::general_purpose::STANDARD.decode(data).expect("base64")
    });
    String::from_utf8(bytes.collect()).expect("text")
}

#[gpui_kit::test]
fn a_shell_opens_at_the_panes_size_and_takes_the_keys_in_order(cx: &mut TestAppContext) {
    let (app, mut server, cx) = with_shell(cx, "");
    let opened = server.calls("openTerminal");
    assert_eq!(opened.len(), 1);
    assert_ne!(
        (&opened[0]["cols"], &opened[0]["rows"]),
        (&json!(80), &json!(24)),
        "the pane's own size"
    );
    // The fake shell prints what it reads. Tab is the shell's, not the page's.
    cx.simulate_keystrokes("l s space - a tab shift-tab up ctrl-c");
    settle(&mut server, cx);
    assert_eq!(written(&server), "ls -a\t\u{1b}[Z\u{1b}[A\u{3}");
    assert_eq!(shell_text(&app, cx).0, "ls -a");
}

#[gpui_kit::test]
fn the_tab_comes_back_to_the_shell_that_runs(cx: &mut TestAppContext) {
    // The program asked for the cursor's place before this page came: nobody waits for that answer now.
    let (app, mut server, cx) = with_shell(cx, "$ make\r\nready\r\n\u{1b}[6n$ ");
    assert!(server.calls("openTerminal").is_empty());
    assert_eq!(shell_text(&app, cx).0, "$ make\nready\n$");
    assert_eq!(server.calls("resizeTerminal").len(), 1, "it takes this pane's size");
    assert_eq!(written(&server), "");

    // Asked now, the terminal answers.
    let print = |text: &str| json!({"session": "cs_c", "print": {"terminal": "tm_1", "text": text}});
    server.fake.emit(&print("\u{1b}[6n"));
    settle(&mut server, cx);
    assert_eq!(written(&server), "\u{1b}[3;3R");

    // Another tab and back: the same shell, with what it printed.
    press("side-tab-Files", &mut server, cx);
    server.fake.emit(&print("done"));
    press("side-tab-Terminal", &mut server, cx);
    settle(&mut server, cx);
    assert_eq!(shell_text(&app, cx).0, "$ make\nready\n$ done");
    assert!(server.calls("openTerminal").is_empty() && server.calls("closeTerminal").is_empty());
}

#[gpui_kit::test]
fn a_shell_that_ended_starts_again_with_enter(cx: &mut TestAppContext) {
    let (app, mut server, cx) = with_shell(cx, "$ exit\r\n");
    server
        .fake
        .emit(&json!({"session": "cs_c", "exit": {"terminal": "tm_1", "exitCode": 0}}));
    settle(&mut server, cx);
    let (text, says) = shell_text(&app, cx);
    assert_eq!(text, "$ exit", "what it printed stays");
    assert_eq!(
        says.as_deref(),
        Some("The shell ended. Press Enter to start a new one.")
    );
    cx.simulate_keystrokes("x");
    settle(&mut server, cx);
    assert_eq!(written(&server), "", "a shell that ended takes no keys");
    cx.simulate_keystrokes("enter");
    settle(&mut server, cx);
    assert_eq!(server.calls("openTerminal").len(), 1);
    assert_eq!(shell_text(&app, cx), (String::new(), None));
}

#[gpui_kit::test]
fn a_paste_is_marked_for_a_program_that_asks_and_sent_in_parts(cx: &mut TestAppContext) {
    let mut setup = code_setup();
    setup.limits.insert("terminalWriteBytes".into(), 8.into());
    let running = json!({"id": "tm_1", "kind": "shell", "output": "\u{1b}[?2004h$ "});
    setup.sessions.last_mut().expect("cs_c").terminals = vec![serde_json::from_value(running).expect("a shell")];
    let (app, mut server, _, cx) = signed_in_with(&setup, Some("cs_c"), cx);
    draw(cx);
    press("toggle-side-pane", &mut server, cx);
    press("side-tab-Terminal", &mut server, cx);
    settle(&mut server, cx);
    // The browser's paste, as its `paste` event brings it.
    let terminal = shell(&app, cx);
    terminal.update_in(cx, |terminal, window, cx| {
        EntityInputHandler::paste(terminal, ClipboardItem::new_string("one\ntwo\n".into()), window, cx);
    });
    settle(&mut server, cx);
    cx.write_to_clipboard(ClipboardItem::new_string("three\nfour".into()));
    let at = cx.debug_bounds("terminal-grid").expect("the grid").center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    press("terminal-paste", &mut server, cx);
    settle(&mut server, cx);
    let marked = |text: &str| format!("\u{1b}[200~{text}\u{1b}[201~");
    assert_eq!(written(&server), marked("one\rtwo\r") + &marked("three\rfour"));
    assert!(
        server.calls("writeTerminal").len() > 3,
        "no write is over the server's limit"
    );
}

#[gpui_kit::test]
fn learning_the_agent_refolds_the_answered_approval(cx: &mut TestAppContext) {
    use nexus_desktop_transcript::code_blocks::Block;
    use nexus_desktop_transcript::transcript::TranscriptHost;

    let (app, mut server, cx) = open(cx);
    let input = json!({"command":"make check","cwd":"/fixtures","environmentId":"local"});
    asks(&mut server, "rq_agent", "Bash", input.clone(), cx);
    server.emit_in(
        "cs_c",
        json!({"kind":"approvalResolved","requestId":"rq_agent","decision":"allow"}),
        cx,
    );

    let approval_summary = |code: &crate::code::CodeSession| {
        code.blocks()
            .iter()
            .find_map(|block| match block.inner() {
                Block::Approval {
                    request_id,
                    summary,
                    answer: Some(_),
                    ..
                } if request_id == "rq_agent" => Some(summary.clone()),
                _ => None,
            })
            .expect("answered approval")
    };
    let code = app.read_with(cx, |app, _| app.code.clone().expect("Code session"));
    assert_eq!(code.read_with(cx, |code, _| approval_summary(code)), input.to_string());
    let mut listed = row("cs_c", "Fix the login", "code", "cloud", 6);
    listed["agent"] = json!("codex");
    let codex = serde_json::from_value(listed).expect("listed Codex session");
    code.update(cx, |code, cx| {
        code.listed_as(Some(&codex), std::iter::empty(), cx);
        assert_eq!(approval_summary(code), "make check");
    });
}
