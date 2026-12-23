//! Reading linked sessions' results back. `nexus-workbench` has the round trip through the frame it writes.

use std::collections::HashMap;

use super::{ReadResult, ResultAvailability, ResultTurnEnd, is_result_batch, own_results, session_results};
use crate::event::SessionAgent;
use crate::result_text::ResultStatus;
use crate::session_lines::RESULTS_HEADER;

fn batch() -> String {
    format!(
        "{RESULTS_HEADER}\n<nexus-session-result session=\"child/one\" title=\"Builder &lt;one&gt;\" agent=\"codex\" status=\"completed\" seq=\"7\">Use &lt;script&gt; as text &amp; keep &amp;lt; escaped.</nexus-session-result>\n<nexus-session-result session=\"reviewer\" title=\"Reviewer\" agent=\"claude\" status=\"failed\" seq=\"9\">The review failed.</nexus-session-result>"
    )
}

#[test]
fn reads_the_cores_escaped_batched_frames_as_separate_reports() {
    let text = batch();
    assert!(is_result_batch(&text));
    let results = session_results(&text).expect("a batch");
    assert_eq!(
        results[0],
        ReadResult {
            session_id: "child/one".into(),
            title: "Builder <one>".into(),
            agent: SessionAgent::Codex,
            status: ResultStatus::Completed,
            text: "Use <script> as text & keep &lt; escaped.".into(),
            report: false,
            turn_end: ResultTurnEnd::try_from(7).ok(),
            availability: ResultAvailability::Unknown,
            branch: None,
            base: None,
            stat: None,
            tests: None,
            files: vec![],
            more_files: 0,
        }
    );
    assert_eq!(results[1].session_id, "reviewer");
    assert_eq!(results[1].status, ResultStatus::Failed);
    assert_eq!(results[1].status_label(), "Failed");
}

#[test]
fn refuses_a_partial_or_malformed_batch() {
    let text = batch();
    assert_eq!(session_results(&format!("{text}\n<malformed>")), None);
    assert_eq!(session_results(&text[..text.len() - 5]), None);
    assert_eq!(session_results(RESULTS_HEADER), None);
    assert_eq!(session_results(&format!("{RESULTS_HEADER}\n")), None);
    assert_eq!(session_results("Plain message"), None);
    let zero = text.replace("seq=\"7\"", "seq=\"07\"");
    assert_eq!(session_results(&zero), None);
    let overflow = text.replace("seq=\"7\"", "seq=\"9223372036854775808\"");
    assert_eq!(session_results(&overflow), None);
    let unknown = text.replace("agent=\"codex\"", "agent=\"gemini\"");
    assert_eq!(session_results(&unknown), None);
}

#[test]
fn a_batch_shows_as_results_only_in_its_parent_from_its_own_children() {
    let parents: HashMap<&str, Option<&str>> = HashMap::from([
        ("lead", None),
        ("child/one", Some("lead")),
        ("reviewer", Some("lead")),
        ("stranger", Some("elsewhere")),
    ]);
    let parent_of = |id: &str| parents.get(id).copied();
    let parsed = || session_results(&batch());
    assert_eq!(
        own_results(parsed(), "child/one", Some("lead"), parent_of).map(|own| own.len()),
        Some(2)
    );
    // In another session, or with nothing on screen, it is a plain message.
    assert_eq!(own_results(parsed(), "child/one", Some("other"), parent_of), None);
    assert_eq!(own_results(parsed(), "child/one", None, parent_of), None);
    // From a known session that is not a child here: a plain message with all its text.
    assert_eq!(own_results(parsed(), "stranger", Some("lead"), parent_of), None);
    // A deleted sender still counts, so a batch stays a batch after its child goes.
    assert_eq!(
        own_results(parsed(), "gone", Some("lead"), parent_of).map(|own| own.len()),
        Some(2)
    );
}

#[test]
fn drops_the_frames_of_a_known_session_that_is_not_a_child() {
    let parents: HashMap<&str, Option<&str>> =
        HashMap::from([("child/one", Some("elsewhere")), ("reviewer", Some("lead"))]);
    let own = own_results(session_results(&batch()), "reviewer", Some("lead"), |id| {
        parents.get(id).copied()
    });
    assert_eq!(
        own.map(|own| own
            .into_iter()
            .map(|(index, result)| (index, result.session_id))
            .collect::<Vec<_>>()),
        Some(vec![(1, "reviewer".to_string())])
    );
}
