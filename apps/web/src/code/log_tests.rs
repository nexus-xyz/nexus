use nexus_protocol::turns::PromptOption;
use serde_json::json;

use super::*;

fn events(events: &[Value]) -> Vec<StoredEvent> {
    events
        .iter()
        .enumerate()
        .map(|(ix, event)| {
            let stored = json!({"seq": ix + 1, "at": format!("2026-12-21T07:00:{ix:02}Z"), "event": event});
            serde_json::from_value(stored).expect("a stored event")
        })
        .collect()
}

fn approval(id: &str) -> Value {
    json!({"kind": "approval", "requestId": id, "tool": "Bash", "input": {"command": "npm test"}, "suggestions": []})
}

fn prompt(id: &str, kind: PromptKind, takes: &[Decision]) -> OpenPrompt {
    let option = |decision: &Decision| PromptOption {
        decision: decision.clone(),
        label: String::new(),
        rule: None,
    };
    OpenPrompt {
        request_id: id.into(),
        kind,
        summary: format!("Asks {id}"),
        options: takes.iter().map(option).collect(),
        feature: None,
        questions: Vec::new(),
    }
}

#[test]
fn a_step_that_cannot_show_says_so_in_its_place() {
    let log = Log::read(
        &events(&[
            json!({"kind": "text", "id": "m_1", "text": "Before"}),
            json!({"kind": "omitted", "bytes": 2048, "reason": "It is too large to send."}),
            json!({"kind": "aKindFromLater", "x": 1}),
            json!({"kind": "text", "id": "m_2", "text": "After"}),
        ]),
        None,
    );
    let lines: Vec<String> = log.lines().into_iter().map(|line| line.text.to_string()).collect();
    assert_eq!((lines.len(), lines[0].as_str()), (4, "Before"), "{lines:?}");
    assert!(lines[1].starts_with("Nexus left out this step"), "{lines:?}");
    assert!(lines[2].starts_with("This version of Nexus cannot show"), "{lines:?}");
    assert_eq!(log.starts, [1, 2, 3, 4]);
}

#[test]
fn the_servers_list_says_which_prompts_are_open() {
    let log = Log::read(&events(&[approval("rq_1"), approval("rq_2")]), None);
    let asks = Asks::of(&log.blocks, &[prompt("rq_2", PromptKind::Approval, &[Decision::Allow])]);
    let [Block::Approval { request_id, input, .. }] = &asks.blocks[..] else {
        panic!("one prompt is open");
    };
    assert_eq!(request_id, "rq_2");
    assert_eq!(input["command"], "npm test", "it shows what its event says");
}

#[test]
fn a_prompt_offers_only_what_the_agent_takes() {
    let takes = [Decision::Allow, Decision::AllowAlways, Decision::Deny];
    let log = Log::read(&events(&[approval("rq_1")]), None);
    let asks = Asks::of(&log.blocks, &[prompt("rq_1", PromptKind::Approval, &takes)]);
    let expected = Choices {
        allow: true,
        session: false,
        deny: true,
    };
    assert_eq!(asks.choices("rq_1"), expected);
    let unknown = asks.choices("rq_9");
    assert!(!unknown.allow && !unknown.session && !unknown.deny);
}

#[test]
fn a_prompt_for_another_kind_of_app_does_not_show() {
    let asks = Asks::of(&[], &[prompt("rq_1", PromptKind::Ui, &[Decision::Deny])]);
    assert!(asks.blocks.is_empty());
}

#[test]
fn a_prompt_with_no_event_shows_its_one_line() {
    let takes = [Decision::Allow, Decision::AllowSession, Decision::Deny];
    let asks = Asks::of(&[], &[prompt("rq_1", PromptKind::Approval, &takes)]);
    let [
        Block::Approval {
            tool,
            summary,
            input,
            description,
            ..
        },
    ] = &asks.blocks[..]
    else {
        panic!("the prompt shows");
    };
    assert_eq!(summary, "Asks rq_1");
    assert_eq!(
        description.as_deref(),
        Some("Nexus has not loaded the full request. If it does not load, open this session in Desktop to review it.")
    );
    assert_eq!(
        asks.choices("rq_1"),
        Choices {
            allow: false,
            session: false,
            deny: true
        }
    );
    assert_eq!(
        nexus_desktop_transcript::prompts::words::payload(None, tool, input),
        "Asks rq_1",
        "in words, not as JSON"
    );
}

#[test]
fn the_turn_that_runs_begins_after_the_last_one_that_ended() {
    let mut log = vec![
        json!({"kind": "turnStart", "turnId": "tu_1"}),
        json!({"kind": "text", "id": "m_1", "text": "Done."}),
        json!({"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "durationMs": 10}),
    ];
    let ended = Log::read(&events(&log), None);
    assert_eq!(ended.after_last_turn(), ended.blocks.len());
    log.push(json!({"kind": "turnStart", "turnId": "tu_2"}));
    log.push(json!({"kind": "text", "id": "m_2", "text": "Again."}));
    let runs = Log::read(&events(&log), None);
    let first = &runs.blocks[runs.after_last_turn()];
    assert!(matches!(first, Block::Text(text) if text == "Again."), "{first:?}");
}

#[test]
fn answered_and_pending_approval_rows_keep_compact_shell_summaries() {
    for (agent, context) in [
        (SessionAgent::Codex, json!({"cwd":"/fixtures","environmentId":"local"})),
        (SessionAgent::Claude, json!({"run_in_background":true})),
    ] {
        let mut input = context;
        input["command"] = json!("make check");
        let request = json!({"kind":"approval","requestId":"fixture","tool":"Bash","input":input,"suggestions":[]});
        let answer = json!({"kind":"approvalResolved","requestId":"fixture","decision":"allow"});
        for accepted in [false, true] {
            let mut rows = vec![request.clone()];
            if accepted {
                rows.push(answer.clone());
            }
            let log = Log::read(&events(&rows), Some(agent));
            assert!(
                matches!(&log.blocks[..], [Block::Approval {summary,answer,..}]
                if summary == "make check" && answer.is_some() == accepted),
                "{agent:?}, accepted={accepted}"
            );
        }
    }
}

#[test]
fn collapsed_browser_approval_keeps_the_prompt_summary_without_an_event() {
    let asks = Asks::of(&[], &[prompt("rq_1", PromptKind::Approval, &[Decision::Allow])]);
    let [
        Block::Approval {
            tool, input, summary, ..
        },
    ] = &asks.blocks[..]
    else {
        panic!("the prompt shows");
    };
    assert_eq!(
        collapsed_approval_summary(SessionAgent::Claude, tool, input, summary),
        "Asks rq_1"
    );
}
