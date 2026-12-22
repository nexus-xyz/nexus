//! The runner of checks: real terminals in real worktrees, driven with the fake agents.
use crate::support;
use std::path::Path;
use std::time::{Duration, Instant};

use nexus_workbench::event::SessionAgent;
use nexus_workbench::scripts::ProjectScript;
use nexus_workbench::verify::{Attempt, Outcome};
use nexus_workbench::{Config, Limits, Wait, WaitMode};
use support::*;

const LONG: &str = if cfg!(windows) {
    "ping -n 60 127.0.0.1 >nul"
} else {
    "sleep 60"
};

fn script(id: &str, command: &str) -> ProjectScript {
    ProjectScript {
        id: id.into(),
        name: id.into(),
        command: command.into(),
        shortcut: None,
        is_check: false,
    }
}

/// A lead with one finished attempt per title, and the project's commands.
pub(crate) async fn attempts(s: &Setup, titles: &[&str]) -> Vec<String> {
    let git_user = s.root.join("repo");
    git(&git_user, &["config", "user.name", "T"]);
    git(&git_user, &["config", "user.email", "t@example.com"]);
    let lead = root_at_work(s, new_root(&s.project, "relay Plan the release")).await;
    let commands = vec![script("pass", "exit 0"), script("fail", "exit 3"), script("long", LONG)];
    s.workbench
        .set_project_scripts(&lead.project_id, commands)
        .unwrap_or_else(|e| panic!("{e}"));
    let mut ids = Vec::new();
    for title in titles {
        let child = start(s, &lead.id, SessionAgent::Claude, title, "Count the notes").await;
        let wait = Wait {
            session_ids: Some(vec![child.id.clone()]),
            timeout: Duration::from_secs(60),
            mode: WaitMode::All,
        };
        s.workbench
            .wait_children(&lead.id, wait)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        ids.push(child.id);
    }
    screen(s, &ids);
    ids
}

/// Stands in for the app's terminal screen. On Windows, ConPTY holds a person's command until a screen answers its
/// first cursor query (`terminal/process.rs`), and a test has no screen. One answer per terminal: a second one reruns
/// the command.
fn screen(s: &Setup, threads: &[String]) {
    if !cfg!(windows) {
        return;
    }
    for thread in threads {
        let (workbench, thread) = (s.workbench.clone(), thread.clone());
        nexus_task::spawn(async move {
            let mut answered = std::collections::HashSet::new();
            loop {
                let listed = workbench.terminal(&thread, "list", serde_json::json!({}), true).await;
                for entry in listed.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default() {
                    let id = entry["id"].as_str().unwrap_or_default().to_string();
                    let data = serde_json::json!({ "id": id, "data": "\u{1b}[1;1R", "lease": entry["lease"] });
                    if entry["status"] != "running" || answered.contains(&id) {
                        continue;
                    }
                    // Answer only once the query came, or ConPTY never sees the answer.
                    let read = workbench
                        .terminal(&thread, "read", serde_json::json!({ "id": id, "wait_ms": 100 }), true)
                        .await;
                    let asked = read.is_ok_and(|v| v["output"].as_str().is_some_and(|out| out.contains("\u{1b}[6n")));
                    if asked && workbench.terminal(&thread, "input", data, true).await.is_ok() {
                        answered.insert(id);
                    }
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        });
    }
}

pub(crate) fn setup_checks(name: &str) -> Setup {
    setup_with(name, Limits::default(), true, |config| Config {
        terminal: true,
        ..config
    })
}

/// Waits for the attempt's last verdict to be `outcome`.
async fn verdict(s: &Setup, thread: &str, outcome: Outcome) -> Attempt {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let found = s.workbench.check_state(thread).await.unwrap_or_default();
        if let Some(attempt) = found.filter(|a| a.verdict.as_ref().is_some_and(|v| v.outcome == outcome)) {
            return attempt;
        }
        assert!(Instant::now() < deadline, "no {outcome:?} verdict for {thread}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Waits until the shared terminal's list shows `count` terminals of the attempt. A closed terminal is not listed.
async fn terminals_listed(s: &Setup, thread: &str, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let listed = s.workbench.terminal(thread, "list", serde_json::json!({}), true).await;
        let shown = listed.ok().and_then(|v| v.as_array().map(Vec::len)).unwrap_or(0);
        if shown == count {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the list shows {shown} terminals, not {count}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

pub(crate) fn worktree(s: &Setup, thread: &str) -> std::path::PathBuf {
    let worktree = support::thread(&s.workbench, thread).worktree;
    Path::new(&worktree.unwrap_or_else(|| panic!("{thread} has no worktree")).path).to_path_buf()
}

/// A verdict names the commit its check ran on, and a later commit makes it stale.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_verdict_names_its_commit_and_a_new_commit_makes_it_stale() {
    let s = setup_checks("check-verdict");
    let attempt = attempts(&s, &["A"]).await.remove(0);
    s.workbench
        .run_check(&attempt, "pass")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let passed = verdict(&s, &attempt, Outcome::Passed).await;
    assert!(passed.fresh_pass());

    let dir = worktree(&s, &attempt);
    std::fs::write(dir.join("new.rs"), "fn f() {}\n").unwrap_or_else(|e| panic!("{e}"));
    git(&dir, &["add", "new.rs"]);
    git(&dir, &["commit", "--quiet", "-m", "new"]);
    let stale = s
        .workbench
        .check_state(&attempt)
        .await
        .unwrap_or_default()
        .unwrap_or_else(|| panic!("tracked"));
    assert!(!stale.fresh_pass());
    assert_eq!(
        stale.verdict, passed.verdict,
        "the old verdict stays, tied to its commit"
    );

    s.workbench
        .run_check(&attempt, "fail")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    verdict(&s, &attempt, Outcome::Failed).await;
}

/// An attempt is grouped as the compare card groups it, by the turn that started it, not by its parent.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_attempt_joins_the_group_of_the_turn_that_started_it() {
    let s = setup_checks("check-group");
    let attempt = attempts(&s, &["A"]).await.remove(0);
    let thread = support::thread(&s.workbench, &attempt);
    let turn = thread.group_id.expect("a fan-out attempt has a group id");
    assert_ne!(Some(&turn), thread.parent_thread_id.as_ref());
    s.workbench
        .run_check(&attempt, "pass")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let tracked = verdict(&s, &attempt, Outcome::Passed).await;
    assert_eq!(tracked.group, turn);
}

/// One check runs at a time per project: B, which would pass at once, waits until A is stopped.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_check_waits_for_the_one_before_it() {
    let s = setup_checks("check-queue");
    let ids = attempts(&s, &["A", "B"]).await;
    s.workbench
        .run_check(&ids[0], "long")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    s.workbench
        .run_check(&ids[1], "pass")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    tokio::time::sleep(Duration::from_secs(3)).await;
    let waiting = s.workbench.check_state(&ids[1]).await.unwrap_or_default();
    assert_eq!(waiting.and_then(|a| a.verdict), None, "B ran while A still ran");

    s.workbench.stop_check(&ids[0]).await.unwrap_or_else(|e| panic!("{e}"));
    verdict(&s, &ids[0], Outcome::Stopped).await;
    verdict(&s, &ids[1], Outcome::Passed).await;
}

/// The runner's own tick ends a check past its limit. The test sends the machine no event until the terminal is gone,
/// because `check_state` would end the check too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_check_past_its_limit_ends_as_could_not_run() {
    let s = setup_checks("check-limit");
    let attempt = attempts(&s, &["A"]).await.remove(0);
    s.workbench.set_check_limit(Duration::from_millis(1500));
    s.workbench
        .run_check(&attempt, "long")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    terminals_listed(&s, &attempt, 1).await;
    terminals_listed(&s, &attempt, 0).await;
    verdict(&s, &attempt, Outcome::CouldNotRun).await;
}

/// A check that ends closes its terminal: the shared terminal's list does not keep it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_finished_check_closes_its_terminal() {
    let s = setup_checks("check-closes");
    let attempt = attempts(&s, &["A"]).await.remove(0);
    s.workbench
        .run_check(&attempt, "pass")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    verdict(&s, &attempt, Outcome::Passed).await;
    terminals_listed(&s, &attempt, 0).await;
}

/// A stopped check ends as stopped, its process ends, and its terminal closes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stopped_check_ends_its_process_and_closes_its_terminal() {
    let s = setup_checks("check-stop");
    let attempt = attempts(&s, &["A"]).await.remove(0);
    s.workbench
        .run_check(&attempt, "long")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    terminals_listed(&s, &attempt, 1).await;
    let listed = s
        .workbench
        .terminal(&attempt, "list", serde_json::json!({}), true)
        .await;
    let id = listed.unwrap_or_default()[0]["id"].clone();
    // Let the runner note the terminal, so the stop has to close it.
    tokio::time::sleep(Duration::from_secs(1)).await;
    s.workbench.stop_check(&attempt).await.unwrap_or_else(|e| panic!("{e}"));
    verdict(&s, &attempt, Outcome::Stopped).await;
    terminals_listed(&s, &attempt, 0).await;
    // The command was `LONG`, which runs for a minute: an exit code now means the stop killed it.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let read = s
            .workbench
            .terminal(&attempt, "read", serde_json::json!({ "id": id }), true)
            .await;
        if read.is_ok_and(|view| view["terminal"]["exitCode"].is_i64()) {
            return;
        }
        assert!(Instant::now() < deadline, "the stopped check's process did not end");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A second request for an attempt that already has a check is refused, and the first check keeps its command.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_second_request_does_not_swap_the_command_of_a_waiting_check() {
    let s = setup_checks("check-swap");
    let ids = attempts(&s, &["A", "B"]).await;
    s.workbench
        .run_check(&ids[0], "long")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    s.workbench
        .run_check(&ids[1], "pass")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let again = s.workbench.run_check(&ids[1], "fail").await.err().unwrap_or_default();
    assert!(again.contains("already has a check"), "{again}");

    s.workbench.stop_check(&ids[0]).await.unwrap_or_else(|e| panic!("{e}"));
    verdict(&s, &ids[1], Outcome::Passed).await;
}

/// The command comes from the project's own list, and the whole feature is off unless the person turns it on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_a_listed_command_runs_and_only_with_the_flag() {
    let s = setup_checks("check-refusals");
    let attempt = attempts(&s, &["A"]).await.remove(0);
    let unknown = s
        .workbench
        .run_check(&attempt, "from-the-repo")
        .await
        .err()
        .unwrap_or_default();
    assert!(unknown.contains("no command with that id"), "{unknown}");
    let off = s
        .workbench
        .check_attempt(&attempt, "pass")
        .await
        .err()
        .unwrap_or_default();
    assert!(off.contains("NEXUS_VERIFY_FAN_OUT"), "{off}");
}
