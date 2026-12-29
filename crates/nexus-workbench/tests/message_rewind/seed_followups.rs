//! The saved transcript after an edit reaches the agent once: with a follow-up, across an agent switch, and after a
//! revert, all before the agent's first answer.
use super::seed::{cleanup, switch, wait_turn};
use super::*;

/// ACP keeps a follow-up as a turn of its own (`a_follow_up_sent_before_refusal_carries_the_pending_seed`). Claude Code
/// takes it into the running turn.
#[tokio::test]
async fn a_follow_up_into_the_seeded_turn_does_not_repeat_the_saved_text() {
    let s = setup("seed-steer", Default::default());
    let session = root(
        &s,
        NewThread {
            agent: SessionAgent::Codex,
            orchestration: false,
            ..new_root(&s.project, KEPT)
        },
    )
    .await;
    let id = session.id;
    switch(&s, &id, SessionAgent::Codex, SessionAgent::Claude).await;
    let input = s.root.join("fixture-input");
    {
        let mut env = s.host.extra.lock().expect("fixture environment");
        env.insert("FAKE_CLAUDE_SLOW_MS".into(), "1500".into());
        env.insert("FAKE_AGENT_INPUT_RECORD".into(), input.to_string_lossy().into_owned());
    }
    s.workbench
        .send(&id, "slow mute: use the edited message")
        .await
        .expect("send the seeded prompt");
    until("Claude reads the seeded prompt", || {
        std::fs::read_to_string(&input).is_ok_and(|text| text.contains(KEPT))
    })
    .await;
    s.workbench
        .send(&id, FOLLOW_UP)
        .await
        .expect("send a follow-up before the first answer");
    // Claude Code answers a follow-up that joins its turn with "Heard mid-turn"; one of its own is the last input.
    let received = |events: &[StoredEvent]| {
        let heard = events.iter().find_map(|stored| match &stored.event {
            WbEvent::Text { text, .. } => text.strip_prefix("Heard mid-turn: ").map(str::to_owned),
            _ => None,
        });
        heard.or_else(|| {
            std::fs::read_to_string(&input)
                .ok()
                .filter(|text| text.ends_with(FOLLOW_UP))
        })
    };
    let events = wait_for(&s.workbench, &id, |events| received(events).is_some()).await;
    assert_eq!(received(&events).as_deref(), Some(FOLLOW_UP));
    cleanup(s).await;
}

const CODEX_WORK: &str = "Codex worked on this.";

fn stored(s: &Setup, id: &str) -> nexus_workbench::store::ThreadRecord {
    Store::open(&s.root.join("workbench.sqlite3"))
        .expect("open the fixture store")
        .thread(id)
        .expect("read the fixture session")
        .expect("fixture session exists")
}

#[tokio::test]
async fn a_switch_while_the_way_back_is_unanswered_keeps_it() {
    let s = setup("pending-way-back", Default::default());
    let session = root(
        &s,
        NewThread {
            orchestration: false,
            ..new_root(&s.project, KEPT)
        },
    )
    .await;
    let id = session.id;
    let claude = stored(&s, &id).native_id;
    switch(&s, &id, SessionAgent::Claude, SessionAgent::Codex).await;
    s.workbench.send(&id, CODEX_WORK).await.expect("send to Codex");
    wait_turn(&s, &id, 2, TurnStatus::Completed).await;
    switch(&s, &id, SessionAgent::Codex, SessionAgent::Claude).await;
    assert_eq!(stored(&s, &id).fork_from.as_deref(), Some(claude.as_str()));
    std::fs::write(s.host.memory.join("refuse-next-prompt"), "").expect("prepare the fixture refusal");
    s.workbench
        .send(&id, REPLACEMENT)
        .await
        .expect("send the first message back");
    wait_turn(&s, &id, 3, TurnStatus::Interrupted).await;

    switch(&s, &id, SessionAgent::Claude, SessionAgent::Codex).await;
    switch(&s, &id, SessionAgent::Codex, SessionAgent::Claude).await;
    let record = stored(&s, &id);
    assert_eq!(record.fork_from.as_deref(), Some(claude.as_str()));
    let seed = record.seed.expect("the catch-up for the way back");
    assert!(seed.contains(CODEX_WORK), "{seed}");
    assert!(!seed.contains(KEPT), "{seed}");

    let launch = s.root.join("launch.json");
    {
        let mut env = s.host.extra.lock().expect("fixture environment");
        env.insert("FAKE_LAUNCH_RECORD".into(), launch.to_string_lossy().into_owned());
        env.insert(
            "FAKE_AGENT_INPUT_RECORD".into(),
            s.root.join("fixture-input").to_string_lossy().into_owned(),
        );
    }
    s.workbench.send(&id, FOLLOW_UP).await.expect("go back to Claude");
    wait_turn(&s, &id, 4, TurnStatus::Completed).await;
    let launched: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(launch).expect("recorded launch")).expect("launch record");
    let args: Vec<&str> = launched["args"]
        .as_array()
        .expect("launch arguments")
        .iter()
        .filter_map(|arg| arg.as_str())
        .collect();
    let resumed = args.windows(2).any(|pair| pair == ["--resume", claude.as_str()]);
    assert!(resumed && args.contains(&"--fork-session"), "{args:?}");
    let prompt = std::fs::read_to_string(s.root.join("fixture-input")).expect("recorded Claude prompt");
    assert!(prompt.contains(CODEX_WORK), "{prompt}");
    assert!(prompt.lines().any(|line| line == FOLLOW_UP), "{prompt}");
    cleanup(s).await;
}

const THIRD: &str = "Add a third message.";

#[tokio::test]
async fn a_revert_before_the_first_answer_leaves_reverted_turns_out_of_the_saved_text() {
    let (s, id, _) = acp_edit_fixture_in(true).await;
    s.workbench.send(&id, THIRD).await.expect("send the third message");
    let events = wait_turn(&s, &id, 3, TurnStatus::Completed).await;
    let first_turn = events
        .iter()
        .find(|stored| matches!(stored.event, WbEvent::TurnEnd { .. }))
        .expect("the first turn")
        .seq;
    let third = events
        .iter()
        .find(|stored| matches!(&stored.event, WbEvent::User { text, .. } if text == THIRD))
        .expect("the third message")
        .seq;
    until("idle before editing", || {
        thread(&s.workbench, &id).status == ThreadStatus::Idle
    })
    .await;
    s.workbench
        .rewind_message(&id, third)
        .await
        .expect("edit the third message");
    std::fs::write(s.host.memory.join("prompt-action"), "refuse").expect("set the fixture prompt action");
    s.workbench
        .send(&id, REPLACEMENT)
        .await
        .expect("send the edited message");
    wait_turn(&s, &id, 4, TurnStatus::Error).await;

    s.workbench
        .revert_to_turn(&id, first_turn)
        .await
        .expect("revert to the first turn");
    s.workbench.send(&id, FOLLOW_UP).await.expect("go on after the revert");
    wait_turn(&s, &id, 5, TurnStatus::Completed).await;
    let history = acp_history(&s);
    let (_, text) = history.last().expect("the prompt after the revert");
    assert!(text.contains(KEPT), "{text}");
    assert!(text.lines().any(|line| line == FOLLOW_UP), "{text}");
    assert!(!text.contains(REMOVED), "{text}");
    cleanup(s).await;
}
