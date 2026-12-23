//! What the person does, on this app's own workbench with an agent the test plays, and on an engine that the test
//! plays, for what goes wrong.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt as _;
use nexus_protocol_client::transport::Incoming;
use nexus_workbench::reply_stream::ReplyStreaming;
use serde_json::{Value, json};

use super::super::draft_admission::LOCAL_DRAFT_TEST;
use super::super::session_logs::tests::{App, event, live, watched};
use super::*;
use crate::attachments::Attachment;
use crate::machines::tests::until;

/// The app with one running session that the engine tells of.
async fn open(id: &'static str) -> App {
    let app = App::new(id);
    app.serves(ReplyStreaming::Word);
    app.opens();
    until("what waits", || app.logs().waiting(id).is_some()).await;
    app
}

fn stored(app: &App, id: &str) -> Vec<Value> {
    let events = app.reader.events(id, Some(3), false).expect("the events");
    events
        .into_iter()
        .map(|(_, _, event)| serde_json::to_value(event).expect("JSON"))
        .collect()
}

fn kinds(events: &[Value]) -> Vec<&str> {
    events.iter().filter_map(|event| event["kind"].as_str()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn messages_wait_and_change_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let (id, none) = ("commands-1", Draft::default());
    let mut app = open(id).await;
    let logs = app.logs().clone();
    for text in ["One", "Two", "Three"] {
        assert_eq!(logs.send(id, text, &none, true, None).await, Some(Ok(())));
    }
    let turns = |seqs: &[i64]| Some(seqs.iter().map(|seq| message_turn_id(id, *seq)).collect::<Vec<_>>());
    until("the messages", || logs.waiting(id) == turns(&[3, 4, 5])).await;

    assert_eq!(logs.move_queued(id, 5, Some(3)).await, Some(Ok(())));
    until("the first place", || logs.waiting(id) == turns(&[5, 3, 4])).await;
    assert_eq!(logs.move_queued(id, 5, None).await, Some(Ok(())));
    until("the last place", || logs.waiting(id) == turns(&[3, 4, 5])).await;
    let image = [Image {
        media_type: "image/png".into(),
        data: STANDARD.encode(b"\x89PNG\r\n\x1a\n"),
        name: Some("shot.png".into()),
    }];
    let notes = |data: Option<String>| FileInput {
        name: "notes.txt".into(),
        data,
        upload: Some("up".into()),
    };
    let whole = [notes(Some(STANDARD.encode(b"notes")))];
    let words = "Two more".to_owned();
    let edit = logs.edit_queued(id, 4, words.clone(), &image, &whole, Some("me".into()));
    assert_eq!(edit.await, Some(Ok(())));
    // It went up the older way already.
    let sent = [notes(None)];
    assert_eq!(logs.edit_queued(id, 4, words, &[], &sent, None).await, None);
    assert_eq!(logs.change_queue(id, 5, QueueChange::Cancel, None).await, Some(Ok(())));
    until("the queue", || logs.waiting(id) == turns(&[3, 4])).await;
    assert_eq!(logs.change_queue(id, 3, QueueChange::SendNow, None).await, Some(Ok(())));
    until("one that waits", || logs.waiting(id) == turns(&[4])).await;

    let events = stored(&app, id);
    assert_eq!(
        kinds(&events),
        [
            "user",
            "user",
            "user",
            "queueMove",
            "queueMove",
            "queueEdit",
            "queueCancel",
            "queueSteer"
        ],
        "{events:?}"
    );
    let edited = &events[5];
    let text = edited["text"].as_str().expect("text");
    assert!(text.starts_with("Two more") && text.contains("notes.txt"), "{text}");
    // The engine refuses a message that does not wait: the older way says why.
    assert_eq!(logs.edit_queued(id, 5, "Late".into(), &[], &[], None).await, None);
    assert_eq!(logs.move_queued(id, 4, Some(5)).await, None);
    // The log does not name an image that joined later, but the agent gets it.
    app.session.told();
    assert_eq!(logs.change_queue(id, 4, QueueChange::SendNow, None).await, Some(Ok(())));
    let agent = async {
        let has = |line: &String| line.contains("Two more") && line.contains(&image[0].data);
        while !app.session.told().iter().any(has) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(20), agent)
        .await
        .expect("the agent has the image");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_sent_now_joins_the_turn_and_takes_its_files() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "commands-2";
    let mut app = open(id).await;
    let file = |name: &str, bytes: &[u8], media_type| Attachment {
        id: 1,
        name: name.into(),
        bytes: Arc::new(bytes.to_vec()),
        media_type,
        thumbnail: None,
        artifact: None,
    };
    let draft = Draft {
        images: vec![file("shot.png", b"\x89PNG\r\n\x1a\n", Some("image/png"))],
        files: vec![file("notes.txt", &vec![b'a'; PIECE + 1], None)],
        upload: None,
    };
    app.session.told();
    assert_eq!(app.logs().send(id, "Look", &draft, false, None).await, Some(Ok(())));
    let events = stored(&app, id);
    assert_eq!(kinds(&events), ["user", "queueSteer"], "{events:?}");
    assert_eq!(events[0]["images"][0]["name"], "shot.png", "{events:?}");
    let text = events[0]["text"].as_str().expect("text");
    assert!(text.starts_with("Look") && text.contains("notes.txt"), "{text}");
    until("an empty queue", || app.logs().waiting(id) == Some(Vec::new())).await;
    let agent = async {
        while !app.session.told().iter().any(|line| line.contains("Look")) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(20), agent)
        .await
        .expect("the agent has the message");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_and_answers_go_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "commands-3";
    let app = open(id).await;
    let logs = app.logs();
    let rule = |destination: &str, behavior: &str| {
        json!({"type": "addRules", "label": "Rule", "raw": {
            "type": "addRules", "behavior": behavior, "destination": destination, "rules": [{"toolName": "Bash"}],
        }})
    };
    let suggestions = json!([
        rule("userSettings", "deny"),
        rule("session", "allow"),
        rule("localSettings", "allow")
    ]);
    for request in ["p1", "p2", "p3"] {
        let asks = json!({
            "kind": "approval", "requestId": request, "tool": "Bash", "input": {"command": "ls"},
            "description": null, "suggestions": suggestions, "parent": null, "toolUseId": null,
        });
        app.session.does(event(asks)).expect("a prompt");
    }
    let has = |request: &str| {
        let asked = |event: &WbEvent| matches!(event, WbEvent::Approval { request_id, .. } if request_id == request);
        logs.last_event(id, |event| asked(event).then_some(()))
    };
    until("the prompts", || has("p3").is_some()).await;

    let keep = Decision::AllowSession;
    assert_eq!(
        logs.answer(id, "p1", keep, None, Some(0), None).await,
        None,
        "no word for it"
    );
    assert_eq!(logs.answer(id, "p1", keep, None, Some(1), None).await, Some(Ok(())));
    assert_eq!(
        logs.answer(id, "p1", Decision::Deny, None, None, None).await,
        None,
        "answered"
    );
    assert_eq!(
        logs.answer(id, "p2", Decision::Allow, None, None, None).await,
        Some(Ok(()))
    );
    let no = logs
        .answer(id, "p3", Decision::Deny, Some("Not that".into()), None, None)
        .await;
    assert_eq!(no, Some(Ok(())));
    let resolved: Vec<Value> = stored(&app, id)
        .into_iter()
        .filter(|event| event["kind"] == "approvalResolved")
        .collect();
    let said: Vec<_> = resolved
        .iter()
        .map(|event| (event["requestId"].as_str(), event["decision"].as_str()))
        .collect();
    let expected = [("p1", "allowSession"), ("p2", "allow"), ("p3", "deny")];
    assert_eq!(
        said,
        expected.map(|(id, decision)| (Some(id), Some(decision))),
        "{resolved:?}"
    );

    // Stop does not wait for a message on its way, which can start an agent.
    logs.sends(id);
    assert_eq!(logs.interrupt(id, || true).await, None);
    logs.sent(id);
    assert_eq!(logs.interrupt(id, || false).await, None, "its owner is gone");
    assert_eq!(logs.interrupt(id, || true).await, Some(Ok(())));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_older_calls_go_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "commands-5";
    let app = open(id).await;
    let logs = app.logs();
    let call = |name: &'static str, mut args: Value| {
        args["threadId"] = json!(id);
        async move { logs.call(name, &args).await }
    };
    let done = Some(Ok(()));
    for text in ["One", "Two"] {
        let args = json!({"text": text, "images": [], "files": [], "queued": true});
        assert_eq!(call("wb_send_files", args).await, done);
    }
    let turns = |seqs: &[i64]| Some(seqs.iter().map(|seq| message_turn_id(id, *seq)).collect::<Vec<_>>());
    until("the messages", || logs.waiting(id) == turns(&[3, 4])).await;
    assert_eq!(call("wb_queue_hold", json!({"seq": 3, "on": true})).await, done);
    assert_eq!(call("wb_queue_edit", json!({"seq": 3, "text": "One more"})).await, done);
    assert_eq!(call("wb_queue_hold", json!({"seq": 3, "on": false})).await, done);
    assert_eq!(call("wb_queue_move", json!({"seq": 4, "before": 3})).await, done);
    until("the first place", || logs.waiting(id) == turns(&[4, 3])).await;
    assert_eq!(call("wb_queue_cancel", json!({"seq": 4})).await, done);
    assert_eq!(call("wb_queue_steer", json!({"seq": 3})).await, done);
    let asks = json!({
        "kind": "approval", "requestId": "p1", "tool": "Bash", "input": {"command": "ls"},
        "description": null, "suggestions": [], "parent": null, "toolUseId": null,
    });
    app.session.does(event(asks)).expect("a prompt");
    let answer = json!({"requestId": "p1", "decision": "allow", "message": null, "suggestion": null, "answers": null});
    assert_eq!(call("wb_approve", answer).await, done);
    let kept = stored(&app, id);
    let kinds = kinds(&kept);
    for kind in [
        "queueEdit",
        "queueMove",
        "queueCancel",
        "queueSteer",
        "approvalResolved",
    ] {
        assert!(kinds.contains(&kind), "{kind}: {kept:?}");
    }

    // The older way has these: a file that went up in pieces, an id of its own.
    let file = json!([{"name": "a.txt", "upload": "u1"}]);
    for (name, args) in [
        ("wb_send_files", json!({"text": "Look", "images": [], "files": file})),
        ("wb_send", json!({"text": "Look", "images": [], "messageId": "m1"})),
    ] {
        assert_eq!(call(name, args).await, None, "{name}");
    }
    assert_eq!(call("wb_interrupt", json!({})).await, done);
    assert_eq!(call("wb_stop", json!({"restart": true})).await, done);
}

/// As an edited message, a side chat and a comment send them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_older_send_takes_its_images_and_files() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "commands-10";
    let app = open(id).await;
    let args = json!({
        "threadId": id, "text": "Look", "queued": true,
        "images": [{"name": "shot.png", "mediaType": "image/png", "data": STANDARD.encode(b"\x89PNG\r\n\x1a\n")}],
        "files": [{"name": "notes.txt", "data": STANDARD.encode("Notes")}],
    });
    assert_eq!(app.logs().call("wb_send_files", &args).await, Some(Ok(())));
    let events = stored(&app, id);
    assert_eq!(kinds(&events), ["user"], "{events:?}");
    assert_eq!(events[0]["images"][0]["name"], "shot.png", "{events:?}");
    let text = events[0]["text"].as_str().expect("text");
    assert!(text.starts_with("Look") && text.contains("notes.txt"), "{text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_form_keeps_an_answer_for_each_question() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "commands-6";
    let app = open(id).await;
    let logs = app.logs();
    let asks = json!({
        "kind": "approval", "requestId": "q1", "tool": nexus_workbench::event::QUESTION_TOOL,
        "input": {"questions": [
            {"question": "Which color?", "options": [{"label": "Red"}, {"label": "Blue"}], "multiSelect": true},
            {"id": "size", "question": "Which size?", "options": [{"label": "Small"}]},
        ]},
        "description": null, "suggestions": [], "parent": null, "toolUseId": null,
    });
    app.session.does(event(asks)).expect("a form");
    let answer = |answers: Value| {
        let args = json!({
            "threadId": id, "requestId": "q1", "decision": "allow", "message": "Red, Blue. Small.", "answers": answers,
        });
        async move { logs.call("wb_approve", &args).await }
    };
    // One question has no answer: the engine refuses, and the older way says why.
    assert_eq!(answer(json!({"Which color?": "Red"})).await, None);
    assert_eq!(answer(json!({"Which color?": 1, "size": ["Small"]})).await, None);
    let whole = json!({"Which color?": "Red, Blue", "size": ["Small"]});
    assert_eq!(answer(whole).await, Some(Ok(())));
    let resolved = stored(&app, id).pop().expect("an event");
    assert_eq!(
        (&resolved["kind"], &resolved["message"]),
        (&json!("approvalResolved"), &json!("Red, Blue. Small.")),
        "{resolved:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_apps_own_cards_go_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "commands-9";
    let app = open(id).await;
    let logs = app.logs();
    let receipt = event(json!({
        "kind": "receipt", "merchant": "shop.example.com", "amount": "$12.00",
        "url": "https://shop.example.com/thanks", "at": 1000,
    }));
    assert_eq!(logs.add_card(id, receipt.clone()).await, Some(Ok(())));
    let call = event(json!({
        "kind": "voiceCall", "startedAt": 1000, "length": "4 min", "line": "4 min", "acted": false, "done": [],
        "turns": [{"who": "you", "text": "Run the tests.", "at": 1000}],
    }));
    assert_eq!(logs.add_card(id, call.clone()).await, Some(Ok(())));
    let cards = [receipt, call].map(|card| serde_json::to_value(card).expect("JSON"));
    assert_eq!(stored(&app, id), cards);
    // Nobody spoke, or it is no card: the engine refuses it.
    let silent = json!({
        "kind": "voiceCall", "startedAt": 1, "length": "1 s", "line": "1 s", "acted": false, "done": [], "turns": [],
    });
    assert_eq!(logs.add_card(id, event(silent)).await, None);
    let words = event(json!({"kind": "user", "text": "Hi"}));
    assert_eq!(logs.add_card(id, words).await, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rewind_goes_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "commands-8";
    let app = App::new(id);
    let mut connections = app.is_served();
    app.opens();
    let mut side = watched(&mut connections, id, 2).await;
    live(&side, id, 2, json!([]));
    until("the engine", || app.logs().client().is_some()).await;
    let logs = app.logs().clone();
    let args = json!({"threadId": id, "seq": 1});
    let rewound = tokio::spawn(async move { logs.call("wb_rewind_message", &args).await });
    let asked = call(&mut side).await;
    assert_eq!(
        (&asked["call"], &asked["args"]["session"], &asked["args"]["to"]),
        (&json!("rewindSession"), &json!(id), &json!(1))
    );
    // Stop goes the older way meanwhile, so it does not wait behind the rewind.
    assert_eq!(app.logs().interrupt(id, || true).await, None);
    side.send(Incoming::Text(json!({"id": asked["id"], "ok": {}}).to_string()));
    assert_eq!(rewound.await.expect("an end"), Some(Ok(())));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_engine_that_drops_answers_gets_no_form() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "commands-7";
    let app = App::new(id);
    let mut connections = app.is_served();
    app.opens();
    let mut side = watched(&mut connections, id, 2).await;
    live(&side, id, 2, json!([]));
    until("the engine", || app.logs().client().is_some()).await;
    let answers = json!({"Which color?": "Red"});
    let sent = app
        .logs()
        .answer(id, "q1", Decision::Allow, Some("Red".into()), None, answers.as_object())
        .await;
    assert_eq!(sent, None);
    let next = tokio::time::timeout(Duration::from_millis(100), side.receive()).await;
    assert!(next.is_err(), "{next:?}");
}

/// The next call of the app, past its watch.
async fn call(side: &mut nexus_protocol_client::transport::ServerSide) -> Value {
    serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_answer_is_asked_for_with_the_same_key() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "commands-4";
    let app = App::new(id);
    let mut connections = app.is_served();
    assert_eq!(
        app.logs().send(id, "Go", &Draft::default(), true, None).await,
        None,
        "not up"
    );
    app.opens();
    let mut side = watched(&mut connections, id, 2).await;
    live(&side, id, 2, json!([]));
    until("the engine", || app.logs().client().is_some()).await;

    let logs = app.logs().clone();
    let sent = tokio::spawn(async move { logs.send(id, "Go", &Draft::default(), true, None).await });
    let first = call(&mut side).await;
    assert_eq!(
        (&first["call"], &first["args"]["text"]),
        (&json!("sendSessionMessage"), &json!("Go"))
    );
    drop(side);
    let mut side = connections.next().await.expect("a connection");
    side.receive().await.expect("the hello");
    side.send(Incoming::Text(super::super::session_logs::tests::hello().to_string()));
    let again = loop {
        let next = call(&mut side).await;
        if next["call"] == "sendSessionMessage" {
            break next;
        }
    };
    assert_eq!(again["args"], first["args"], "the same key");
    let refused =
        json!({"type": "invalid_request_error", "code": "invalid_request", "message": "The agent is not set up."});
    side.send(Incoming::Text(json!({"id": again["id"], "error": refused}).to_string()));
    // It can be in the log: it is not sent again the older way.
    assert_eq!(
        sent.await.expect("an end"),
        Some(Err("The agent is not set up.".into()))
    );
}

#[test]
fn a_place_counts_the_other_messages() {
    let waiting = ["a", "b", "c"].map(str::to_owned);
    let to = |message: &str, before: Option<&str>| place(&waiting, message, before.map(str::to_owned));
    assert_eq!(to("c", Some("a")), Some(1));
    assert_eq!(to("a", Some("c")), Some(2));
    assert_eq!(to("a", None), Some(3));
    assert_eq!(to("a", Some("gone")), None);
}
