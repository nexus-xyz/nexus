use super::{ID, ORG, Updates, fixture, open, row};
use crate::workspace::{View, Workspace};
use gpui_kit::TestAppContext;
use nexus_workbench::event::{Effort, PermissionMode};
use serde_json::{Value, json};

fn set_org(workspace: &mut Workspace) {
    workspace.org_scope.account = crate::gateway::Account::from_json(&json!({"tenant":{"id":ORG},"role":"admin"}));
}

fn new_form(workspace: &mut Workspace) {
    workspace.view = View::NewCode;
    workspace.code_form.restore(ORG);
}

fn defaults() -> Value {
    crate::paths::new_session_defaults(ORG)
}

#[gpui_kit::test]
fn an_older_reply_cannot_replace_a_newer_accepted_pick(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(cx);
    let updates = Updates::default();
    workspace.update_in(cx, |workspace, window, cx| {
        open(workspace, window, cx, &updates, Some("high"), None);
        set_org(workspace);
        workspace.update_session(Some(Some("plain".into())), None, None, cx);
        workspace.update_session(Some(Some("narrow".into())), None, None, cx);
    });
    let (older, old_answer) = updates.take();
    let (newer, new_answer) = updates.take();
    assert_eq!(older.model.as_deref(), Some("plain"));
    assert_eq!(newer.model.as_deref(), Some("narrow"));
    new_answer.send(Ok(Value::Null)).unwrap();
    cx.run_until_parked();
    assert_eq!(defaults()["models"]["codex"], json!({"model":"narrow","effort":"high"}));
    old_answer.send(Ok(Value::Null)).unwrap();
    cx.run_until_parked();
    assert_eq!(defaults()["models"]["codex"], json!({"model":"narrow","effort":"high"}));
}

#[gpui_kit::test]
fn a_new_session_pick_supersedes_an_open_sessions_waiting_reply(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(cx);
    let updates = Updates::default();
    workspace.update_in(cx, |workspace, window, cx| {
        open(workspace, window, cx, &updates, Some("high"), None);
        set_org(workspace);
        workspace.update_session(Some(Some("plain".into())), None, None, cx);
        new_form(workspace);
        assert!(workspace.select_launch_row(row("narrow")));
    });
    let saved = defaults();
    assert_eq!(saved["models"]["codex"]["model"], "narrow");
    updates.take().1.send(Ok(Value::Null)).unwrap();
    cx.run_until_parked();
    assert_eq!(defaults(), saved);
}

#[gpui_kit::test]
fn an_accepted_pick_merges_into_live_defaults_without_rewriting_the_draft(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(cx);
    let updates = Updates::default();
    crate::paths::save_new_session_defaults(
        ORG,
        json!({
            "agent":"codex","models":{"codex":{"model":"wide","effort":"xhigh"}},
            "mode":PermissionMode::Default.as_str()
        }),
    );
    workspace.update_in(cx, |workspace, window, cx| {
        open(workspace, window, cx, &updates, Some("xhigh"), None);
        set_org(workspace);
        workspace.update_session(Some(Some("narrow".into())), None, Some(PermissionMode::Plan), cx);
        new_form(workspace);
    });
    updates.take().1.send(Ok(Value::Null)).unwrap();
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _, _| {
        let form = &mut workspace.code_form;
        assert_eq!(form.model.as_deref(), Some("wide"));
        assert_eq!(form.effort, Some(Effort::Xhigh));
        assert_eq!(form.mode, PermissionMode::Default);
        form.toggle_favorite(&row("plain"));
        assert_eq!(form.model.as_deref(), Some("wide"));
    });
    let saved = defaults();
    assert_eq!(saved["models"]["codex"], json!({"model":"narrow","effort":null}));
    assert_eq!(saved["mode"], "plan");
    assert_eq!(saved["favorites"], json!(["codex/plain"]));
}

#[gpui_kit::test]
fn a_refusal_is_shown_only_on_its_session_and_clears_on_success(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(cx);
    let updates = Updates::default();
    let session = workspace.update_in(cx, |workspace, window, cx| {
        open(workspace, window, cx, &updates, Some("high"), None);
        set_org(workspace);
        workspace.update_session(Some(Some("plain".into())), None, None, cx);
        workspace.archived_code[0].clone()
    });
    updates.take().1.send(Err("Model refused.".into())).unwrap();
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _, cx| {
        assert_eq!(workspace.composer_note.as_deref(), Some("Model refused."));
        workspace.archived_code = vec![session.clone()];
        assert!(matches!(&workspace.view, View::Code(view) if view.id == ID));
        workspace.update_session(Some(Some("narrow".into())), None, None, cx);
    });
    updates.take().1.send(Ok(Value::Null)).unwrap();
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _, cx| {
        assert!(workspace.composer_note.is_none());
        workspace.archived_code = vec![session];
        workspace.update_session(Some(Some("plain".into())), None, None, cx);
        workspace.view = View::NewCode;
    });
    updates
        .take()
        .1
        .send(Err("Model refused after navigation.".into()))
        .unwrap();
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| assert!(workspace.composer_note.is_none()));
}
