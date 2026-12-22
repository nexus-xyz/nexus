//! The tools for the checks of a fan-out, called as the lead's run calls them, with the flag on. Over HTTP the flag is
//! off: `unsafe_code` is forbidden, so a test cannot set the variable. `tests/orchestra/verify_sessions.rs` covers that.
use crate::support;
use std::time::{Duration, Instant};

use crate::verify_run::{attempts, setup_checks, worktree};
use nexus_workbench::orchestra::verify_sessions::{call, status_call};
use serde_json::{Value, json};
use support::*;

fn body(answer: &Value) -> Value {
    serde_json::from_str(answer["content"][0]["text"].as_str().expect("JSON text")).expect("answer")
}

/// `verify_sessions` as the lead calls it, with the flag on. The answer is a success.
async fn run(s: &Setup, lead: &str, args: Value) -> Value {
    let answer = call(&s.workbench, lead, Some(&args), true).await;
    assert_eq!(answer["isError"], false, "{answer}");
    body(&answer)
}

/// `verification_status`. The answer is a success.
async fn read(s: &Setup, lead: &str, args: Value) -> Value {
    let answer = status_call(&s.workbench, lead, Some(&args)).await;
    assert_eq!(answer["isError"], false, "{answer}");
    body(&answer)
}

/// The lead and the one attempt of a fan-out.
async fn fan_out(s: &Setup) -> (String, String) {
    let attempt = attempts(s, &["A"]).await.remove(0);
    let lead = support::thread(&s.workbench, &attempt).parent_thread_id;
    (lead.expect("the attempt has a lead"), attempt)
}

/// Waits until the status of `attempt` shows `state`.
async fn until(s: &Setup, lead: &str, attempt: &str, state: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let view = read(s, lead, json!({"action": "status", "session_ids": [attempt]})).await["attempts"][0].clone();
        if view["state"] == state {
            return view;
        }
        assert!(Instant::now() < deadline, "no {state} for {attempt}: {view}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pass_is_fresh_until_the_branch_moves() {
    let s = setup_checks("verify-sessions-status");
    let (lead, attempt) = fan_out(&s).await;
    let queued = run(
        &s,
        &lead,
        json!({"action": "check", "session_ids": [attempt], "script_id": "pass"}),
    )
    .await;
    assert!(queued["attempts"][0].get("error").is_none(), "{queued}");

    let passed = until(&s, &lead, &attempt, "passed").await;
    assert_eq!(passed["fresh"], true);
    assert_eq!(passed["tested_commit"], passed["head"]);

    let dir = worktree(&s, &attempt);
    std::fs::write(dir.join("new.rs"), "fn f() {}\n").unwrap_or_else(|e| panic!("{e}"));
    git(&dir, &["add", "new.rs"]);
    git(&dir, &["commit", "--quiet", "-m", "new"]);
    let stale = until(&s, &lead, &attempt, "passed").await;
    assert_eq!(stale["fresh"], false);
    assert_ne!(stale["tested_commit"], stale["head"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_error_on_one_attempt_does_not_cancel_the_check_of_another() {
    let s = setup_checks("verify-sessions-partial");
    let (lead, attempt) = fan_out(&s).await;
    let answer = run(
        &s,
        &lead,
        json!({"action": "check", "session_ids": ["t_missing", attempt], "script_id": "pass"}),
    )
    .await;
    assert_eq!(answer["attempts"][0]["error"]["code"], "not_your_session", "{answer}");
    assert!(answer["attempts"][1].get("error").is_none(), "{answer}");
    until(&s, &lead, &attempt, "passed").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stop_ends_a_check_that_runs() {
    let s = setup_checks("verify-sessions-stop");
    let (lead, attempt) = fan_out(&s).await;
    run(
        &s,
        &lead,
        json!({"action": "check", "session_ids": [attempt], "script_id": "long"}),
    )
    .await;
    until(&s, &lead, &attempt, "checking").await;
    run(&s, &lead, json!({"action": "stop", "session_ids": [attempt]})).await;
    until(&s, &lead, &attempt, "stopped").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn commands_name_the_project_commands_and_never_show_one() {
    let s = setup_checks("verify-sessions-commands");
    let (lead, _) = fan_out(&s).await;
    let answer = read(&s, &lead, json!({"action": "commands"})).await;
    let ids: Vec<&str> = answer["commands"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|command| command["id"].as_str().expect("an id"))
        .collect();
    assert_eq!(ids, ["pass", "fail", "long"]);
    let text = answer.to_string();
    assert!(!text.contains("exit 0") && !text.contains("exit 3"), "{text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_that_does_not_fit_its_tool_is_refused() {
    let s = setup_checks("verify-sessions-input");
    let too_many: Vec<String> = (0..17).map(|n| format!("t_{n}")).collect();
    let for_verify = [
        json!({"action": "check", "session_ids": ["t_a"]}),
        json!({"action": "check", "session_ids": [], "script_id": "pass"}),
        json!({"action": "stop", "session_ids": ["t_a"], "script_id": "pass"}),
        json!({"action": "status", "session_ids": ["t_a"]}),
        json!({"action": "check", "session_ids": too_many, "script_id": "pass"}),
        json!({"action": "check", "session_ids": ["t_a"], "script_id": "pass", "command": "rm -rf"}),
    ];
    for args in for_verify {
        let answer = call(&s.workbench, "t_lead", Some(&args), true).await;
        assert_eq!(answer["isError"], true, "{args}");
        assert_eq!(body(&answer)["code"], "bad_input", "{args}");
    }
    let for_status = [
        json!({"action": "status"}),
        json!({"action": "commands", "session_ids": ["t_a"]}),
        json!({"action": "commands", "session_ids": []}),
        json!({"action": "check", "session_ids": ["t_a"], "script_id": "pass"}),
    ];
    for args in for_status {
        let answer = status_call(&s.workbench, "t_lead", Some(&args)).await;
        assert_eq!(answer["isError"], true, "{args}");
        assert_eq!(body(&answer)["code"], "bad_input", "{args}");
    }
}
