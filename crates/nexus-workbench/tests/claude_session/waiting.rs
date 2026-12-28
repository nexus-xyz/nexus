//! The messages that wait: when they stay, and what lets them go. The rule is the table in `src/kept_line.rs`.

use super::*;
use nexus_workbench::queued_delivery::Queue;

/// The words of the messages that wait, as an app that reads the log shows them, the next one first.
fn waiting(events: &[StoredEvent]) -> Vec<String> {
    let rows: Vec<_> = events.iter().map(|e| (e.seq, e.at, e.event.clone())).collect();
    Queue::of(&rows).waiting.into_iter().map(|(_, text)| text).collect()
}

/// The person's messages the agent read, in the order it read them.
pub(super) fn read(events: &[StoredEvent]) -> Vec<String> {
    let words = |seq: i64| {
        events.iter().find_map(|e| match &e.event {
            WbEvent::User { text, .. } if e.seq == seq => Some(text.clone()),
            _ => None,
        })
    };
    let seqs = events.iter().filter_map(|e| match e.event {
        WbEvent::Read { seq } => Some(seq),
        _ => None,
    });
    seqs.filter_map(words).collect()
}

pub(super) fn turn_starts(events: &[StoredEvent]) -> usize {
    let starts = events.iter().filter(|e| matches!(e.event, WbEvent::TurnStart { .. }));
    starts.count()
}

/// What waits shows as waiting, and no notice asks the person to send anything again.
pub(super) fn assert_waits(events: &[StoredEvent], words: &[&str]) {
    assert_eq!(waiting(events), words);
    let asks = |text: &String| text.contains("before it read") || text.contains("Send it again");
    assert!(!notices(events).iter().any(asks), "{:?}", notices(events));
}

/// A session with two messages behind a turn that Stop just ended.
async fn stopped_with_two(name: &str) -> (Setup, String, Vec<i64>) {
    let s = setup_with_interrupt_grace(name, QUEUE_INTERRUPT_GRACE);
    let (id, seqs) = busy_with_queue(&s, &["first recall", "second recall"]).await;
    s.workbench.interrupt(&id).expect("stop");
    wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 1).await;
    until_idle(&s.workbench, &id).await;
    (s, id, seqs)
}

pub(super) async fn end(s: Setup) {
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn a_stop_keeps_every_waiting_message_and_starts_nothing() {
    let (s, id, _) = stopped_with_two("wait-stop").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let events = s.workbench.events(&id, 0).expect("events");
    assert_eq!(turn_starts(&events), 1, "nothing goes by itself");
    assert_waits(&events, &["first recall", "second recall"]);
    assert!(s.workbench.is_live(&id), "a Stop keeps the agent");
    assert!(s.workbench.halt(&id).expect("halt").is_some(), "the Stop still holds");
    end(s).await;
}

#[tokio::test]
async fn a_new_message_goes_first_and_the_waiting_ones_follow_it() {
    let (s, id, _) = stopped_with_two("wait-new-message").await;
    s.workbench.send(&id, "new recall").await.expect("send");
    let events = wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 4).await;
    assert_eq!(read(&events)[1..], ["new recall", "first recall", "second recall"]);
    assert_waits(&events, &[]);
    assert_eq!(s.workbench.halt(&id).expect("halt"), None);
    assert_turns_nest(&events);
    end(s).await;
}

/// Resume is Send now on the first message that waits.
#[tokio::test]
async fn send_now_goes_first_and_the_others_follow_it() {
    let (s, id, seqs) = stopped_with_two("wait-send-now").await;
    s.workbench.queue_steer(&id, seqs[1]).expect("send now");
    let events = wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 3).await;
    assert_eq!(read(&events)[1..], ["second recall", "first recall"]);
    assert_waits(&events, &[]);
    assert_turns_nest(&events);
    end(s).await;
}

#[tokio::test]
async fn a_waiting_message_is_edited_moved_and_removed_without_starting_anything() {
    let (s, id, seqs) = stopped_with_two("wait-change").await;
    s.workbench.queue_hold(&id, seqs[0], true).expect("open the edit");
    s.workbench.queue_hold(&id, seqs[0], false).expect("cancel the edit");
    s.workbench
        .queue_edit(&id, seqs[0], "first rewritten recall")
        .expect("edit");
    s.workbench.queue_move(&id, seqs[1], Some(seqs[0])).expect("move");
    let events = s.workbench.events(&id, 0).expect("events");
    assert_waits(&events, &["second recall", "first rewritten recall"]);
    s.workbench.queue_cancel(&id, seqs[1]).expect("remove");
    let events = s.workbench.events(&id, 0).expect("events");
    assert_waits(&events, &["first rewritten recall"]);
    assert_eq!(turn_starts(&events), 1);

    s.workbench.queue_steer(&id, seqs[0]).expect("resume");
    let events = wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 2).await;
    let said = texts(&events);
    assert!(
        said.last()
            .is_some_and(|text| text.ends_with("Heard: first rewritten recall")),
        "{said:?}"
    );
    end(s).await;
}

/// The message after a failed turn would fail the same way, or go on from work that is not there.
#[tokio::test]
async fn a_failed_turn_keeps_what_waits_behind_it() {
    let s = setup("wait-failed");
    let (id, _) = start_with_queue(&s, "relay", &["hitlimit now", "then recall"]).await;
    finish_relay_turn(&s);
    let events = wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 2).await;
    assert_eq!(turn_ends(&events), [TurnStatus::Completed, TurnStatus::Error]);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let events = s.workbench.events(&id, 0).expect("events");
    assert_eq!(turn_starts(&events), 2);
    assert_waits(&events, &["then recall"]);
    s.workbench.send(&id, "go on recall").await.expect("send");
    let events = wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 4).await;
    assert_eq!(read(&events)[2..], ["go on recall", "then recall"]);
    end(s).await;
}

/// The plan's limit stops the turn: what waits stays, and follows the Continue at the reset.
#[tokio::test]
async fn at_a_usage_limit_the_waiting_messages_follow_the_continue_at_the_reset() {
    let s = setup("wait-limit");
    let mut thread_at = new_thread(&s.project, "relay");
    thread_at.via = Via::Subscription;
    let resets = nexus_workbench::now_ms() / 1000 + 3600;
    let resets_at = ("FAKE_CLAUDE_RESETS_AT".into(), resets.to_string());
    s.host.extra.lock().expect("extra").extend([resets_at]);
    let id = s.workbench.create_thread(thread_at).await.expect("create").id;
    wait_for(&s.workbench, &id, |events| turn_starts(events) == 1).await;
    for text in ["hitlimit now", "then recall"] {
        s.workbench.queue(&id, text).await.expect("queue");
    }
    finish_relay_turn(&s);
    wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 2).await;
    until_idle(&s.workbench, &id).await;
    let events = s.workbench.events(&id, 0).expect("events");
    assert_waits(&events, &["then recall"]);
    assert!(thread(&s.workbench, &id).limited.is_some_and(|stop| stop.scheduled));
    let seq = user_seq(&events, "then recall");
    let refused = s.workbench.queue_steer(&id, seq).expect_err("the plan has no room yet");
    assert!(refused.contains("limit"), "{refused}");

    s.workbench.continue_at_resets((resets + 3600) * 1000).await;
    let events = wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 4).await;
    assert_eq!(read(&events).last().map(String::as_str), Some("then recall"));
    assert_waits(&events, &[]);
    end(s).await;
}

/// Stop agent ends the process. What waits is still there with no agent, and the next message starts one for all.
#[tokio::test]
async fn messages_outlive_the_agent_process() {
    let s = setup("wait-process-ends");
    let (id, seqs) = busy_with_queue(&s, &["first recall", "second recall", "third recall"]).await;
    s.workbench.stop(&id).expect("stop the agent");
    until_stopped(&s.workbench, &id).await;
    s.workbench.queue_cancel(&id, seqs[2]).expect("remove with no agent");
    let events = s.workbench.events(&id, 0).expect("events");
    assert_waits(&events, &["first recall", "second recall"]);

    s.workbench
        .queue_edit(&id, seqs[1], "second again recall")
        .expect("edit with no agent");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!s.workbench.is_live(&id), "an edit starts no agent");

    s.workbench.send(&id, "new recall").await.expect("send");
    let events = wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 4).await;
    let said = texts(&events);
    let heard = |words: &str| heard_at(&said, words).unwrap_or_else(|| panic!("no {words}: {said:?}"));
    assert!(heard("new recall") < heard("first recall") && heard("first recall") < heard("second again recall"));
    assert_waits(&events, &[]);
    assert_turns_nest(&events);
    end(s).await;
}

/// After Nexus itself restarts the messages still wait. None goes by itself, however long ago it was sent.
#[tokio::test]
async fn messages_outlive_a_restart_of_nexus() {
    let (s, id, seqs) = stopped_with_two("wait-restart").await;
    s.workbench.shutdown().await;
    let config = Config {
        scope: "gw|org".into(),
        shell: nexus_workbench::process::Shell::sh(),
        resume_cut_turns: true,
        ..Config::default()
    };
    let again = Workbench::new(Store::open(&s.db).expect("store"), s.host.clone(), config).expect("Nexus again");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let events = again.events(&id, 0).expect("events");
    assert_eq!(turn_starts(&events), 1);
    assert_waits(&events, &["first recall", "second recall"]);
    again.queue_steer(&id, seqs[0]).expect("resume");
    let events = wait_for(&again, &id, |events| turn_ends(events).len() == 3).await;
    assert_eq!(read(&events)[1..], ["first recall", "second recall"]);
    again.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A session whose turn is asked to stop and has yet to end, with a message from before the Stop and one from after it.
async fn stopping(name: &str, grace: Duration) -> (Setup, String) {
    let s = setup_with_interrupt_grace(name, grace);
    let (id, _) = start_with_queue(&s, "slow stubborn", &["first recall"]).await;
    s.workbench.interrupt(&id).expect("stop");
    s.workbench.send(&id, "new recall").await.expect("send");
    let events = s.workbench.events(&id, 0).expect("events");
    assert_eq!(turn_ends(&events), [], "the stopped turn has yet to end");
    assert_waits(&events, &["new recall", "first recall"]);
    let steered = |e: &StoredEvent| matches!(e.event, WbEvent::QueueSteer { .. });
    assert!(!events.iter().any(steered), "it does not join the stopped turn");
    (s, id)
}

/// The agent does not end the turn in time, so its process ends with it: the message still goes, and goes first.
#[tokio::test]
async fn a_message_sent_while_the_turn_stops_goes_first() {
    let (s, id) = stopping("wait-stopping", Duration::from_secs(2)).await;
    let events = wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 3).await;
    assert_eq!(read(&events)[1..], ["new recall", "first recall"]);
    assert_waits(&events, &[]);
    assert_turns_nest(&events);
    end(s).await;
}

#[tokio::test]
async fn stopping_the_agent_keeps_the_message_sent_after_the_first_stop_too() {
    let (s, id) = stopping("wait-stopping-agent", QUEUE_INTERRUPT_GRACE).await;
    s.workbench.stop(&id).expect("stop the agent");
    until_stopped(&s.workbench, &id).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let events = s.workbench.events(&id, 0).expect("events");
    assert_eq!(turn_starts(&events), 1);
    assert_waits(&events, &["new recall", "first recall"]);
    end(s).await;
}
