use std::cell::RefCell;
use std::collections::VecDeque;

use nexus_cloud::Error;
use nexus_cloud::desktop::sessions::{CloudSession, State};
use nexus_workbench::event::{Effort, SessionAgent, Via};

use super::*;
use crate::cloud::waiting::Waiting;
use crate::code_run::NewSession;

fn start(via: Via) -> CloudStart {
    CloudStart {
        request_id: "req-1".into(),
        repo: "https://github.com/acme/api".into(),
        new: NewSession {
            project_id: String::new(),
            agent: SessionAgent::Claude,
            model: Some("sonnet".into()),
            permission_mode: "default".into(),
            effort: None,
            via,
            provider: None,
            worktree: false,
            review: None,
            base: None,
            text: "Fix the login".into(),
            attachments: Default::default(),
        },
        waiting: Waiting::default(),
        cloning: Default::default(),
        project: Some(ProjectRun::new("prj_abcdefabcdef", "Checkout")),
        memory: None,
    }
}

fn api(status: u16, code: &str) -> Error {
    Error::Api {
        status,
        code: code.into(),
        message: "raw".into(),
    }
}

fn session(state: State, thread: Option<&str>, error: Option<&str>) -> CloudSession {
    CloudSession {
        id: "cs_1".into(),
        repo: Some("acme/api".into()),
        state,
        thread_id: thread.map(String::from),
        error: error.map(String::from),
        ..CloudSession::default()
    }
}

#[test]
fn the_start_names_the_project_and_the_payer_follows_the_model_chip() {
    let plan = start(Via::Subscription);
    let run = plan.project.clone().unwrap_or_default();
    let asked = ask(&plan, &run);
    assert_eq!(asked.project, "prj_abcdefabcdef");
    assert_eq!(asked.key, "req-1", "the request id is the idempotency key");
    assert_eq!(asked.payer, "plan");
    assert!(asked.body().get("repo").is_none(), "never a repository with a project");
    assert_eq!(ask(&start(Via::Nexus), &run).payer, "nexus");
}

#[test]
fn the_project_start_sends_the_composer_mode_and_effort() {
    let mut start = start(Via::Nexus);
    start.new.permission_mode = "plan".into();
    start.new.effort = Some(Effort::High);
    let run = start.project.clone().unwrap_or_default();
    let body = ask(&start, &run).body();
    assert_eq!(body["permissionMode"], "plan");
    assert_eq!(body["effort"], "high");

    start.new.effort = None;
    assert!(ask(&start, &run).body()["effort"].is_null());
}

#[test]
fn every_refusal_says_why_in_words() {
    for (error, says) in [
        (api(409, "github_connection_required"), "Connect GitHub"),
        (api(409, "project_archived"), "archived"),
        (api(409, "project_has_no_repos"), "no repositories"),
        (api(409, "repo_setup_unavailable"), "GitHub App"),
        (api(400, "payer_unsupported"), "Nexus credits"),
        (api(400, "project_id_unsupported"), "Projects are off"),
        (api(429, "cloud_daily_starts"), "today"),
        (api(429, "cloud_machine_limit"), "Archive a cloud session first"),
        (api(429, "cloud_trial_limit"), "cloud machine limit"),
        (api(429, "cloud_trial_busy"), "free cloud machine"),
        (api(402, "payment_past_due"), "past due"),
        (Error::OverBudget, "budget"),
        (api(403, "cloud_not_enabled"), "turned on"),
        (api(403, "forbidden"), "role"),
        (Error::NotFound, "gone"),
        (Error::Network("down".into()), "can't be reached"),
    ] {
        let line = refusal(&error);
        assert!(line.contains(says), "{error:?} said {line:?}");
        assert!(!line.contains("raw"), "{error:?}: Gateway's raw text stays out");
        // The composer's note row does not wrap: with " It runs here now." the line fits New session's width.
        assert!(
            line.chars().count() <= 85,
            "{error:?}: {line:?} is too long for the note row"
        );
    }
    for line in [NOT_STARTED, FILES_FIRST] {
        assert!(line.chars().count() <= 85, "{line:?} is too long for the note row");
    }
}

#[test]
fn a_refused_start_is_read_once() {
    let run = ProjectRun::new("prj_abcdefabcdef", "Checkout");
    assert_eq!(refuse(&run, "No.".into()), "No.");
    assert_eq!(run.take_refused().as_deref(), Some("No."));
    assert_eq!(run.take_refused(), None, "Try again starts clean");
}

/// Scripted answers to `GET /v1/sessions/{id}`.
fn script(answers: Vec<Result<CloudSession, Error>>) -> RefCell<VecDeque<Result<CloudSession, Error>>> {
    RefCell::new(answers.into())
}

/// A start's wait, short for tests.
const QUICK: Patience = Patience {
    look: std::time::Duration::from_millis(5),
    most: std::time::Duration::from_millis(60),
};

#[tokio::test]
async fn the_start_waits_for_the_session_on_its_machine_through_blips() {
    let start = start(Via::Nexus);
    let run = start.project.clone().unwrap_or_default();
    let answers = script(vec![
        Ok(session(State::Starting, None, None)),
        Err(Error::Network("blip".into())),
        Ok(session(State::Running, Some("th_1"), None)),
    ]);
    let read = || {
        let next = answers.borrow_mut().pop_front();
        async move { next.unwrap_or_else(|| Err(Error::NotFound)) }
    };
    assert_eq!(thread_of(&start, &run, QUICK, read).await, Ok("th_1".into()));
}

#[tokio::test]
async fn an_ended_session_fails_the_start_and_try_again_starts_a_new_one() {
    let start = start(Via::Nexus);
    let run = start.project.clone().unwrap_or_default();
    let answers = script(vec![Ok(session(State::Failed, None, Some("setup failed")))]);
    let read = || {
        let next = answers.borrow_mut().pop_front();
        async move { next.unwrap_or_else(|| Err(Error::NotFound)) }
    };
    let failed = thread_of(&start, &run, QUICK, read).await;
    assert!(failed.is_err_and(|error| error.contains("setup failed")));
    assert_eq!(
        ask(&start, &run).key,
        "req-1-1",
        "a new key: the ended session is not answered again"
    );
}

#[tokio::test]
async fn a_start_the_person_ended_stops_waiting() {
    let start = start(Via::Nexus);
    let run = start.project.clone().unwrap_or_default();
    start.waiting.end();
    let read = || async { Ok(session(State::Starting, None, None)) };
    assert_eq!(thread_of(&start, &run, QUICK, read).await, Err(ENDED.to_string()));
}

#[tokio::test]
async fn a_machine_that_never_starts_the_session_fails_at_the_deadline() {
    let start = start(Via::Nexus);
    let run = start.project.clone().unwrap_or_default();
    let read = || async { Ok(session(State::Starting, None, None)) };
    assert_eq!(thread_of(&start, &run, QUICK, read).await, Err(NOT_STARTED.to_string()));
    assert_eq!(
        Patience::START.most,
        std::time::Duration::from_secs(300),
        "five minutes outside tests"
    );
}

#[test]
fn a_project_start_is_known_by_its_gateway_session_until_its_thread_arrives() {
    let start = start(Via::Nexus);
    let run = start.project.clone().unwrap_or_default();
    assert_eq!(start.session_id(), "t_req-1");
    run.with(|state| state.session = Some("cs_1".into()));
    assert_eq!(
        start.machine_session(),
        "cs_1",
        "its machine carries Gateway's session id"
    );
    run.with(|state| state.thread = Some("th_1".into()));
    assert_eq!(start.session_id(), "th_1");
}
