//! A whole log over the protocol: what the older read gives, and None for what the engine does not say.

use nexus_protocol_client::transport::Incoming;
use nexus_workbench::reply_stream::ReplyStreaming;
use serde_json::json;

use super::super::draft_admission::LOCAL_DRAFT_TEST;
use super::super::session_logs::tests::{App, event, live, watched};
use crate::machines::tests::until;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_long_log_is_whole_and_as_the_store_has_it() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "log-1";
    let app = App::new(id);
    app.serves(ReplyStreaming::Word);
    // More than two pages.
    for number in 3..=250 {
        let says =
            json!({"kind": "text", "id": format!("m{number}"), "text": format!("Line {number}"), "parent": null});
        app.session.does(event(says)).expect("an event");
    }
    app.opens();
    let logs = app.logs();
    until("the engine", || logs.client().is_some()).await;
    let stored: Vec<_> = app.reader.events(id, Some(1), false).expect("the events");
    let all = logs.log_after(id, 0).await.expect("the log");
    let told: Vec<_> = all.iter().map(|one| (one.seq, one.at, one.event.clone())).collect();
    assert_eq!(told.len(), 250);
    assert_eq!(told[told.len() - stored.len()..], stored);

    let args = json!({"threadId": id, "afterSeq": 248});
    let last = logs.read_call("wb_thread_events", &args).await.expect("an answer");
    assert_eq!(last, serde_json::to_value(&all[248..]).expect("JSON"));
    assert_eq!(logs.log_after(id, 250).await, Some(Vec::new()), "nothing new");

    // The older way says why.
    assert_eq!(logs.log_after("another", 0).await, None);
    assert_eq!(logs.read_call("wb_thread_page", &args).await, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_event_the_engine_left_out_sends_the_read_the_older_way() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "log-2";
    let app = App::new(id);
    let mut connections = app.is_served();
    app.opens();
    let mut side = watched(&mut connections, id, 2).await;
    live(&side, id, 2, json!([]));
    until("the engine", || app.logs().client().is_some()).await;
    let logs = app.logs().clone();
    let read = tokio::spawn(async move { logs.log_after(id, 0).await });
    let call: serde_json::Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
    assert_eq!(
        (&call["call"], &call["args"]["after"]),
        (&json!("listSessionEvents"), &json!(0))
    );
    let omitted = json!({"kind": "omitted", "bytes": 300_000, "reason": "Too large."});
    let events = json!([{"seq": 1, "at": "2026-12-22T07:00:00Z", "event": omitted}]);
    let answer = json!({"id": call["id"], "ok": {"events": events, "head": 1}});
    side.send(Incoming::Text(answer.to_string()));
    assert_eq!(read.await.expect("an end"), None);
}
