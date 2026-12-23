//! The model of a chat, from the composer's menu to the server.

use super::*;

fn models() -> Value {
    let model = |id: &str, name: &str| json!({"id": id, "name": name, "default": false});
    let opus = model("anthropic/claude-opus-5", "Claude Opus 5");
    json!({"agents": [
        {"agent": "claude", "name": "Claude Code", "models": [opus, model("anthropic/claude-haiku-5", "Claude Haiku 5")]},
        {"agent": "opencode", "name": "OpenCode", "models": [opus, model("xai/grok-5", "Grok 5")]},
    ]})
}

/// The app at `chat`, with a server that tells its models, and the menu open.
fn picking<'a>(
    chat: Option<&str>,
    cx: &'a mut TestAppContext,
) -> (Entity<NexusWeb>, Server, &'a mut VisualTestContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (app, mut server, _, cx) = signed_in(chat, cx);
    server.models = Some(models());
    app.update(cx, |app, cx| app.cloud.update(cx, |cloud, cx| cloud.read_models(cx)));
    server.settle(cx);
    draw(cx);
    press("model-chip", cx);
    server.settle(cx);
    draw(cx);
    (app, server, cx)
}

fn press(selector: &'static str, cx: &mut VisualTestContext) {
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(at.center(), gpui_kit::Modifiers::default());
    draw(cx);
}

fn model(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Option<String> {
    app.read_with(cx, |app, cx| app.cloud.read(cx).settings(&app.subject(cx)).model)
}

#[gpui_kit::test]
fn a_person_picks_a_chats_model(cx: &mut TestAppContext) {
    let (app, mut server, cx) = picking(Some("cs_1"), cx);
    assert_eq!(model(&app, cx), None);
    // One row for a model that two agents run. The search is ready to type in.
    cx.simulate_input("claude");
    draw(cx);
    assert!(cx.debug_bounds("launch-row-1").is_some() && cx.debug_bounds("launch-row-2").is_none());
    cx.simulate_keystrokes("down enter");
    // It shows before the server answers.
    assert_eq!(model(&app, cx).as_deref(), Some("anthropic/claude-haiku-5"));
    server.settle(cx);
    let configured = server.calls("configureSession");
    assert_eq!(configured.len(), 1);
    assert_eq!(
        (&configured[0]["session"], &configured[0]["model"]),
        (&json!("cs_1"), &json!("anthropic/claude-haiku-5"))
    );
    assert_eq!(model(&app, cx).as_deref(), Some("anthropic/claude-haiku-5"));
    // The caret is back in the message.
    cx.simulate_input("Hi");
    assert_eq!(draft(&app, cx), "Hi");
    // Back to Auto, with the pointer.
    press("model-chip", cx);
    press("launch-row-0", cx);
    server.settle(cx);
    assert_eq!(server.calls("configureSession")[1]["model"], "");
    assert_eq!(model(&app, cx), None);
}

#[gpui_kit::test]
fn a_refused_model_goes_back_and_says_why(cx: &mut TestAppContext) {
    let (app, mut server, cx) = picking(Some("cs_1"), cx);
    server.refuses = Some(("configureSession", "invalid_request"));
    cx.simulate_input("grok");
    cx.simulate_keystrokes("enter");
    assert_eq!(model(&app, cx).as_deref(), Some("xai/grok-5"));
    server.settle(cx);
    assert_eq!(model(&app, cx), None);
    assert_eq!(error(&app, cx).as_deref(), Some("Refused."));
}

#[gpui_kit::test]
fn a_new_chat_starts_with_the_picked_model(cx: &mut TestAppContext) {
    let (app, mut server, cx) = picking(None, cx);
    let asked = Rc::new(std::cell::RefCell::new(Vec::new()));
    let made = Rc::clone(&asked);
    app.update(cx, |app, cx| {
        app.cloud.update(cx, |cloud, _| {
            cloud.make_chats(Rc::new(move |model| {
                made.borrow_mut().push(model);
                futures::future::ready(Ok("cs_2".to_owned())).boxed_local()
            }));
        });
    });
    cx.simulate_input("grok");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Hello");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(*asked.borrow(), [Some("xai/grok-5".to_owned())]);
    assert!(server.calls("configureSession").is_empty());
    assert_eq!(server.calls("sendSessionMessage").len(), 1);
}

#[gpui_kit::test]
fn escape_closes_the_menu_and_a_server_with_no_list_has_none(cx: &mut TestAppContext) {
    let (app, server, cx) = picking(Some("cs_1"), cx);
    assert!(cx.debug_bounds("launch-model-menu").is_some());
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(cx.debug_bounds("launch-model-menu").is_none());
    assert!(server.calls("configureSession").is_empty());
    app.update(cx, |app, cx| app.start_preview(cx));
    draw(cx);
    assert!(cx.debug_bounds("model-chip").is_none());
}

#[gpui_kit::test]
fn the_arrows_only_show_a_model_until_the_person_uses_it(cx: &mut TestAppContext) {
    let (app, mut server, cx) = picking(Some("cs_1"), cx);
    press("launch-row-1", cx);
    server.settle(cx);
    assert_eq!(model(&app, cx).as_deref(), Some("anthropic/claude-opus-5"));
    assert!(
        cx.debug_bounds("launch-model-menu").is_some(),
        "a press keeps the panel open"
    );
    cx.simulate_keystrokes("down");
    server.settle(cx);
    assert_eq!(server.calls("configureSession").len(), 1, "an arrow uses nothing");
    // The first Escape goes back to the model in use, and the next one closes.
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(cx.debug_bounds("launch-model-menu").is_some());
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(cx.debug_bounds("launch-model-menu").is_none());
    assert_eq!(server.calls("configureSession").len(), 1);
}
