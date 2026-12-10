//! The New session strip at the box widths the tiers step at: the where half and the who half never overlap, and the
//! who half stays inside the strip.

use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, Entity, IntoElement, ParentElement, Pixels, Render, Styled, TestAppContext, VisualTestContext,
    Window, div, px,
};
use nexus_workbench::event::{SessionAgent, Via};
use nexus_workbench::plans::{PlanUsage, read_claude};
use serde_json::json;

use crate::code_run::AgentAccess;
use crate::workspace::{View, Workspace, machine_source::MachineSource};

/// Draws the composer alone, `width` wide, as Home does.
struct Host {
    workspace: Entity<Workspace>,
    width: Pixels,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let composer = self.workspace.read(cx).composer.element();
        div().w(self.width).child(composer)
    }
}

fn login(account: Option<&str>, email: &str, session: f64) -> PlanUsage {
    read_claude(
        account.map(String::from),
        &json!({"account": {"email": email, "subscriptionType": "Claude Max"}}),
        Some(&json!({
            "rate_limits_available": true,
            "rate_limits": {"five_hour": {"utilization": session}, "seven_day": {"utilization": 10.}},
        })),
    )
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

/// Settings › Appearance › Minimal composer off: the classic box, its toolbar under the text, and no strip under it.
#[gpui_kit::test]
fn the_classic_composer_keeps_its_toolbar(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    crate::paths::set_minimal_composer_in_memory(false);
    let (_host, cx) = home(cx);
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
    assert!(cx.debug_bounds("composer-toolbar").is_some(), "the toolbar shows");
    assert!(cx.debug_bounds("composer-input").is_some(), "the text shows");
    assert!(cx.debug_bounds("composer-line").is_none(), "no one-line box");
    assert!(cx.debug_bounds("composer-strip").is_none(), "no strip under the box");
    assert!(
        cx.debug_bounds("launch-account").is_some(),
        "the plan chip is in the toolbar"
    );
    crate::paths::set_minimal_composer_in_memory(true);
}

/// A Home composer `760px` wide, with a long project and two plan accounts.
fn home(cx: &mut TestAppContext) -> (Entity<Host>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _gateway_events) = crate::gateway::Gateway::start();
    let (_send, events) = futures::channel::mpsc::unbounded();
    let (_arrive, arrivals) = futures::channel::mpsc::unbounded();
    let (host, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
            Workspace::with_machine_source(
                Arc::new(gateway),
                events,
                arrivals,
                false,
                MachineSource::isolated(),
                window,
                cx,
            )
        });
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Host {
            workspace,
            width: px(760.),
        }
    });
    let workspace = host.read_with(cx, |host, _| host.workspace.clone());
    workspace.update_in(cx, |workspace, _, _| set_up_home(workspace));
    (host, cx)
}

fn set_up_home(workspace: &mut Workspace) {
    workspace.auth = crate::workspace::Auth::SignedIn;
    workspace.view = View::NewCode;
    workspace.cloud_ui.on = false;
    workspace.code_form.agent = SessionAgent::Claude;
    workspace.code_form.via = Some(Via::Subscription);
    workspace.code_form.access = Some(AgentAccess {
        subscriptions: true,
        answer: None,
    });
    // The worst case the report showed: a long project name, a long email, and two accounts.
    workspace.projects = vec![crate::code::CodeProject {
        id: "proj".into(),
        name: "example-integrations-app-and-friends".into(),
        branch: Some("main".into()),
        pinned: false,
        remotes: Vec::new(),
        sessions: Vec::new(),
        machine: None,
        added_at: 0,
        empty_workspace: false,
    }];
    workspace.code_form.project = Some("proj".into());
    let mut own = login(None, "someone.with.a.long.name@example.com", 36.);
    own.active = true;
    let other = login(Some("a_9"), "other@example.com", 10.);
    workspace.plan_probe.set_reading(Some(Ok(vec![own, other])));
}

#[gpui_kit::test]
fn the_halves_never_overlap(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    crate::paths::set_minimal_composer_in_memory(true);
    let (host, cx) = home(cx);
    for width in [760., 560., 480., 340.] {
        host.update(cx, |host, cx| {
            host.width = px(width);
            cx.notify();
        });
        // The first frame measures the box and sets the tier; the second draws at it.
        for _ in 0..3 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }
        let strip = bounds(cx, "composer-strip");
        let place = bounds(cx, "composer-strip-where");
        let who = bounds(cx, "composer-strip-who");
        assert!(
            place.right() <= who.left() || who.top() >= place.bottom(),
            "at {width}px the where half ({place:?}) runs under the who half ({who:?})"
        );
        assert!(
            who.right() <= strip.right() + px(0.5),
            "at {width}px the who half ({who:?}) leaves the strip ({strip:?})"
        );
        assert!(
            cx.debug_bounds("launch-account").is_some(),
            "at {width}px the plan chip shows"
        );
    }
}
