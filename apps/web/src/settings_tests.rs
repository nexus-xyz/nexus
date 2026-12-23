//! The model, the effort and the mode of a Code session, new and open, from the composer's menu to the server.

use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

use super::*;
use crate::cloud::settings::Next;
use crate::composer::Kept;
use crate::model_menu::Offer;

const OPUS: &str = "anthropic/claude-opus-5-5";
const HAIKU: &str = "anthropic/claude-haiku-5-5";
const GPT: &str = "openai/gpt-6.1";

fn models() -> Value {
    let model = |id: &str, name: &str, default: bool| json!({"id": id, "name": name, "default": default});
    json!({"agents": [
        {"agent": "claude", "name": "Claude Code",
         "models": [model(OPUS, "Opus 5.5", true), model(HAIKU, "Haiku 5.5", false)]},
        {"agent": "codex", "name": "Codex", "models": [model(GPT, "GPT-6.1", true)]},
        {"agent": "opencode", "name": "OpenCode", "models": [model("xai/grok-5", "Grok 5", true)]},
    ]})
}

/// Haiku takes no effort, and OpenCode has no Auto.
fn start(asked: &Value) -> Value {
    let agent = asked["agent"].as_str().unwrap_or("claude");
    let named = |values: &[&str]| -> Value {
        values
            .iter()
            .map(|value| json!({"value": value, "name": value}))
            .collect()
    };
    let of = |value: Value| json!({"value": value, "from": "default"});
    let efforts: &[&str] = if asked["model"] == HAIKU { &[] } else { &["low", "high"] };
    let (modes, mode): (&[&str], _) = match agent {
        "opencode" => (&["default", "plan"], "default"),
        _ => (&["default", "acceptEdits", "plan", "auto", "bypassPermissions"], "auto"),
    };
    json!({
        "start": {
            "where": of(json!({"kind": "cloud"})), "agent": of(json!(agent)), "model": of(asked["model"].clone()),
            "effort": of(Value::Null), "mode": of(json!(mode)), "provider": of(json!("nexus")),
            "worktree": of(json!(false)), "base": of(Value::Null), "branch": of(Value::Null), "review": of(Value::Null),
        },
        "choices": {"where": [], "agent": named(&["claude", "codex", "opencode"]), "model": [], "effort": named(efforts),
            "mode": named(modes), "provider": [], "worktree": [false], "base": [], "moreBases": false},
    })
}

/// The app at the Code session `cs_c`, whose row has `change`, or at a new session. The models are there.
fn open<'a>(
    change: Option<&Value>,
    cx: &'a mut TestAppContext,
) -> (Entity<NexusWeb>, Server, &'a mut VisualTestContext) {
    let mut setup = setup();
    setup.projects =
        serde_json::from_value(json!([{"id": "pr_1", "name": "website", "org": "org_1"}])).expect("projects");
    setup.start = serde_json::from_value(json!({
        "projects": {"pr_1": {}}, "person": {"agent": "claude"},
        "choices": {"where": [{"kind": "cloud"}], "agent": ["claude", "codex", "opencode"], "effort": ["low", "high"],
            "model": {"claude": [OPUS, HAIKU], "codex": [GPT], "opencode": ["xai/grok-5"]},
            "mode": ["default", "acceptEdits", "plan", "auto", "bypassPermissions"]},
    }))
    .expect("a start");
    if let Some(change) = change {
        let mut code = row("cs_c", "Fix the login", "code", "cloud", 6);
        (code["agent"], code["project"], code["mode"]) = (json!("claude"), json!("pr_1"), json!("auto"));
        for (name, value) in change.as_object().into_iter().flatten() {
            code[name] = value.clone();
        }
        let session = json!({"row": code, "events": []});
        setup.sessions.push(serde_json::from_value(session).expect("a session"));
    }
    cx.update(|cx| cx.set_reduce_motion(true));
    let (app, mut server, _, cx) = signed_in_with(&setup, change.map(|_| "cs_c"), cx);
    server.models = Some(models());
    server.starts = Some(start);
    app.update(cx, |app, cx| app.cloud.update(cx, |cloud, cx| cloud.read_models(cx)));
    settle(&mut server, cx);
    (app, server, cx)
}

fn settle(server: &mut Server, cx: &mut VisualTestContext) {
    server.settle(cx);
    draw(cx);
}

fn press(selector: &'static str, server: &mut Server, cx: &mut VisualTestContext) {
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(at.center(), Modifiers::default());
    settle(server, cx);
}

/// Picks the one model that `words` finds.
fn pick_model(words: &str, server: &mut Server, cx: &mut VisualTestContext) {
    press("model-chip", server, cx);
    cx.simulate_input(words);
    draw(cx);
    assert!(cx.debug_bounds("launch-row-1").is_none(), "{words} finds one");
    cx.simulate_keystrokes("enter");
    settle(server, cx);
}

fn offer(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Offer {
    app.read_with(cx, |app, cx| {
        app.cloud.read(cx).offer(&app.subject(cx)).expect("an offer")
    })
}

/// The model, the effort and the mode that show.
fn shown(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> [Option<String>; 3] {
    let offer = offer(app, cx);
    let run = offer.run.expect("a Code session");
    [offer.picked, run.effort, run.mode]
}

fn says(values: [&str; 3]) -> [Option<String>; 3] {
    values.map(|value| Some(value.to_owned()).filter(|value| !value.is_empty()))
}

/// The settings of a call.
fn sent(call: &Value) -> Value {
    let named = ["agent", "model", "effort", "mode"].map(|name| (name.to_owned(), call[name].clone()));
    named
        .into_iter()
        .filter(|(_, value)| !value.is_null())
        .collect::<serde_json::Map<_, _>>()
        .into()
}

#[gpui_kit::test]
fn a_new_session_starts_with_what_the_person_picked(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(None, cx);
    assert!(offer(&app, cx).run.is_none(), "a chat has a model only");
    press("launch-project", &mut server, cx);
    press("launch-opens-pr_1", &mut server, cx);
    assert_eq!(shown(&app, cx), says([OPUS, "", "auto"]), "the defaults show");
    pick_model("codex", &mut server, cx);
    press("model-chip", &mut server, cx);
    press("launch-effort-high", &mut server, cx);
    press("launch-mode-plan", &mut server, cx);
    assert!(
        cx.debug_bounds("launch-model-menu").is_some(),
        "the menu stays for the next pick"
    );
    cx.simulate_keystrokes("escape");
    settle(&mut server, cx);
    assert_eq!(shown(&app, cx), says([GPT, "high", "plan"]));
    cx.simulate_input("Fix the login");
    cx.simulate_keystrokes("enter");
    settle(&mut server, cx);
    let started = server.calls("createSession");
    assert_eq!(started.len(), 1);
    assert_eq!(
        sent(&started[0]),
        json!({"agent": "codex", "model": GPT, "effort": "high", "mode": "plan"})
    );
    assert!(server.calls("configureSession").is_empty());
}

/// A session must not start with more rights than the person picked before the page loaded again.
#[gpui_kit::test]
fn a_reload_keeps_the_picks_of_the_next_session(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(None, cx);
    press("launch-project", &mut server, cx);
    press("launch-opens-pr_1", &mut server, cx);
    pick_model("codex", &mut server, cx);
    press("model-chip", &mut server, cx);
    press("launch-mode-plan", &mut server, cx);
    let kept = app
        .read_with(cx, |app, cx| app.to_keep(cx).json())
        .expect("something to keep");
    // The page that comes next has nothing picked.
    app.update(cx, |app, cx| {
        app.cloud.update(cx, |cloud, _| cloud.pick_next(Next::default()));
        app.start_from(Kept::read(&kept), cx);
    });
    settle(&mut server, cx);
    assert_eq!(shown(&app, cx), says([GPT, "", "plan"]));
    // Its sign-in ends, and the page keeps what it has once more.
    app.update(cx, |app, cx| app.asked(Err(Failure::SignedOut), &Route::default(), cx));
    cx.run_until_parked();
    app.read_with(cx, |app, cx| {
        assert_eq!(app.to_keep(cx).next.code.mode.as_deref(), Some("plan"))
    });
}

#[gpui_kit::test]
fn a_new_session_names_nothing_that_nobody_picked(cx: &mut TestAppContext) {
    let (_, mut server, cx) = open(None, cx);
    press("launch-project", &mut server, cx);
    press("launch-opens-pr_1", &mut server, cx);
    cx.simulate_input("Fix the login");
    cx.simulate_keystrokes("enter");
    settle(&mut server, cx);
    assert_eq!(sent(&server.calls("createSession")[0]), json!({}));
}

#[gpui_kit::test]
fn a_pick_that_the_model_does_not_take_is_not_sent_and_comes_back_with_one_that_does(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(None, cx);
    press("launch-project", &mut server, cx);
    press("launch-opens-pr_1", &mut server, cx);
    press("model-chip", &mut server, cx);
    press("launch-effort-high", &mut server, cx);
    press("launch-mode-acceptEdits", &mut server, cx);
    cx.simulate_keystrokes("escape");
    settle(&mut server, cx);
    pick_model("haiku", &mut server, cx);
    assert_eq!(shown(&app, cx), says([HAIKU, "", "acceptEdits"]));
    assert!(
        cx.debug_bounds("model-chip-effort").is_none(),
        "it has no effort to name"
    );
    pick_model("grok", &mut server, cx);
    // OpenCode does not have the picked mode either.
    assert_eq!(shown(&app, cx), says(["xai/grok-5", "high", "default"]));
    cx.simulate_input("Fix the login");
    cx.simulate_keystrokes("enter");
    settle(&mut server, cx);
    assert_eq!(
        sent(&server.calls("createSession")[0]),
        json!({"agent": "opencode", "model": "xai/grok-5", "effort": "high"})
    );
}

#[gpui_kit::test]
fn a_person_changes_an_open_session(cx: &mut TestAppContext) {
    // The machine can name a model without its maker.
    let row = json!({"model": "claude-opus-5-5", "effort": "high"});
    let (app, mut server, cx) = open(Some(&row), cx);
    let asked = server.calls("resolveSessionStart");
    assert_eq!(asked.last().expect("a question")["model"], OPUS);
    assert_eq!(shown(&app, cx), says([OPUS, "high", "auto"]));
    press("model-chip", &mut server, cx);
    press("launch-mode-plan", &mut server, cx);
    press("launch-effort-default", &mut server, cx);
    let calls: Vec<Value> = server.calls("configureSession").iter().map(sent).collect();
    assert_eq!(calls, [json!({"mode": "plan"}), json!({"effort": ""})]);
    assert_eq!(shown(&app, cx), says([OPUS, "", "plan"]));
}

#[gpui_kit::test]
fn an_effort_that_the_other_model_does_not_take_goes_back_to_its_default(cx: &mut TestAppContext) {
    let row = json!({"model": OPUS, "effort": "high"});
    let (app, mut server, cx) = open(Some(&row), cx);
    pick_model("haiku", &mut server, cx);
    let calls: Vec<Value> = server.calls("configureSession").iter().map(sent).collect();
    assert_eq!(calls, [json!({"model": HAIKU, "effort": ""})]);
    assert_eq!(shown(&app, cx), says([HAIKU, "", "auto"]));
}

#[gpui_kit::test]
fn an_open_session_changes_to_the_agents_it_can(cx: &mut TestAppContext) {
    let row = json!({"model": HAIKU, "effort": "high"});
    let (app, mut server, cx) = open(Some(&row), cx);
    let names = |offer: Offer| {
        offer
            .models
            .iter()
            .map(|model| model.name.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(offer(&app, cx)),
        ["Opus 5.5", "Haiku 5.5", "GPT-6.1"],
        "Claude and Codex only"
    );
    pick_model("codex", &mut server, cx);
    let calls: Vec<Value> = server.calls("configureSession").iter().map(sent).collect();
    assert_eq!(calls, [json!({"agent": "codex", "model": GPT, "effort": ""})]);
    assert_eq!(shown(&app, cx), says([GPT, "", "auto"]));
}

#[gpui_kit::test]
fn a_refused_change_goes_back_and_says_why(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(Some(&json!({"model": OPUS})), cx);
    server.refuses = Some(("configureSession", "invalid_request"));
    press("model-chip", &mut server, cx);
    press("launch-mode-bypassPermissions", &mut server, cx);
    assert_eq!(shown(&app, cx), says([OPUS, "", "auto"]));
    assert_eq!(error(&app, cx).as_deref(), Some("Refused."));
}

#[gpui_kit::test]
fn a_session_with_no_choices_still_has_its_models(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(Some(&json!({"model": OPUS, "project": null})), cx);
    press("model-chip", &mut server, cx);
    assert!(cx.debug_bounds("launch-mode-plan").is_none() && cx.debug_bounds("launch-effort-high").is_none());
    cx.simulate_keystrokes("escape");
    settle(&mut server, cx);
    pick_model("haiku", &mut server, cx);
    assert_eq!(shown(&app, cx)[0].as_deref(), Some(HAIKU));
}

#[gpui_kit::test]
fn a_session_on_a_model_that_is_not_allowed_any_more_still_changes_its_mode(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(Some(&json!({"model": "anthropic/claude-old", "effort": "high"})), cx);
    // The fake server itself answers now: it refuses a model that is not among its choices.
    server.starts = None;
    app.update(cx, |app, cx| app.cloud.update(cx, |cloud, cx| cloud.read_models(cx)));
    settle(&mut server, cx);
    let run = offer(&app, cx).run.expect("a Code session");
    assert!(run.efforts.is_empty(), "nobody knows its efforts");
    press("model-chip", &mut server, cx);
    press("launch-mode-plan", &mut server, cx);
    assert_eq!(sent(&server.calls("configureSession")[0]), json!({"mode": "plan"}));
}

#[gpui_kit::test]
fn a_model_that_only_shows_has_no_settings_until_the_person_uses_it(cx: &mut TestAppContext) {
    let (app, mut server, cx) = open(Some(&json!({"model": OPUS})), cx);
    press("model-chip", &mut server, cx);
    press("launch-effort-high", &mut server, cx);
    // The press left the caret in the search: the arrows still move through the list.
    cx.simulate_keystrokes("down");
    settle(&mut server, cx);
    assert!(
        cx.debug_bounds("launch-mode-plan").is_none(),
        "the modes are the session's, not this model's"
    );
    press("launch-detail-use", &mut server, cx);
    assert_eq!(shown(&app, cx)[0].as_deref(), Some(HAIKU));
    assert!(cx.debug_bounds("launch-mode-plan").is_some());
}
