use serde_json::json;

use super::*;

#[test]
fn a_queue_entry_reads_gateways_session_and_its_inputs() {
    let queued: Vec<Queued> = serde_json::from_value(json!([{
        "session": session_json("cs_1", "c-1", "acme/site"),
        "inputs": [{"seq": 2, "kind": "stop", "text": null}, {"seq": 1, "kind": "start", "text": "Fix it."}],
    }]))
    .expect("queue");
    let entry = &queued[0];
    assert_eq!(entry.session.location.as_deref(), Some("local"));
    assert_eq!(entry.session.computer.as_ref().map(|c| c.id.as_str()), Some("c-1"));
    assert_eq!(entry.inputs[1].kind, InputKind::Start);
    assert_eq!(entry.inputs[1].text.as_deref(), Some("Fix it."));
    assert_eq!(entry.inputs[0].text, None);
}

#[test]
fn a_session_always_starts_the_same_thread_and_another_session_another() {
    let one = thread_request_id("cs_1");
    assert_eq!(one, thread_request_id("cs_1"));
    assert_ne!(one, thread_request_id("cs_2"));
    assert!(
        crate::creation_thread_id(&one).is_ok(),
        "a creation id the workbench takes"
    );
}

#[test]
fn a_confirmation_sends_only_what_it_has() {
    let started = Delivered {
        fencing_token: 7,
        seq: 1,
        thread_id: Some("t_1".into()),
        error: None,
    };
    assert_eq!(
        serde_json::to_value(&started).expect("body"),
        json!({"fencingToken": 7, "seq": 1, "threadId": "t_1"})
    );
}
