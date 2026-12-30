use super::*;
use nexus_workbench::ThreadPatch;
use nexus_workbench::event::{NoticeKind, Resumed};

async fn edited(opening: Option<&str>, prompt: Option<&str>) -> (Setup, String) {
    let (s, id, selected) = acp_edit_fixture().await;
    s.workbench
        .rewind_message(&id, selected)
        .await
        .expect("edit the message");
    if let Some(action) = opening {
        s.workbench
            .update(
                &id,
                ThreadPatch {
                    permission_mode: Some(PermissionMode::Plan),
                    ..Default::default()
                },
            )
            .expect("open in Plan so the fixture waits for a mode response");
        std::fs::write(s.host.memory.join("opening-action"), action).expect("set the fixture opening action");
    }
    if let Some(action) = prompt {
        std::fs::write(s.host.memory.join("prompt-action"), action).expect("set the fixture prompt action");
    }
    s.workbench
        .send(&id, REPLACEMENT)
        .await
        .expect("send the edited message");
    (s, id)
}

async fn stopped(s: &Setup, id: &str) {
    s.workbench.stop(id).expect("stop the replacement process");
    until_stopped(&s.workbench, id).await;
}

pub(super) async fn wait_turn(s: &Setup, id: &str, count: usize, status: TurnStatus) -> Vec<StoredEvent> {
    let events = wait_for(&s.workbench, id, |events| turn_ends(events).len() == count).await;
    assert_eq!(turn_ends(&events).last(), Some(&status), "{events:?}");
    events
}

fn assert_seeded_prompt(s: &Setup, next: &str) {
    let history = acp_history(s);
    let (replacement, text) = history.last().expect("last prompt");
    assert_ne!(replacement, &history[0].0, "resumed the removed conversation");
    assert!(text.contains("Continue from the saved transcript"), "{text}");
    assert!(text.contains(KEPT), "{text}");
    assert!(!text.contains(REMOVED), "{text}");
    assert!(text.lines().any(|line| line == next), "{text}");
}

async fn continue_edit(s: &Setup, id: &str, next_turn: usize) {
    s.workbench.send(id, FOLLOW_UP).await.expect("continue the edit");
    wait_turn(s, id, next_turn, TurnStatus::Completed).await;
}

pub(super) async fn cleanup(s: Setup) {
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn stop_during_opening_keeps_the_saved_text_for_the_next_prompt() {
    let (s, id) = edited(Some("hold"), None).await;
    until("the agent holds the opening mode", || {
        s.host.memory.join("opening-held").exists()
    })
    .await;
    assert_eq!(acp_history(&s).len(), 2);
    stopped(&s, &id).await;
    continue_edit(&s, &id, 4).await;
    assert_seeded_prompt(&s, FOLLOW_UP);
    cleanup(s).await;
}

#[tokio::test]
async fn crash_during_opening_keeps_the_saved_text_for_automatic_resume() {
    let (s, id) = edited(Some("crash"), None).await;
    let events = wait_turn(&s, &id, 4, TurnStatus::Completed).await;
    assert!(
        events
            .iter()
            .any(|stored| { stored.event.notice_kind() == Some(NoticeKind::Resumed { after: Resumed::Crash }) })
    );
    assert_eq!(acp_history(&s).len(), 3);
    assert_seeded_prompt(&s, nexus_workbench::CONTINUE);
    cleanup(s).await;
}

async fn release_prompt(s: &Setup, id: &str) -> bool {
    until("the agent holds the first prompt", || {
        s.host.memory.join("prompt-held").exists()
    })
    .await;
    let pending = Store::open(&s.root.join("workbench.sqlite3"))
        .expect("open the fixture store")
        .thread(id)
        .expect("read the fixture session")
        .expect("fixture session exists")
        .seed
        .is_some();
    std::fs::write(s.host.memory.join("release-prompt"), "").expect("release the fixture prompt");
    pending
}

#[tokio::test]
async fn a_completed_turn_retires_the_seed_even_without_streamed_output() {
    let (s, id) = edited(None, Some("complete")).await;
    let pending = release_prompt(&s, &id).await;
    wait_turn(&s, &id, 3, TurnStatus::Completed).await;
    stopped(&s, &id).await;
    continue_edit(&s, &id, 4).await;
    let history = acp_history(&s);
    assert_eq!(history[3], (history[2].0.clone(), FOLLOW_UP.into()));
    assert!(pending, "the seed disappeared before the agent answered");
    cleanup(s).await;
}

#[tokio::test]
async fn first_output_retires_the_seed_before_a_stop() {
    let (s, id) = edited(None, Some("stream")).await;
    let pending = release_prompt(&s, &id).await;
    wait_for(&s.workbench, &id, |events| {
        events.iter().any(|stored| {
            matches!(&stored.event, WbEvent::Text { text, .. }
            if text == "The fixture started replying.")
        })
    })
    .await;
    let events = s.workbench.events(&id, 0).expect("events");
    assert_eq!(
        turn_ends(&events).len(),
        2,
        "the replacement turn should still be running"
    );
    stopped(&s, &id).await;
    continue_edit(&s, &id, 4).await;
    let history = acp_history(&s);
    assert_eq!(history[3], (history[2].0.clone(), FOLLOW_UP.into()));
    assert!(pending, "the seed disappeared before the agent answered");
    cleanup(s).await;
}

#[tokio::test]
async fn a_refused_prompt_keeps_the_seed_in_the_running_process() {
    let (s, id) = edited(None, Some("refuse")).await;
    wait_turn(&s, &id, 3, TurnStatus::Error).await;
    assert!(s.workbench.is_live(&id));
    continue_edit(&s, &id, 4).await;
    assert_seeded_prompt(&s, FOLLOW_UP);
    let history = acp_history(&s);
    assert_eq!(history[2].0, history[3].0);
    assert!(!s.host.memory.join("loads").exists());
    cleanup(s).await;
}

const QUEUED: &str = "Use this follow-up instead.";

async fn assert_promoted_message(s: Setup, id: &str) {
    assert_seeded_prompt(&s, QUEUED);
    let replacement = acp_history(&s).last().expect("the promoted prompt").0.clone();
    stopped(&s, id).await;
    let turns = turn_ends(&s.workbench.events(id, 0).expect("events after stop")).len();
    continue_edit(&s, id, turns + 1).await;
    assert_eq!(acp_history(&s).last(), Some(&(replacement, FOLLOW_UP.into())));
    cleanup(s).await;
}

/// A failed or stopped turn keeps the follow-up until the person goes on (`kept_line`): press Send now on it.
async fn send_kept_now(s: &Setup, id: &str) {
    let events = wait_for(&s.workbench, id, |events| {
        events
            .iter()
            .any(|stored| matches!(stored.event, WbEvent::QueueNoticeHold { held: true, .. }))
    })
    .await;
    let queued = events
        .iter()
        .find(|stored| matches!(&stored.event, WbEvent::User { text, .. } if text == QUEUED))
        .expect("the follow-up")
        .seq;
    assert!(
        events
            .iter()
            .any(|stored| matches!(stored.event, WbEvent::QueueNoticeHold { seq, held: true } if seq == queued)),
        "{events:?}"
    );
    s.workbench
        .queue_steer(id, queued)
        .expect("send the kept follow-up now");
}

#[tokio::test]
async fn a_follow_up_sent_before_refusal_carries_the_pending_seed() {
    let (s, id) = edited(None, Some("refuse-held")).await;
    until("the agent holds the first prompt", || {
        s.host.memory.join("prompt-held").exists()
    })
    .await;
    s.workbench
        .send(&id, QUEUED)
        .await
        .expect("send the steer before refusal");
    std::fs::write(s.host.memory.join("release-prompt"), "").expect("release the refusal");
    send_kept_now(&s, &id).await;
    let events = wait_turn(&s, &id, 4, TurnStatus::Completed).await;
    assert_eq!(turn_ends(&events)[2], TurnStatus::Error);
    assert_promoted_message(s, &id).await;
}

#[tokio::test]
async fn a_follow_up_sent_before_an_opening_interrupt_carries_the_pending_seed() {
    let (s, id) = edited(Some("interrupt"), None).await;
    until("the agent holds the opening mode", || {
        s.host.memory.join("opening-held").exists()
    })
    .await;
    s.workbench
        .send(&id, QUEUED)
        .await
        .expect("send the steer before interrupt");
    s.workbench.interrupt(&id).expect("interrupt the first prompt");
    send_kept_now(&s, &id).await;
    wait_for(&s.workbench, &id, |events| {
        let turns = turn_ends(events);
        turns.len() > 2 && turns.last() == Some(&TurnStatus::Completed)
    })
    .await;
    assert_eq!(acp_history(&s).len(), 3, "only the promoted prompt should run");
    assert_promoted_message(s, &id).await;
}

pub(super) async fn switch(s: &Setup, id: &str, from: SessionAgent, to: SessionAgent) {
    s.workbench
        .switch_agent(
            id,
            nexus_workbench::agent_switch::AgentSwitch {
                expected_agent: from,
                agent: to,
                model: None,
                effort: None,
                via: Via::Nexus,
                account: None,
                fast: false,
            },
        )
        .await
        .expect("switch the fixture agent");
}

async fn pending_claude_seed() -> (Setup, String) {
    let s = setup("pending-claude-seed", Default::default());
    let session = root(
        &s,
        NewThread {
            agent: SessionAgent::Codex,
            orchestration: false,
            ..new_root(&s.project, KEPT)
        },
    )
    .await;
    switch(&s, &session.id, SessionAgent::Codex, SessionAgent::Claude).await;
    std::fs::write(s.host.memory.join("refuse-next-prompt"), "").expect("prepare the fixture refusal");
    {
        let mut env = s.host.extra.lock().expect("fixture environment");
        env.insert("FAKE_CLAUDE_EMPTY_SESSION".into(), "1".into());
        env.insert(
            "FAKE_AGENT_INPUT_RECORD".into(),
            s.root.join("fixture-input").to_string_lossy().into_owned(),
        );
    }
    s.workbench
        .send(&session.id, REPLACEMENT)
        .await
        .expect("send the handoff");
    wait_turn(&s, &session.id, 2, TurnStatus::Interrupted).await;
    (s, session.id)
}

fn claude_prompt(s: &Setup) -> String {
    std::fs::read_to_string(s.root.join("fixture-input")).expect("recorded Claude prompt")
}

async fn assert_claude_handoff(s: &Setup, id: &str, count: usize) {
    s.workbench
        .send(id, FOLLOW_UP)
        .await
        .expect("send the continuation prompt");
    wait_turn(s, id, count, TurnStatus::Completed).await;
    let text = claude_prompt(s);
    assert!(text.contains(KEPT), "{text}");
    assert!(text.lines().any(|line| line == FOLLOW_UP), "{text}");
}

#[tokio::test]
async fn a_fork_copies_the_saved_text_while_the_source_seed_is_pending() {
    let (s, id) = pending_claude_seed().await;
    stopped(&s, &id).await;
    let latest = s
        .workbench
        .events(&id, 0)
        .expect("source events")
        .into_iter()
        .rfind(|stored| matches!(stored.event, WbEvent::TurnEnd { .. }))
        .expect("source turn")
        .seq;
    s.workbench
        .changes(&id, Some(latest))
        .await
        .expect("wait for the last checkpoint");
    let fork = s
        .workbench
        .fork_thread(&id, None)
        .await
        .expect("fork the fixture session");
    let prior = turn_ends(&s.workbench.events(&fork.id, 0).expect("copied events")).len();
    assert_claude_handoff(&s, &fork.id, prior + 1).await;
    cleanup(s).await;
}

#[tokio::test]
async fn a_side_chat_copies_the_saved_text_while_the_source_seed_is_pending() {
    let (s, id) = pending_claude_seed().await;
    let side = s.workbench.side_chat(&id).await.expect("open a side chat");
    let prior = turn_ends(&s.workbench.events(&side.id, 0).expect("copied events")).len();
    assert_claude_handoff(&s, &side.id, prior + 1).await;
    cleanup(s).await;
}

#[tokio::test]
async fn switching_away_and_back_carries_context_if_the_agent_never_answered() {
    let (s, id) = pending_claude_seed().await;
    switch(&s, &id, SessionAgent::Claude, SessionAgent::Codex).await;
    switch(&s, &id, SessionAgent::Codex, SessionAgent::Claude).await;
    assert_claude_handoff(&s, &id, 3).await;
    cleanup(s).await;
}

#[tokio::test]
async fn a_discovered_command_does_not_use_the_pending_seed() {
    let (s, id) = pending_claude_seed().await;
    until("the agent is idle for its command", || {
        thread(&s.workbench, &id).status == ThreadStatus::Idle
    })
    .await;
    s.workbench
        .send(&id, "/review the parser")
        .await
        .expect("run the discovered command");
    wait_turn(&s, &id, 3, TurnStatus::Completed).await;
    assert_eq!(claude_prompt(&s), "/review the parser");
    assert_claude_handoff(&s, &id, 4).await;
    cleanup(s).await;
}

#[tokio::test]
async fn a_nexus_notice_does_not_use_the_pending_seed() {
    let (s, id) = edited(None, Some("refuse")).await;
    wait_turn(&s, &id, 3, TurnStatus::Error).await;
    let notice = "This is a Nexus notice.";
    s.workbench.steer_notice(&id, notice).expect("send a notice");
    wait_turn(&s, &id, 4, TurnStatus::Completed).await;
    assert_eq!(acp_history(&s).last().expect("recorded notice").1, notice);
    continue_edit(&s, &id, 5).await;
    assert_seeded_prompt(&s, FOLLOW_UP);
    cleanup(s).await;
}
