use nexus_protocol::turns::PromptKind;
use serde_json::{Value, json};

use super::*;
use crate::claude::Translator;
use crate::driver::Out;
use crate::store::{Store, test_record};

fn log(events: impl IntoIterator<Item = Value>) -> Store {
    let store = Store::in_memory().expect("store");
    store.insert_thread(&test_record("t", "s")).expect("session");
    for body in events {
        let event = serde_json::from_value(body).expect("a stored event");
        store.append("t", 1, &event).expect("append");
    }
    store
}

fn open(store: &Store) -> Vec<OpenPrompt> {
    read(&store.reader(), "t").expect("prompts")
}

/// A sub-agent's request, recorded from Claude Code 2.1.292: it stays open after the turn that started the sub-agent,
/// until its answer is logged.
#[test]
fn a_recorded_request_is_open_until_its_answer() {
    let mut translator = Translator::default();
    let events = include_str!("../tests/fixtures/claude-2.1.292-subagent-approval.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .flat_map(|line| translator.line(line))
        .filter_map(|out| match out {
            Out::Event(event) => serde_json::to_value(event).ok(),
            _ => None,
        });
    let store = log(events);
    let prompts = open(&store);
    let [prompt] = prompts.as_slice() else {
        panic!("one prompt: {prompts:?}");
    };
    assert_eq!(prompt.request_id, "a5d80804-db4c-4486-a5a1-790d43976a63");
    assert_eq!(prompt.kind, PromptKind::Approval);
    assert!(
        !prompt.summary.is_empty() && !prompt.summary.contains('\n'),
        "{prompt:?}"
    );
    let resolved = json!({"kind": "approvalResolved", "requestId": prompt.request_id, "decision": "allow",
        "message": null});
    store
        .append("t", 2, &serde_json::from_value(resolved).expect("the answer"))
        .expect("append");
    assert_eq!(open(&store), []);
}

#[test]
fn an_incomplete_review_cannot_offer_an_always_rule() {
    use nexus_protocol::turns::Decision;

    let prompts = open(&log([json!({
        "kind":"approval","requestId":"r","tool":"Bash","input":null,
        "feature":crate::event::REVIEW_FULL_APPROVAL_FEATURE,
        "suggestions":[{"type":"addRules","label":"Always allow","raw":{
            "type":"addRules","destination":"localSettings","behavior":"allow","rules":[{"toolName":"Bash"}]
        }}]
    })]));
    let [prompt] = prompts.as_slice() else {
        panic!("one prompt: {prompts:?}");
    };
    assert_eq!(prompt.options.len(), 1);
    assert_eq!(prompt.options[0].decision, Decision::Deny);
}
