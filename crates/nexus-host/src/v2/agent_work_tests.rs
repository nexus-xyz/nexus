//! The `agentWork` operations that the shared scenarios cannot set up: files that can come back, and what waits for what.

use futures::FutureExt;
use serde_json::{Value, json};

use super::commands::Lanes;
use super::conformance_tests::{Host, on_a_still_clock};
use super::played_folder::{make, write};
use super::watch_tests::{call, host};

async fn restore(host: &mut Host, key: &str, after: u64, dry_run: bool) -> Value {
    let args = json!({"session": "a", "after": after, "dryRun": dry_run, "idempotencyKey": key});
    call(host, "restoreSessionFiles", args).await
}

#[test]
fn a_count_changes_no_file_and_a_restore_waits_for_the_turn() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        let setup = json!({"repository": true, "files": {"a.txt": {"text": "one\n"}}});
        make(&folder, &serde_json::from_value(setup).expect("a folder"));
        let end = json!({"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "costUsd": null,
            "durationMs": 1, "error": null});
        let end = serde_json::from_value(end).expect("an event");
        host.sessions["a"].does(end).expect("stored");
        let start = json!({"kind": "turnStart", "turnId": "tu_2"});
        let start = serde_json::from_value(start).expect("an event");
        host.sessions["a"].does(start).expect("stored");
        let name = nexus_workbench::changes_source::checkpoint_prefix("a");
        nexus_workbench::git::checkpoint(&folder, &format!("{name}{:010}", 3)).expect("a checkpoint");
        write(&folder, "a.txt", "two\n");
        write(&folder, "b.txt", "new\n");
        let text = || std::fs::read_to_string(folder.join("a.txt")).expect("a file");

        let other = restore(&mut host, "k1", 2, true).await;
        assert_eq!(
            other["error"]["code"], "invalid_request",
            "no turn ended there: {other}"
        );
        let counted = restore(&mut host, "k2", 3, true).await;
        // Nothing shows that the agent made the new one, or that it changed the other.
        let expected =
            json!({"files": 1, "stayed": ["b.txt"], "stayedCount": 1, "edited": ["a.txt"], "editedCount": 1});
        assert_eq!(counted["ok"], expected, "{counted}");
        assert_eq!(text(), "two\n", "it only counts");
        let refused = restore(&mut host, "k3", 3, false).await;
        let reason = refused["error"]["message"].as_str().expect("a reason");
        assert!(reason.contains("still working"), "{refused}");
        assert_eq!(text(), "two\n");
    });
}

/// `restoreSessionFiles` takes the later messages out of the conversation, so going back to one of them after it is
/// refused. A client must hear that.
#[test]
fn going_back_to_a_message_that_is_gone_gets_an_answer() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        for event in [
            json!({"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "costUsd": null, "durationMs": 1,
                "error": null}),
            json!({"kind": "user", "text": "Write it"}),
            json!({"kind": "revert", "turn": 3, "files": 1}),
        ] {
            let event = serde_json::from_value(event).expect("an event");
            host.sessions["a"].does(event).expect("stored");
        }
        for (call_name, extra) in [
            ("rewindSession", json!({})),
            ("rewindSessionWithFiles", json!({"after": 3})),
        ] {
            let mut args = json!({"session": "a", "to": 4, "idempotencyKey": call_name});
            args.as_object_mut()
                .expect("args")
                .extend(extra.as_object().expect("more").clone());
            let refused = call(&mut host, call_name, args).await;
            let reason = refused["error"]["message"].as_str().expect("a reason");
            assert!(reason.contains("no longer part"), "{refused}");
        }
    });
}

#[test]
fn astop_waits_for_no_other_command_of_its_session() {
    let mut lanes = Lanes::default();
    let mut line_up = |name: &str| {
        let call = json!({"id": 1, "call": name, "args": {"session": "a"}});
        lanes.line_up(&serde_json::from_value(call).expect("a call"))
    };
    let _compact = line_up("compactSession");
    let mut message = line_up("sendSessionMessage");
    for stop in ["changeTask", "stopSessionSetup"] {
        assert!(line_up(stop).comes().now_or_never().is_some(), "{stop}");
    }
    assert!(message.comes().now_or_never().is_none());
}
