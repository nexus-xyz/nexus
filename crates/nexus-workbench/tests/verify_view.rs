//! What the compare card reads of the checks (`wb_verify_state`), and how "Keep this one" ends its siblings' checks.
//! The checks run in real worktrees, as in `verify_run.rs`.
use crate::support;
use std::time::{Duration, Instant};

use crate::verify_run::{attempts, setup_checks, worktree};
use nexus_workbench::verify::{Outcome, Reason};
use nexus_workbench::verify_view::{AttemptCheck, CheckWord};
use support::*;

async fn state(s: &Setup, thread: &str) -> AttemptCheck {
    s.workbench
        .verify_state(&[thread.to_string()])
        .await
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no state for {thread}"))
}

async fn until(s: &Setup, thread: &str, word: CheckWord) -> AttemptCheck {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let found = state(s, thread).await;
        if found.word == word {
            return found;
        }
        assert!(
            Instant::now() < deadline,
            "{thread} stayed {:?}, not {word:?}",
            found.word
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// An attempt goes from never checked, to waiting behind another, to checking, to passed; a new commit makes the pass
/// stale, and Keep asks first until a fresh one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_state_follows_the_check_and_a_new_commit_makes_a_pass_stale() {
    let s = setup_checks("view-words");
    let ids = attempts(&s, &["A", "B"]).await;
    let never = state(&s, &ids[1]).await;
    assert_eq!(
        (never.word, never.reason),
        (CheckWord::NeverChecked, Some(Reason::NeverChecked))
    );

    s.workbench
        .run_check(&ids[0], "long")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    s.workbench
        .run_check(&ids[1], "pass")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    until(&s, &ids[0], CheckWord::Checking).await;
    let waiting = state(&s, &ids[1]).await;
    assert_eq!(
        (waiting.word, waiting.reason),
        (CheckWord::Waiting, Some(Reason::Checking))
    );

    s.workbench.stop_check(&ids[0]).await.unwrap_or_else(|e| panic!("{e}"));
    let passed = until(&s, &ids[1], CheckWord::Passed).await;
    assert_eq!(passed.reason, None, "a fresh pass keeps without asking");
    assert_eq!(passed.tested_commit, passed.head);

    let dir = worktree(&s, &ids[1]);
    std::fs::write(dir.join("new.rs"), "fn f() {}\n").unwrap_or_else(|e| panic!("{e}"));
    git(&dir, &["add", "new.rs"]);
    git(&dir, &["commit", "--quiet", "-m", "new"]);
    let stale = state(&s, &ids[1]).await;
    assert_eq!((stale.word, stale.reason), (CheckWord::Stale, Some(Reason::Stale)));
}

/// Keep this one ends the checks of the attempts it discards, with the merge.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn keeping_an_attempt_ends_the_checks_of_its_siblings() {
    let s = setup_checks("view-keep");
    let ids = attempts(&s, &["A", "B"]).await;
    s.workbench
        .run_check(&ids[1], "long")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    until(&s, &ids[1], CheckWord::Checking).await;

    // A merge waits for the parent's turn to end.
    let lead = thread(&s.workbench, &ids[0]).parent_thread_id.unwrap_or_default();
    end_relay(&s, &lead).await;
    support::until("the lead is idle", || {
        thread(&s.workbench, &lead).status == nexus_workbench::event::ThreadStatus::Idle
    })
    .await;

    s.workbench
        .keep_subsession(&ids[0])
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let ended = until(&s, &ids[1], CheckWord::Stopped).await;
    assert_eq!(ended.reason, Some(Reason::NotPassed));
    let attempt = s.workbench.check_state(&ids[1]).await.unwrap_or_default();
    assert_eq!(
        attempt
            .and_then(|attempt| attempt.verdict)
            .map(|verdict| verdict.outcome),
        Some(Outcome::Stopped)
    );
}
