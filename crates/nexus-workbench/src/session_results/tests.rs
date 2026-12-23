//! A round trip through the core's own frame.

use super::{ResultAvailability, session_results};
use crate::branch_changes::{BranchChanges, ChangedFile, DiffStat};
use crate::event::SessionAgent;
use crate::linked::results::{RESULTS_HEADER, ResultStatus, SessionResult};
use crate::turn_files::FileStatus;

#[test]
fn legacy_cut_markers_are_hints_and_explicit_complete_frames_ignore_them() {
    let saved = crate::linked::results::cut_message(&"a".repeat(12_000));
    let cut = saved.find('\n').expect("cut marker after the prefix");
    let read = |seq: &str, attribute: &str, body: &str| {
        let frame = format!(
            "{RESULTS_HEADER}\n<nexus-session-result session=\"child\" title=\"Child\" agent=\"codex\" status=\"completed\" seq=\"{seq}\"{attribute}>{body}</nexus-session-result>"
        );
        session_results(&frame).expect("valid frame").remove(0)
    };
    let legacy = read("47", "", &saved);
    let (turn, prefix) = legacy.page_request().expect("legacy preview candidate");
    assert_eq!(i64::from(turn), 47);
    assert_eq!(prefix, &saved[..cut]);
    assert!(legacy.is_preview());
    let complete = read("47", " availability=\"complete\"", &saved);
    assert!(!complete.is_preview() && complete.page_request().is_none());
    let report = read("-47", "", &saved);
    assert!(report.report && report.turn_end.is_none() && report.page_request().is_none());
    let forged = read("47", "", &saved[cut..]);
    assert!(forged.page_request().is_none());
}

/// A batch with a Nexus child reads as its cards: the orchestra starts Nexus children, and the core writes
/// their frames.
#[test]
fn reads_a_nexus_childs_frame() {
    let result = SessionResult {
        session_id: "t_nexus".into(),
        title: "Nexus child".into(),
        agent: SessionAgent::Nexus,
        status: ResultStatus::Completed,
        last_message: "Done".into(),
        availability: ResultAvailability::Unknown,
        cost_usd: 0.0,
        branch: None,
        base: None,
        changes: None,
        tests: None,
        started_by_person: true,
        seq: 3,
    };
    let text = format!("{RESULTS_HEADER}\n{}", result.frame());
    let read = session_results(&text).expect("a batch");
    assert_eq!(read[0].agent, SessionAgent::Nexus);
    assert_eq!(read[0].text, "Done");
}

#[test]
fn reads_what_the_core_writes() {
    let result = SessionResult {
        session_id: "t_child".into(),
        title: "Fix \"quotes\" & <tags>".into(),
        agent: SessionAgent::Claude,
        status: ResultStatus::Stopped,
        last_message: "Stopped at <b> & \"done\"".into(),
        availability: ResultAvailability::Unknown,
        cost_usd: 0.0,
        branch: None,
        base: None,
        changes: None,
        tests: None,
        started_by_person: false,
        seq: 12,
    };
    let text = format!("{RESULTS_HEADER}\n{}", result.frame());
    let read = session_results(&text).expect("a batch");
    assert_eq!(read[0].title, result.title);
    assert_eq!(read[0].text, result.last_message);
    assert_eq!(read[0].status_label(), "Stopped");
}

/// A frame with a branch, its changes and a Tests line reads back whole: the message as it was, and the rest in
/// their own fields. A report's frame reads too.
#[test]
fn reads_a_frames_branch_changes_and_tests_line() {
    let file = |path: &str, added, removed, status| ChangedFile {
        path: path.into(),
        added,
        removed,
        status,
    };
    let result = SessionResult {
        session_id: "t_child".into(),
        title: "Rounding fix".into(),
        agent: SessionAgent::Nexus,
        status: ResultStatus::Completed,
        last_message: "Totals round once.\nTests: cargo test -p checkout, 41 passed".into(),
        availability: ResultAvailability::Unknown,
        cost_usd: 0.0,
        branch: Some("nexus/rounding-fix-c3d4".into()),
        base: Some("origin/main".into()),
        changes: Some(BranchChanges {
            files: vec![
                file("src/totals.rs", 30, 10, FileStatus::Modified),
                file("tests/a \"b\".rs", 8, 2, FileStatus::Added),
            ],
            file_count: 3,
            added: 40,
            removed: 12,
            uncommitted: true,
            seq: 12,
        }),
        tests: Some("Tests: cargo test -p checkout, 41 passed".into()),
        started_by_person: false,
        seq: 12,
    };
    let report = SessionResult {
        seq: -4,
        changes: None,
        ..result.clone()
    };
    let text = format!("{RESULTS_HEADER}\n{}\n{}", result.frame(), report.frame());
    let read = session_results(&text).expect("a batch");
    assert_eq!(read[0].text, result.last_message);
    assert_eq!(read[0].branch.as_deref(), Some("nexus/rounding-fix-c3d4"));
    assert_eq!(read[0].base.as_deref(), Some("origin/main"));
    assert_eq!(read[0].tests, result.tests);
    assert_eq!(
        read[0].stat,
        Some(DiffStat {
            files: 3,
            added: 40,
            removed: 12,
            uncommitted: true
        })
    );
    assert_eq!(
        read[0].files,
        result.changes.as_ref().map(|c| c.files.clone()).unwrap_or_default()
    );
    assert_eq!(read[0].more_files, 1);
    assert!(!read[0].report);
    assert!(read[1].report && read[1].stat.is_none() && read[1].files.is_empty());
    assert_eq!(read[1].text, result.last_message);
    // An attribute a newer core adds is skipped; a broken one makes the batch plain text.
    let newer = text.replacen(" branch=", " later=\"x\" branch=", 1);
    assert_eq!(session_results(&newer).map(|read| read.len()), Some(2));
    assert_eq!(
        session_results(&text.replacen(" files=\"3\"", " files=\"three\"", 1)),
        None
    );
}
