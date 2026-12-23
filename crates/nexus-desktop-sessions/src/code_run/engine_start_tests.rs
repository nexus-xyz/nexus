use nexus_workbench::event::{Effort, SessionAgent, Via};
use nexus_workbench::{Config, Workbench};
use serde_json::json;

use super::super::{GpuiMachine, fixture_host};
use super::*;

fn new_session() -> NewSession {
    NewSession {
        project_id: "p_1".into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: "plan".into(),
        effort: None,
        via: Via::Nexus,
        provider: None,
        worktree: true,
        review: None,
        base: Some("release".into()),
        text: "Fix the login".into(),
        attachments: Draft::default(),
    }
}

fn asked(new: &NewSession) -> serde_json::Value {
    serde_json::to_value(intent(new, Vec::new())).expect("an intent")
}

/// The engine would fill a value that is left out by the project's settings, which is not what the form showed.
#[test]
fn the_engine_gets_each_value_the_form_showed() {
    let mut new = new_session();
    assert_eq!(
        asked(&new),
        json!({
            "project": "p_1", "text": "Fix the login", "agent": "claude", "model": "default", "effort": "default",
            "mode": "plan", "provider": "nexus", "worktree": true, "base": "release",
        })
    );
    new.model = Some("opus".into());
    new.effort = Some(Effort::High);
    new.via = Via::Subscription;
    new.review = Some(7);
    let review = asked(&new);
    assert_eq!(review["provider"], "subscription:claude:own");
    assert_eq!((&review["model"], &review["effort"]), (&json!("opus"), &json!("high")));
    // A review works on the pull request's own branch.
    assert_eq!((&review["review"], review.get("base")), (&json!("7"), None));
    // A saved provider pays, and works in the project's folder.
    new.provider = Some(nexus_workbench::provider::InstanceId::new("key:mine".into()));
    let saved = asked(&new);
    assert_eq!(
        (&saved["provider"], &saved["worktree"]),
        (&json!("key:mine"), &json!(false))
    );
    assert_eq!((saved.get("review"), saved.get("base")), (None, None));
}

#[tokio::test]
async fn another_account_starts_nothing_and_a_refused_value_goes_the_older_way() {
    let root = tempfile::tempdir().expect("a folder");
    let store = nexus_workbench::app_store::open(root.path(), true).expect("a store");
    let host = Arc::new(fixture_host(Arc::new(|| None)));
    let config = Config {
        scope: "gateway|acme".into(),
        ..Config::default()
    };
    let workbench = Workbench::new(store, host.clone(), config).expect("a workbench");
    let account = workbench.start_authority();
    let home = root.path().to_path_buf();
    let api = Arc::new(Api::new(workbench, Arc::new(GpuiMachine { host, home })));
    let start = async |account: &StartAuthority| {
        let engine = Engine::Own(api.clone(), None);
        engine.start(&new_session(), For::Here(account)).await
    };

    let other = StartAuthority {
        scope: "gateway|other".into(),
        ..account.clone()
    };
    let refused = start(&other).await.expect_err("another account");
    assert!(refused.contains("account changed"), "{refused}");
    // The project is not there, and the older way says so in its own words.
    let older = start(&account).await.expect("no error yet");
    assert!(matches!(older, Start::Older(_)), "{older:?}");
}

/// A lost answer may hide a session that started, so the older way asks for the same one.
#[test]
fn only_an_answer_that_settles_it_ends_the_start() {
    let refused = |code: &str, param: &str| Why::from(ErrorObject::new(code, "No.").with_param(param));
    let ends = Why::Final("No.".into());
    assert_eq!(refused("start_refused", "account"), ends);
    assert_eq!(refused("invalid_request", "text"), ends);
    assert!(matches!(refused("start_refused", "model"), Why::Older(_)));
    assert!(matches!(refused("unknown_call", "call"), Why::Older(_)));
    assert_eq!(Why::from(CallError::Lost), Why::Lost);
}
