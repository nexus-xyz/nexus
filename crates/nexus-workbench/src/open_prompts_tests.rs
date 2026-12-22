use serde_json::json;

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

fn decisions(prompt: &OpenPrompt) -> Vec<Decision> {
    prompt.options.iter().map(|option| option.decision.clone()).collect()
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
fn a_prompt_offers_only_the_answers_the_agent_takes() {
    let ask = |id: &str, tool: &str, input: Value, suggestions: Value| {
        json!({"kind": "approval", "requestId": id, "toolUseId": null, "tool": tool, "input": input,
            "description": null, "suggestions": suggestions})
    };
    let store = log([
        ask("a", "Bash", json!({"command": "npm\n  test"}), json!([])),
        ask(
            "b",
            "Edit",
            json!({"file_path": "src/a.rs"}),
            json!([{"type": "acceptForSession", "label": "Allow all edits", "raw": "acceptForSession"}]),
        ),
        ask(
            "c",
            "AskUserQuestion",
            json!({"questions": [{"question": "Which one?"}]}),
            json!([]),
        ),
        ask(
            "d",
            "WebFetch",
            json!({"url": "https://example.com"}),
            json!([{"type": "addRules", "label": "Always", "raw": {"type": "addRules", "destination": "localSettings",
                "behavior": "allow"}}]),
        ),
    ]);
    let prompts = open(&store);
    let summaries: Vec<_> = prompts.iter().map(|prompt| prompt.summary.as_str()).collect();
    assert_eq!(summaries, ["Run `npm test`", "Edit src/a.rs", "Which one?", "WebFetch"]);
    let once = vec![Decision::Allow, Decision::Deny];
    assert_eq!(decisions(&prompts[0]), once);
    assert_eq!(
        decisions(&prompts[1]),
        [Decision::Allow, Decision::AllowSession, Decision::Deny]
    );
    assert_eq!(
        (prompts[2].kind.clone(), decisions(&prompts[2])),
        (PromptKind::Question, once.clone())
    );
    assert_eq!(
        decisions(&prompts[3]),
        once,
        "a rule saved past the session is not a session answer"
    );
}
