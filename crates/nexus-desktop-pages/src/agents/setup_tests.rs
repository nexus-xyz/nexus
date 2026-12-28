//! OpenCode setup with an inert fixer. Click only the disclosure and copy controls.

use gpui_kit::{
    AppContext as _, Bounds, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, Pixels, PlatformInput,
    TestAppContext, VisualTestContext, px, size,
};
use nexus_client::local_agents::{LocalAgent, Login};
use serde_json::{Value, json};

#[path = "../budgets_test_support.rs"]
mod support;

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn toggle(cx: &mut VisualTestContext) {
    let bounds = cx
        .debug_bounds("agents-opencode-manual-toggle")
        .expect("manual command disclosure");
    let viewport = cx.update(|window, _| window.viewport_size());
    assert!(
        bounds.right() <= viewport.width && bounds.bottom() <= viewport.height,
        "toggle {bounds:?} outside {viewport:?}"
    );
    cx.simulate_click(bounds.center(), Modifiers::none());
    draw(cx);
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector}"))
}

fn press(cx: &mut VisualTestContext, key: &str) {
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).expect("keystroke");
    cx.update(|window, cx| {
        window.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        );
        window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
    });
}

fn a11y_nodes(cx: &mut VisualTestContext) -> Vec<Value> {
    cx.update(|window, cx| {
        window.force_a11y_active();
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
    let text = cx
        .update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        })
        .expect("an accessibility tree");
    let tree: Value = serde_json::from_str(&text).expect("tree JSON");
    tree["nodes"]
        .as_object()
        .map(|nodes| nodes.values().cloned().collect())
        .unwrap_or_default()
}

fn button_node<'a>(nodes: &'a [Value], label: &str) -> Option<&'a Value> {
    nodes.iter().find(|node| {
        let Some(aria) = node.get("aria") else {
            return false;
        };
        aria.get("role").and_then(Value::as_str) == Some("Button")
            && aria.get("label").and_then(Value::as_str) == Some(label)
    })
}

fn local(installed: bool, login: Option<Login>) -> LocalAgent {
    LocalAgent {
        agent: "opencode".into(),
        installed,
        path: installed.then(|| "/bin/opencode".into()),
        version: None,
        installation: None,
        login,
        plan: None,
        problem: None,
    }
}

fn access(plans: bool) -> Value {
    json!({"agentSubscriptions": plans, "agents": [{
        "agent": "opencode", "name": "OpenCode", "install": "remote install",
        "route": "subscription", "from": "default", "routes": [
            {"route": "gateway", "access": "byok", "available": true},
            {"route": "subscription", "access": "subscription", "available": true,
             "plan": "configured provider", "vendor": "OpenCode", "login": "remote login"}]}]})
}

fn show(page: &Entity<super::AgentsPage>, access: &Value, cx: &mut VisualTestContext) {
    page.update(cx, |page, cx| {
        page.access = crate::Load::Ready(super::read_access(access));
        cx.notify();
    });
    draw(cx);
}

type Fixture = (VisualTestContext, Entity<super::AgentsPage>);

fn fixture(cx: &mut TestAppContext, access: Value, installed: bool, login: Option<Login>) -> Fixture {
    support::init(cx);
    cx.update(crate::subscriptions::fixture_backend);
    let gateway = support::backend::BackendFixture::new();
    let mut page = None;
    let window = cx.add_window(|window, cx| {
        let ctx = support::ctx(window, gateway.clone());
        let view = super::build(ctx.device.clone(), Some(ctx), window, cx).expect("native Agents page");
        let page_view = view.clone().downcast::<super::AgentsPage>();
        page = Some(page_view.expect("AgentsPage view"));
        support::Host(view)
    });
    cx.run_until_parked();
    let pending = gateway.take(nexus_client::agent_routes::ACCESS);
    assert!(matches!(pending.verb, crate::gateway::Verb::Get) && pending.body.is_none());
    support::answer(pending, access, cx);
    let page = page.expect("AgentsPage");
    page.update(cx, |page, cx| {
        page.local = crate::Load::Ready(vec![super::ComputerAgent::read(local(installed, login))]);
        cx.notify();
    });
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.simulate_resize(size(px(540.), px(1800.)));
    draw(&mut visual);
    assert!(visual.debug_bounds("agents-payment-opencode").is_some());
    assert!(visual.debug_bounds("agents-opencode-permission").is_some());
    assert!(visual.debug_bounds("agents-step-command").is_none());
    assert!(visual.debug_bounds("agents-opencode-manual").is_none());
    (visual, page)
}

fn check_step(cx: &mut VisualTestContext, step: &'static str) {
    assert!(cx.debug_bounds(step).is_some());
    assert!(cx.debug_bounds("agents-opencode-title").is_some());
    assert!(bounds(cx, "setup-line-actions").size.width > px(0.));
    toggle(cx);
    assert!(cx.debug_bounds("agents-opencode-manual").is_some());
    toggle(cx);
    assert!(cx.debug_bounds("agents-opencode-manual").is_none());
}

#[gpui_kit::test]
fn opencode_missing_offers_install_before_sign_in(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, _) = fixture(cx, access(true), false, None);
    assert!(cx.debug_bounds("agents-step-opencode-plan_login").is_none());
    check_step(&mut cx, "agents-step-opencode-install");
}

#[gpui_kit::test]
fn opencode_installed_keeps_one_sign_in_action(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, _) = fixture(cx, access(true), true, Some(Login::SignedOut));
    assert!(cx.debug_bounds("agents-step-opencode-install").is_none());
    check_step(&mut cx, "agents-step-opencode-plan_login");
}

#[gpui_kit::test]
fn opencode_api_key_offers_the_plan_sign_in(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, _) = fixture(cx, access(true), true, Some(Login::ApiKey));
    check_step(&mut cx, "agents-step-opencode-plan_relogin");
}

#[gpui_kit::test]
fn opencode_unknown_login_offers_a_check_instead_of_claiming_signed_out(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, _) = fixture(cx, access(true), true, None);
    assert!(cx.debug_bounds("setup-line-actions").is_none());
    toggle(&mut cx);
    assert!(cx.debug_bounds("agents-opencode-manual").is_some());
    let check = bounds(&mut cx, "agents-manual-command-opencode auth list");
    let login = bounds(&mut cx, "agents-manual-command-opencode auth login");
    assert!(check.top() < login.top(), "check first when the login is unknown");
}

#[gpui_kit::test]
fn opencode_policy_block_explains_why_sign_in_is_unavailable(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, page) = fixture(cx, access(false), true, None);
    assert!(cx.debug_bounds("agents-opencode-blocked").is_some());
    assert!(cx.debug_bounds("agents-opencode-manual-toggle").is_none());
    show(&page, &access(true), &mut cx);
    page.update(&mut cx, |p, cx| {
        p.plans.update(cx, |p, _| p.busy = true);
        cx.notify();
    });
    draw(&mut cx);
    assert!(cx.debug_bounds("agents-opencode-blocked").is_some());
    assert!(cx.debug_bounds("agents-opencode-title").is_some());
    assert!(cx.debug_bounds("agents-opencode-manual-toggle").is_none());
}

#[gpui_kit::test]
fn changing_another_agent_keeps_the_open_instructions(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, page) = fixture(cx, access(true), true, Some(Login::Unknown));
    toggle(&mut cx);
    let mut mixed = access(true);
    let mut second = mixed["agents"][0].clone();
    second["agent"] = json!("codex");
    second["name"] = json!("Codex");
    mixed["agents"].as_array_mut().unwrap().push(second);
    show(&page, &mixed, &mut cx);
    page.update(&mut cx, |page, cx| {
        page.choose("codex".into(), super::Route::Gateway, cx);
        assert_eq!(page.saving.as_deref(), Some("codex"));
    });
    draw(&mut cx);
    assert!(
        cx.debug_bounds("agents-opencode-manual").is_some(),
        "keep OpenCode instructions"
    );
}

#[gpui_kit::test]
fn missing_opencode_keeps_the_gateway_route_reason(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let mut unavailable = access(true);
    unavailable["agents"][0]["route"] = json!("gateway");
    unavailable["agents"][0]["routes"][0]["available"] = json!(false);
    unavailable["agents"][0]["routes"][0]["reason"] = json!("This route is not supported.");
    let (mut cx, _) = fixture(cx, unavailable, false, None);
    assert!(cx.debug_bounds("agents-step-opencode-install").is_some());
    assert!(
        cx.debug_bounds("agents-opencode-route-reason").is_some(),
        "keep the unavailable route reason"
    );
}

#[gpui_kit::test]
fn ready_opencode_has_no_manual_step(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, _) = fixture(cx, access(true), true, Some(Login::Plan));
    assert!(cx.debug_bounds("agents-opencode-manual-toggle").is_none());
}

#[gpui_kit::test]
fn opencode_route_change_clears_the_manual_disclosure(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, page) = fixture(cx, access(true), true, Some(Login::SignedOut));
    toggle(&mut cx);
    assert!(cx.debug_bounds("agents-opencode-manual").is_some());
    let mut gateway = access(true);
    gateway["agents"][0]["route"] = json!("gateway");
    gateway["agents"][0]["routes"][0]["available"] = json!(false);
    show(&page, &gateway, &mut cx);
    assert!(cx.debug_bounds("agents-opencode-manual").is_none());
    show(&page, &access(true), &mut cx);
    assert!(cx.debug_bounds("agents-step-opencode-plan_login").is_some());
    assert!(cx.debug_bounds("agents-opencode-manual").is_none());
}

#[gpui_kit::test]
fn opencode_narrow_disclosure_fits_and_copies_the_install_command(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, _) = fixture(cx, access(true), false, None);
    // This host draws the whole Settings column without its outer scroll view.
    cx.simulate_resize(size(px(320.), px(3200.)));
    draw(&mut cx);
    toggle(&mut cx);
    let disclosure = bounds(&mut cx, "agents-opencode-manual");
    let text_sel = "agents-manual-command-curl -fsSL https://opencode.ai/install | bash";
    let copy_sel = "agents-manual-copy-curl -fsSL https://opencode.ai/install | bash";
    let text = bounds(&mut cx, text_sel);
    let copy = bounds(&mut cx, copy_sel);
    assert!(disclosure.right() <= px(320.) && copy.bottom() <= px(3200.));
    assert!(text.right() <= disclosure.right() + px(1.) && copy.right() <= disclosure.right() + px(1.));
    cx.simulate_click(copy.center(), Modifiers::none());
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("curl -fsSL https://opencode.ai/install | bash"));
}

#[gpui_kit::test]
fn opencode_admin_and_unavailable_steps_have_no_commands(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let mut admin = access(true);
    admin["agents"][0]["routes"][1]["available"] = json!(false);
    let (mut visual, _) = fixture(cx, admin, true, Some(Login::SignedOut));
    assert!(
        visual
            .debug_bounds("agents-step-opencode-allow_subscriptions")
            .is_some()
    );
    assert!(visual.debug_bounds("agents-opencode-title").is_some());
    assert!(visual.debug_bounds("agents-opencode-manual-toggle").is_none());
    let mut unavailable = access(true);
    unavailable["agents"][0]["route"] = json!("gateway");
    unavailable["agents"][0]["routes"][0]["available"] = json!(false);
    let (mut visual, _) = fixture(cx, unavailable, true, None);
    assert!(visual.debug_bounds("agents-step-opencode-route_unsupported").is_some());
    assert!(visual.debug_bounds("agents-opencode-title").is_some());
    assert!(visual.debug_bounds("agents-opencode-manual-toggle").is_none());
}

#[gpui_kit::test]
fn opencode_manual_controls_expose_accessible_names_and_keyboard_actions(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, _) = fixture(cx, access(true), true, Some(Login::SignedOut));
    toggle(&mut cx);
    assert!(cx.debug_bounds("agents-opencode-manual").is_some());
    let nodes = a11y_nodes(&mut cx);
    let open = button_node(&nodes, "Hide manual setup").expect("named disclosure");
    assert_eq!(open["aria"]["expanded"].as_bool(), Some(true));
    assert!(button_node(&nodes, "Copy opencode auth list").is_some());
    assert!(button_node(&nodes, "Copy opencode auth login").is_some());
    press(&mut cx, "space");
    draw(&mut cx);
    assert!(cx.debug_bounds("agents-opencode-manual").is_none());
    let nodes = a11y_nodes(&mut cx);
    let closed = button_node(&nodes, "Show manual setup").expect("closed disclosure");
    assert_eq!(closed["aria"]["expanded"].as_bool(), Some(false));
    press(&mut cx, "enter");
    draw(&mut cx);
    assert!(
        cx.debug_bounds("agents-opencode-manual").is_some(),
        "focus stays on the disclosure"
    );
    let copy = bounds(&mut cx, "agents-manual-copy-opencode auth login");
    cx.simulate_click(copy.center(), Modifiers::none());
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()).as_deref(),
        Some("opencode auth login")
    );
}

#[gpui_kit::test]
fn an_unchanged_refresh_keeps_the_open_manual_disclosure(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, page) = fixture(cx, access(true), true, Some(Login::SignedOut));
    toggle(&mut cx);
    page.update(&mut cx, |page, cx| {
        page.local = crate::Load::Loading;
        cx.notify();
    });
    draw(&mut cx);
    assert!(
        cx.debug_bounds("agents-opencode-manual").is_none(),
        "a check hides the steps"
    );
    page.update(&mut cx, |page, cx| {
        page.local = crate::Load::Ready(vec![super::ComputerAgent::read(local(true, Some(Login::SignedOut)))]);
        cx.notify();
    });
    draw(&mut cx);
    assert!(
        cx.debug_bounds("agents-opencode-manual").is_some(),
        "the open disclosure survives"
    );
}

#[gpui_kit::test]
fn a_blocked_step_clears_the_open_manual_disclosure(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, page) = fixture(cx, access(true), true, Some(Login::SignedOut));
    toggle(&mut cx);
    assert!(cx.debug_bounds("agents-opencode-manual").is_some());
    show(&page, &access(false), &mut cx);
    assert!(cx.debug_bounds("agents-opencode-manual-toggle").is_none());
    show(&page, &access(true), &mut cx);
    assert!(
        cx.debug_bounds("agents-opencode-manual").is_none(),
        "unblocking does not reopen the disclosure"
    );
}

#[gpui_kit::test]
fn an_isolated_antigravity_fixture_loads_without_a_retry(cx: &mut TestAppContext) {
    support::init(cx);
    let path = crate::paths::test_root().join("home/.gemini/config/config.json");
    std::fs::create_dir_all(path.parent().expect("config folder")).expect("fixture folder");
    let allow = nexus_workbench::mcp_servers::antigravity_allow_rules();
    std::fs::write(
        &path,
        json!({"userSettings": {"globalPermissionGrants": {"allow": allow}}}).to_string(),
    )
    .expect("fixture config");
    let window = cx.add_window(|_, cx| {
        let perms = cx.new(super::read_permissions::ReadPermissions::new);
        support::Host(perms.into())
    });
    cx.run_until_parked();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    draw(&mut cx);
    assert!(cx.debug_bounds("agents-antigravity-reads-retry").is_none());
    assert!(cx.debug_bounds("agents-antigravity-reads-toggle").is_some());
}

/// Check again is one of the first agent's controls, not a row of its own above it.
#[gpui_kit::test]
fn check_again_sits_on_the_first_agents_heading(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (mut cx, _) = fixture(cx, access(true), true, Some(Login::SignedOut));
    let heading = bounds(&mut cx, "agents-first-heading");
    let check = bounds(&mut cx, "agents-check-page");
    assert!(
        (heading.center().y - check.center().y).abs() <= px(1.),
        "{heading:?} {check:?}"
    );
    assert!(check.right() <= heading.right() + px(0.5), "{heading:?} {check:?}");
}
