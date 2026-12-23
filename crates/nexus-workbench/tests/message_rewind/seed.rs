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

async fn wait_turn(s: &Setup, id: &str, count: usize, status: TurnStatus) -> Vec<StoredEvent> {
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

async fn cleanup(s: Setup) {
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
