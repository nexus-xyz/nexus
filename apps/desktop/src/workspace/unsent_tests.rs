//! A message the core did not take while another session is open goes back to its own session's draft. The
//! clipboard keeps what the person copied, and the open composer shows no note about another session.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{ClipboardItem, TestAppContext};
use serde_json::json;

use crate::attachments::{Attachment, Draft};
use crate::code_run::CodeEvent;
use crate::workspace::Auth;
use crate::workspace::first_connection_tests::{LOCAL_SCOPE, fixture, fixture_on};

#[gpui_kit::test]
fn an_unsent_message_goes_back_to_its_own_session_and_leaves_the_clipboard(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let data = tempfile::tempdir().unwrap();
    let (runner, _events) = crate::code_run::test_runner(data.path().to_path_buf(), LOCAL_SCOPE);
    let (workspace, cx) = fixture(cx, "http://127.0.0.1:9", Rc::new(runner));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.local_mode.opt_in = crate::local_providers_opt_in::enabled_for_test();
        workspace.local_mode.isolated = true;
        workspace.continue_without_account(window, cx);
        workspace.runner = None;
        workspace.open_code("session-a", window, cx);
        workspace.open_code("session-b", window, cx);
        workspace
            .composer
            .text
            .update(cx, |input, cx| input.set_value("For session B.", window, cx));
        cx.write_to_clipboard(ClipboardItem::new_string("copied by the person".into()));
    });
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| {
        let unsent = CodeEvent::Unsent {
            thread_id: "session-a".into(),
            message_id: None,
            text: "Hello A".into(),
            attachments: Default::default(),
            error: "Nexus is restarting for an update.".into(),
        };
        workspace.on_code_events(vec![unsent], window, cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()).as_deref(),
            Some("copied by the person"),
            "the clipboard keeps what the person copied"
        );
        assert_eq!(workspace.composer.text.read(cx).value().as_str(), "For session B.");
        assert!(
            workspace.composer.state(cx).note.is_none(),
            "no note about another session"
        );
    });
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| workspace.open_code("session-a", window, cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(workspace.composer.text.read(cx).value().as_str(), "Hello A");
        let problem = workspace.draft_problem(cx).map(|p| p.to_string());
        assert!(
            problem
                .as_deref()
                .is_some_and(|p| p.contains("restarting for an update")),
            "{problem:?}"
        );
    });
}

/// A message with its file that comes back after a change of account waits for the person and organization it was sent
/// from. Nobody else sees it, and it goes after the words that its session's draft already has.
#[gpui_kit::test]
fn an_unsent_message_waits_for_the_account_it_was_sent_from(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let data = tempfile::tempdir().unwrap();
    let (runner, _events) =
        crate::code_run::test_runner(data.path().to_path_buf(), "https://gateway.example.test|org-a");
    // A signed-in page asks Gateway. An answer would come from outside the test's own scheduler.
    let gateway = crate::gateway::Gateway::for_view_test(crate::code_run::runtime());
    let (workspace, cx) = fixture_on(cx, gateway, Rc::new(runner));
    let account = |org: &str, person: &str| {
        crate::gateway::Account::from_json(&json!({
            "tenant": {"id": org, "slug": org, "kind": "organization"},
            "user": {"id": person, "email": "reader@example.test"},
        }))
    };
    let shown = |cx: &mut gpui_kit::VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            let files: Vec<_> = workspace.draft.files.iter().map(|file| file.name.to_string()).collect();
            let problem = workspace.draft_problem(cx).map(|problem| problem.to_string());
            (workspace.composer.text.read(cx).value().to_string(), files, problem)
        })
    };
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.auth = Auth::SignedIn;
        workspace.runner = None;
        workspace.org_scope.put_account(account("org-a", "ada"), cx);
        workspace.open_code("session-a", window, cx);
        workspace
            .composer
            .text
            .update(cx, |input, cx| input.set_value("Words of before.", window, cx));
    });
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.message_leaves("m_a", "session-a", cx);
        workspace.message_leaves("m_b", "session-b", cx);
        workspace.org_scope.put_account(account("org-b", "ada"), cx);
        workspace.open_code("session-c", window, cx);
    });
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| {
        let unsent = |session: &str, message: &str, text: &str| CodeEvent::Unsent {
            thread_id: session.into(),
            message_id: Some(message.into()),
            text: text.into(),
            attachments: Draft {
                files: vec![Attachment {
                    artifact: None,
                    id: 1,
                    name: "big.log".into(),
                    bytes: Arc::new(vec![0; 4]),
                    media_type: None,
                    thumbnail: None,
                }],
                ..Default::default()
            },
            error: format!("No session {session}."),
        };
        let events = vec![
            unsent("session-a", "m_a", "Hello A"),
            unsent("session-b", "m_b", "Hello B"),
        ];
        workspace.on_code_events(events, window, cx);
    });
    let nothing = (String::new(), Vec::<String>::new(), None);
    assert_eq!(shown(cx), nothing, "the organization that is open now");
    workspace.update_in(cx, |workspace, window, cx| workspace.open_code("session-b", window, cx));
    assert_eq!(shown(cx), nothing, "its session of the same id");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.org_scope.put_account(account("org-a", "grace"), cx);
        workspace.open_code("session-c", window, cx);
        workspace.open_code("session-b", window, cx);
    });
    assert_eq!(shown(cx), nothing, "another person of the first organization");

    for (session, text) in [("session-a", "Words of before.\n\nHello A"), ("session-b", "Hello B")] {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.org_scope.put_account(account("org-a", "ada"), cx);
            workspace.open_code(session, window, cx);
        });
        let (words, files, problem) = shown(cx);
        assert_eq!(
            (words.as_str(), files),
            (text, vec!["big.log".to_string()]),
            "{session}"
        );
        assert!(
            problem.is_some_and(|problem| problem.contains("The account changed")),
            "{session}"
        );
    }
}
