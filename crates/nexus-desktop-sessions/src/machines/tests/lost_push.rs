use super::*;
use nexus_workbench::event::{Decision, ThreadStatus};

fn row(thread: &str, seq: i64, event: WbEvent) -> Value {
    json!({ "threadId": thread, "seq": seq, "at": seq, "event": event })
}

fn question() -> WbEvent {
    WbEvent::Approval {
        request_id: "ask".into(),
        tool_use_id: None,
        tool: "AskUserQuestion".into(),
        input: json!({ "questions": [] }),
        description: None,
        suggestions: vec![],
        parent: None,
        feature: None,
    }
}

// The answer to a question was logged on the machine, but its push never reached this computer. Before the fix, the
// card stayed open on a request the agent no longer had, and Skip failed with "already answered", until a reconnect.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_push_lost_on_the_way_is_read_back_at_the_next_live_row() {
    let fake = Fake::new(PROTOCOL);
    let machines = machines(&fake);
    let (machine, thread) = ("lost-push", "t-lost-push");
    machines.sync(&settings(&[(machine, "me@box")]));
    until("connected", || matches!(status(&machines), Status::Connected { .. })).await;
    // The relay finishes its initial catch-up before delivering any live push.
    fake.push("wb:thread", super::thread("t-lost-push-fence", "idle"));
    until("the first live push arrives", || {
        machines.thread(machine, "t-lost-push-fence").is_some()
    })
    .await;
    let asked = row(thread, 1, question());
    fake.host.lock().expect("fake host").events.push(asked.clone());
    let pending = || {
        machines
            .transcript(machine, thread, false)
            .and_then(Result::ok)
            .map(|read| crate::code::pending_approval(&read.blocks).is_some())
    };
    until("the question shows", || pending() == Some(true)).await;
    let remote = machines.remote(machine).expect("machine remote");
    until("relay has a catch-up cursor", || remote.holds(thread)).await;

    let answered = WbEvent::ApprovalResolved {
        request_id: "ask".into(),
        decision: Decision::Expired,
        message: None,
    };
    fake.host
        .lock()
        .expect("fake host")
        .events
        .push(row(thread, 2, answered));
    fake.push_event(thread, json!({ "kind": "notice", "text": "The agent went on." }));

    until("the lost answer is read back", || pending() == Some(false)).await;
    let reads = fake.host.lock().expect("fake host").events_reads.clone();
    assert_eq!(reads, [(thread.to_string(), 1)], "one read, from the last row held");
    machines.shutdown();
}

// The agent's turn ended, but the push that said so never reached this computer: the session read "Thinking…" and
// offered Stop until a reconnect, though each read of the sessions said it was idle.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_end_of_a_turn_is_taken_from_the_next_read_of_the_sessions() {
    let fake = Fake::new(PROTOCOL);
    let machines = machines(&fake);
    let machine = "lost-end";
    machines.sync(&settings(&[(machine, "me@box")]));
    until("connected", || matches!(status(&machines), Status::Connected { .. })).await;
    let status_of = |thread: &str| machines.thread(machine, thread).map(|thread| thread.status);
    for id in ["t-ended", "t-works"] {
        fake.push("wb:thread", super::thread(id, "running"));
        until("the turn shows", || status_of(id) == Some(ThreadStatus::Running)).await;
    }
    fake.host.lock().expect("fake host").threads =
        vec![super::thread("t-ended", "idle"), super::thread("t-works", "running")];
    let read = || machines.call(machine, "wb_threads", json!({}));
    read().await.expect("an answer").expect("the sessions");
    assert_eq!(status_of("t-ended"), Some(ThreadStatus::Idle));
    assert_eq!(status_of("t-works"), Some(ThreadStatus::Running));

    // A turn that began after the read was asked for is newer than what the read says, also when it looks the same.
    fake.push("wb:thread", super::thread("t-ended", "running"));
    until("the next turn shows", || {
        status_of("t-ended") == Some(ThreadStatus::Running)
    })
    .await;
    let asked = machines
        .with_server(machine, |server| server.working())
        .expect("the machine");
    fake.push("wb:thread", super::thread("t-ended", "running"));
    let count = |server: &mut super::super::Server| server.changes_of("t-ended");
    until("it is told again", || {
        machines.with_server(machine, count) > asked.get("t-ended").copied()
    })
    .await;
    machines.settle_ended(machine, &asked, &json!([super::thread("t-ended", "idle")]));
    assert_eq!(status_of("t-ended"), Some(ThreadStatus::Running));
    machines.shutdown();
}
