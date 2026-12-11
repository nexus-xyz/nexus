//! The cloud start's quiet pay line: while Cloud is picked, it says who pays; on the free start it also says what the
//! free start covers for cloud. Drawn against a scripted Backend, as New session is.
#[path = "team_sessions/test_backend.rs"]
mod test_backend;

use futures::channel::mpsc;
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};
use nexus_cloud::desktop::{ClaudeAccount, CloudAvailability, GithubAccount};
use serde_json::{Value, json};
use test_backend::BackendFixture;

use crate::cloud::CloudAccount;
use crate::code::CodeProject;
use crate::gateway::Account;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::{Auth, Workspace};

fn account() -> CloudAccount {
    CloudAccount {
        availability: CloudAvailability {
            available: true,
            reason: None,
        },
        claude: ClaudeAccount {
            connected: true,
            hint: None,
            saved_at: None,
        },
        github: GithubAccount {
            connected: true,
            user: None,
            saved_at: None,
        },
    }
}

fn folder() -> CodeProject {
    CodeProject {
        id: "f-web".into(),
        name: "web".into(),
        branch: Some("main".into()),
        pinned: false,
        remotes: vec!["https://github.com/acme/web".into()],
        sessions: Vec::new(),
        machine: None,
        added_at: 1,
        empty_workspace: false,
    }
}

/// A spend read that says the free start pays the next Nexus call.
fn free_start_spend() -> Value {
    json!({
        "nexusPays": { "pays": true, "payer": "free_start", "changesAt": null },
        "subsidy": { "grantedUsdDecimal": "2.000000", "remainingUsdDecimal": "1.000000" }
    })
}

/// New session on Cloud, signed in, with `spend` as the organization's spend read.
fn new_session(spend: Value, cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let backend = BackendFixture::new();
    let (_, events) = mpsc::unbounded();
    let (_, arrivals) = mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(move |window, cx| {
        let mut workspace =
            Workspace::with_machine_source(backend, events, arrivals, false, MachineSource::isolated(), window, cx);
        workspace._code_poll = Task::ready(());
        workspace.auth = Auth::SignedIn;
        workspace.projects = vec![folder()];
        workspace
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_new_code_in("f-web".into(), window, cx)
    });
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _, cx| {
        let signed_in = Account::from_json(&json!({
            "tenant": { "id": "acme", "slug": "acme", "name": "Acme", "kind": "company" },
            "user": { "id": "person-a", "personId": "person-a", "name": "A", "email": "a@example.test" },
            "role": "member",
            "permissions": []
        }))
        .expect("account");
        workspace.org_scope.put_account(Some(signed_in), cx);
        workspace.org_scope.put_spend(Some(spend), cx);
        workspace.cloud_ui.on = true;
        workspace.cloud_ui.account = Some(Ok(account()));
        cx.notify();
    });
    (workspace, cx)
}

fn drawn(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds(selector).is_some()
}

#[gpui_kit::test]
fn the_free_start_terms_draw_on_the_cloud_start_line(cx: &mut TestAppContext) {
    let (_workspace, cx) = new_session(free_start_spend(), cx);
    assert!(drawn(cx, "cloud-pay-line"), "the line under the start area");
    assert!(
        drawn(cx, "cloud-pay-free-start"),
        "the free start's cloud terms: one machine at a time, 2 h a run, no preview links"
    );
}

#[gpui_kit::test]
fn the_budget_line_draws_without_the_free_start_terms(cx: &mut TestAppContext) {
    let (_workspace, cx) = new_session(json!({ "nexusPays": { "pays": true, "payer": "credits" } }), cx);
    assert!(drawn(cx, "cloud-pay-line"), "the line under the start area");
    assert!(
        !drawn(cx, "cloud-pay-free-start"),
        "the free start does not pay, so its terms do not show"
    );
}
