//! The Assistant's routines, on the production Workspace with a fixture backend that answers the agent API from the
//! test: one row state per routine, a failed mark on a routine whose last run failed, a row that opens its runs, and
//! no rows with routines off. The sidebar draws no routine rows. The window draws after each answer, so a panic in a
//! render fails the test. The rows' place in the conversation list is tested in `assistant_conversations_tests.rs`.
use super::super::navigation::test_backend::BackendProbe;
use super::super::{Auth, View, Workspace, machine_source::MachineSource};
use crate::agent::{Call, Chunk};
use crate::gateway::Account;
use crate::pages::PageId;
use crate::pages::assistant_views::RoutinesPage;
use gpui_kit::{Context, Entity, Task, TestAppContext, VisualTestContext, Window};
use nexus_desktop_core::agent_routines as words;
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc, sync::Arc};

fn make(window: &mut Window, cx: &mut Context<Workspace>, backend: &BackendProbe) -> Workspace {
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let mut workspace = Workspace::with_machine_source(
        Arc::new(backend.clone()),
        events,
        arrivals,
        false,
        MachineSource::isolated(),
        window,
        cx,
    );
    workspace._code_poll = Task::ready(());
    workspace.auth = Auth::SignedIn;
    workspace.code_scope = Some(format!("{}|org-a", backend.url));
    workspace.side.open = false;
    workspace.navigation_place_sink = Some(Rc::new(RefCell::new(vec![])));
    let account = Account::from_json(&json!({"tenant":{"id":"org-a","slug":"org-a","name":"Acme","kind":"company"},"user":{"id":"person-a","personId":"person-a","name":"A","email":"a@example.test"},"role":"member","permissions":[]})).expect("account wire fixture");
    workspace.accept_navigation_identity(&account, cx);
    workspace.org_scope.account = Some(account);
    workspace.agent = true;
    workspace
}

fn fixture<'a>(cx: &'a mut TestAppContext, backend: &BackendProbe) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.add_window_view(|window, cx| make(window, cx, backend))
}

/// Answer the last call that `matches` with `status` and `body`, then let the window draw it.
fn answer(
    backend: &BackendProbe,
    matches: impl Fn(&Call) -> bool,
    status: u16,
    body: Value,
    cx: &mut VisualTestContext,
) {
    let sender = {
        let calls = backend.agent_calls.lock().expect("agent calls");
        let (_, sender) = calls
            .iter()
            .rev()
            .find(|(call, _)| matches(call))
            .expect("the call was made");
        sender.clone()
    };
    for chunk in [
        Chunk::Head {
            status,
            content_type: "application/json".into(),
        },
        Chunk::Data(body.to_string().into_bytes()),
        Chunk::End,
    ] {
        sender.unbounded_send(chunk).expect("the view reads its answer");
    }
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn routine(id: &str, title: &str, paused: bool, last: Value) -> Value {
    json!({
        "id": id, "title": title, "prompt": "Summarize what my PRs need",
        "schedule": { "at": "09:00", "timezone": "UTC" },
        "nextRunAt": if paused { Value::Null } else { json!("2099-01-01T09:00:00Z") },
        "paused": paused, "since": "2026-11-29T18:00:00Z", "said": "every morning, summarize what my PRs need",
        "lastRun": last,
    })
}

fn list() -> Value {
    json!({
        "routines": [
            routine("r1", "My PRs", false, json!({ "at": "2026-11-30T09:00:00Z", "outcome": "failed", "error": "GitHub did not answer" })),
            routine("r2", "Inbox digest", true, Value::Null),
        ],
        "max": 10
    })
}

fn is_list(call: &Call) -> bool {
    *call == Call::routines()
}

/// Each routine has a row state, the one whose last run failed is marked, and its row opens the Routines view on
/// that routine with its runs, newest first. The sidebar draws none of them. With routines off, the rows go.
#[gpui_kit::test]
fn the_routines_are_read_and_a_row_opens_its_runs(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let backend = BackendProbe::new();
    let (workspace, cx) = fixture(cx, &backend);
    // The account is known: its routines are read once.
    workspace.update(cx, |workspace, cx| workspace.assistant_account(cx));
    answer(&backend, is_list, 200, list(), cx);
    workspace.read_with(cx, |workspace, _| {
        let rows = words::rows(&workspace.assistant.routines);
        let shown: Vec<(&str, Option<&str>, bool)> = rows
            .iter()
            .map(|row| (row.title.as_str(), row.trail.as_deref(), row.failed))
            .collect();
        assert_eq!(
            shown,
            [
                ("My PRs", Some(words::LAST_RUN_FAILED), true),
                ("Inbox digest", Some("Paused"), false)
            ]
        );
    });
    // The sidebar has no routine rows: they sit in the conversation list, which is closed.
    assert!(cx.debug_bounds("assistant-routine-0").is_none(), "not in the sidebar");

    // The row opens Routines on that routine: its runs, newest first, and its row is the current one.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_listed_routine("r1".into(), window, cx)
    });
    cx.run_until_parked();
    let page = workspace.update(cx, |workspace, _| {
        assert!(matches!(workspace.view, View::Page(PageId::AgentRoutines)));
        assert_eq!(workspace.assistant.open_routine.as_deref(), Some("r1"));
        workspace
            .native_page
            .as_ref()
            .expect("a page")
            .1
            .clone()
            .downcast::<RoutinesPage>()
            .expect("Routines")
    });
    answer(&backend, is_list, 200, list(), cx);
    let read = Call::routine("r1").expect("its read");
    answer(
        &backend,
        |call| *call == read,
        200,
        json!({
            "routine": list()["routines"][0],
            "runs": [
                { "at": "2026-11-28T09:00:00Z", "outcome": "nothing" },
                { "at": "2026-11-30T09:00:00Z", "outcome": "failed", "error": "GitHub did not answer" },
                { "at": "2026-11-29T09:00:00Z", "outcome": "done", "text": "Two PRs need you: **#12** and #14." },
            ]
        }),
        cx,
    );
    page.read_with(cx, |page, _| {
        assert_eq!(page.ids(), ["r1", "r2"]);
        assert_eq!(
            page.runs().expect("its runs"),
            [
                "GitHub did not answer",
                "Two PRs need you: **#12** and #14.",
                "Nothing new"
            ]
        );
    });

    // Routines off at the agent API: no rows.
    workspace.update(cx, |workspace, cx| workspace.refresh_routines(cx));
    answer(&backend, is_list, 503, json!({ "error": "routines_off" }), cx);
    workspace.read_with(cx, |workspace, _| assert!(workspace.assistant.routines.is_empty()));
}

/// An empty list draws no rows, and the view says how a routine starts.
#[gpui_kit::test]
fn no_routines_no_rows(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let backend = BackendProbe::new();
    let (workspace, cx) = fixture(cx, &backend);
    workspace.update(cx, |workspace, cx| workspace.assistant_account(cx));
    answer(&backend, is_list, 200, json!({ "routines": [], "max": 10 }), cx);
    workspace.read_with(cx, |workspace, _| assert!(workspace.assistant.routines.is_empty()));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_assistant(PageId::AgentRoutines, None, window, cx)
    });
    cx.run_until_parked();
    answer(&backend, is_list, 404, json!({}), cx);
    let off = workspace.update(cx, |workspace, _| {
        workspace
            .native_page
            .as_ref()
            .expect("a page")
            .1
            .clone()
            .downcast::<RoutinesPage>()
            .expect("Routines")
    });
    off.read_with(cx, |page, _| assert!(page.is_off()));
}
