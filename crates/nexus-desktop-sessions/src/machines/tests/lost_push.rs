use super::*;
use nexus_workbench::event::Decision;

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
