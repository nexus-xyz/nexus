//! A message from another session never stands in the composer's queue: only the person's own messages wait there.

use nexus_workbench::event::{InboxRelation, Sender, SessionAgent, WbEvent};

use super::{Block, Transcript};

fn sent(id: i64) -> WbEvent {
    WbEvent::InboxSent {
        inbox_id: id,
        from: sender(),
        relation: InboxRelation::Peer,
        text: "Keep the anchors".into(),
        at: 1_000 + id,
        agent: Some(SessionAgent::Codex),
    }
}

fn sender() -> Sender {
    Sender::Session {
        thread_id: "t_ci".into(),
        title: "Fix CI".into(),
    }
}

fn person(text: &str) -> WbEvent {
    WbEvent::User {
        text: text.into(),
        images: Vec::new(),
        from: None,
        inbox_ids: vec![],
    }
}

fn read(events: Vec<WbEvent>) -> Transcript {
    let numbered = (1..)
        .zip(events)
        .map(|(seq, event)| (seq, seq, event))
        .collect::<Vec<_>>();
    Transcript::of(numbered)
}

#[test]
fn a_message_that_waits_for_the_agent_is_not_the_persons_queue() {
    let transcript = read(vec![person("go"), WbEvent::TurnStart { turn_id: "t".into() }, sent(1)]);
    assert!(transcript.queue.waiting.is_empty());
}

#[test]
fn an_inbox_row_never_waits_on_the_composer() {
    // Steered into the running turn, its carrying row is never one of the person's sent or queued rows.
    let carrier = WbEvent::User {
        text: "<inbox frame>".into(),
        images: Vec::new(),
        from: Some(sender()),
        inbox_ids: vec![1],
    };
    let turn = WbEvent::TurnStart { turn_id: "t".into() };
    let transcript = read(vec![person("go"), turn, sent(1), carrier]);
    assert!(transcript.queue.sending.iter().all(|message| message.seq != 4));
    assert!(transcript.queue.waiting.is_empty());
    let queued = |block: &Block| matches!(block, Block::Queued { .. });
    assert!(!transcript.blocks.iter().any(queued));
}
