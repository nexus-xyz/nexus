//! Commands beyond the shared scenarios: the queue, files and questions.

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures::FutureExt;
use nexus_protocol::conformance::{AsyncTarget, Received};
use nexus_protocol::ops::{self, Level};
use nexus_workbench::core_test::Facts;
use serde_json::{Value, json};

use super::commands::{Lanes, Running};
use super::conformance_tests::{Host, SCOPE, on_a_still_clock};
use super::watch_tests::{call, frame, host};
use crate::app_relay::AppRelay;

async fn command(host: &mut Host, name: &str, args: Value) -> Value {
    call(host, name, keyed(args)).await
}

fn keyed(mut args: Value) -> Value {
    static KEYS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    args["idempotencyKey"] = KEYS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        .to_string()
        .into();
    args
}

/// The session's events after its first two, of one kind.
async fn events(host: &mut Host, kind: &str) -> Vec<Value> {
    let page = call(host, "listSessionEvents", json!({"session": "a", "after": 2})).await;
    let events = page["ok"]["events"].as_array().expect("events");
    let events = events.iter().map(|stored| stored["event"].clone());
    events.filter(|event| event["kind"] == kind).collect()
}

async fn asks(host: &mut Host, approval: Value) {
    let event = serde_json::from_value(approval).expect("an approval");
    host.sessions["a"].does(event).expect("stored");
}

#[test]
fn a_start_says_which_argument_is_at_fault() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        for (args, code, param) in [
            (json!({"project": "none", "text": "Go"}), "start_refused", "project"),
            (json!({"project": "none", "text": " "}), "invalid_request", "text"),
        ] {
            let answer = command(&mut host, "createSession", args).await;
            assert_eq!(answer["error"]["code"], code, "{answer}");
            assert_eq!(answer["error"]["param"], param, "{answer}");
        }
        let preview = call(&mut host, "resolveSessionStart", json!({"project": "none", "text": ""})).await;
        assert_eq!(preview["error"]["param"], "project", "{preview}");
    });
}

#[test]
fn queued_messages_change_by_their_turn() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let mut turns = Vec::new();
        for (index, text) in ["one", "two", "three"].into_iter().enumerate() {
            let sent = command(&mut host, "sendSessionMessage", json!({"session": "a", "text": text})).await;
            assert_eq!(sent["ok"]["position"], index + 1, "{sent}");
            turns.push(sent["ok"]["turn"].clone());
        }
        let mut change = async |turn: &Value, change: Value| {
            let args = json!({"session": "a", "message": turn, "change": change});
            command(&mut host, "changeQueuedMessage", args).await
        };
        let first = change(&turns[2], json!({"kind": "move", "position": 1})).await;
        assert_eq!(first["ok"], json!({}), "{first}");
        assert_eq!(
            change(&turns[0], json!({"kind": "edit", "text": "uno"})).await["ok"],
            json!({})
        );
        assert_eq!(change(&turns[1], json!({"kind": "cancel"})).await["ok"], json!({}));
        let unknown = change(&json!("turn_none"), json!({"kind": "cancel"})).await;
        assert_eq!(unknown["error"]["code"], "turn_not_found");
        assert_eq!(unknown["error"]["param"], "message");

        let seqs: Vec<Value> = {
            let page = call(&mut host, "listSessionEvents", json!({"session": "a", "after": 2})).await;
            let all = page["ok"]["events"].as_array().expect("events").clone();
            let users = all.into_iter().filter(|stored| stored["event"]["kind"] == "user");
            users.map(|stored| stored["seq"].clone()).collect()
        };
        let moved = events(&mut host, "queueMove").await;
        assert_eq!((&moved[0]["seq"], &moved[0]["before"]), (&seqs[2], &seqs[0]));
        assert_eq!(events(&mut host, "queueEdit").await[0]["text"], "uno");
        assert_eq!(events(&mut host, "queueCancel").await[0]["seq"], seqs[1]);
        let now = call(&mut host, "getSession", json!({"session": "a"})).await;
        assert_eq!(now["ok"]["row"]["queued"], 2);
    });
}

/// The rules are the workbench's. The host says each refusal with its argument.
#[test]
fn a_session_from_another_one_starts_and_ends() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let mut start =
            async |start: Value| command(&mut host, "startFromSession", json!({"session": "a", "start": start})).await;
        for (args, param) in [
            (json!({"kind": "child", "text": " "}), json!("text")),
            (json!({"kind": "fork", "account": "me"}), json!("account")),
            (json!({"kind": "fork", "agent": "nobody"}), json!("agent")),
        ] {
            let refused = start(args).await;
            assert_eq!(refused["error"]["code"], "invalid_request", "{refused}");
            assert_eq!(refused["error"]["param"], param, "{refused}");
        }
        let mut ids = Vec::new();
        for _ in 0..2 {
            let side = start(json!({"kind": "sideChat"})).await;
            assert_eq!(side["ok"]["row"]["mode"], "plan", "{side}");
            ids.push(side["ok"]["row"]["id"].clone());
        }
        assert_ne!(ids[0], ids[1]);

        let mut finish = async |session: &Value, how: &str| {
            command(&mut host, "finishSession", json!({"session": session, "how": how})).await
        };
        for how in ["sendBack", "merge", "keep", "discard", "close"] {
            let refused = finish(&json!("a"), how).await;
            assert_eq!(refused["error"]["code"], "invalid_request", "{how}: {refused}");
        }
        assert_eq!(finish(&json!("a"), "later").await["error"]["param"], "how");
        let early = finish(&ids[0], "sendBack").await;
        assert_eq!(early["error"]["code"], "invalid_request", "no answer yet: {early}");
        assert_eq!(finish(&ids[0], "close").await["ok"], json!({"deleted": true}));
        assert_eq!(finish(&ids[0], "close").await["error"]["code"], "session_not_found");
        assert_eq!(finish(&ids[1], "close").await["ok"], json!({"deleted": true}));
    });
}

/// The next `sessionQueue`, past the events that come before it: each message's turn, text and hold.
async fn queue(host: &mut Host) -> Value {
    loop {
        let push = frame(host).await;
        match push["event"].as_str() {
            Some("sessionEvents") => {}
            Some("sessionQueue") => return push["payload"]["queue"].clone(),
            _ => panic!("{push}"),
        }
    }
}

/// Sends a message that waits: its turn, and the queue then. A message can wait for its agent to start, so the pushes do
/// not wait for its answer: either comes first.
async fn waits(host: &mut Host, text: &str) -> (Value, Value) {
    let args = keyed(json!({"session": "a", "text": text}));
    host.send(json!({"id": 1, "call": "sendSessionMessage", "args": args}))
        .await;
    let (mut turn, mut now) = (None, None);
    while turn.is_none() || now.is_none() {
        let mut next = frame(host).await;
        if next["id"] == 1 {
            turn = Some(next["ok"]["turn"].take());
        } else if next["event"] == "sessionQueue" {
            now = Some(next["payload"]["queue"].take());
        } else {
            assert_eq!(next["event"], "sessionEvents", "{next}");
        }
    }
    turn.zip(now).expect("both came")
}

/// An app that starts again has the words of what waits. It gets the whole list after each change, and only then.
#[test]
fn an_app_gets_the_words_of_the_messages_that_wait() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let send = json!({"session": "a", "text": "Add a run"});
        let one = command(&mut host, "sendSessionMessage", send).await["ok"]["turn"].take();
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
        assert!(frame(&mut host).await["hello"].is_object());
        let watched = call(&mut host, "watchSession", json!({"session": "a", "after": 3})).await;
        assert_eq!(watched["ok"]["head"], 3, "{watched}");
        let said = |turn: &Value, text: &str, held: bool| match held {
            true => json!({"turn": turn, "text": text, "held": true, "heldBy": "person"}),
            false => json!({"turn": turn, "text": text, "held": false}),
        };
        let live = frame(&mut host).await;
        assert_eq!(
            live["payload"]["queue"],
            json!([said(&one, "Add a run", false)]),
            "{live}"
        );

        let (two, now) = waits(&mut host, "Then a swim").await;
        let both = json!([said(&one, "Add a run", false), said(&two, "Then a swim", false)]);
        assert_eq!(now, both);

        let changes = [
            (
                &one,
                json!({"kind": "edit", "text": "Add two runs"}),
                json!([said(&one, "Add two runs", false), said(&two, "Then a swim", false)]),
            ),
            (
                &two,
                json!({"kind": "move", "position": 1}),
                json!([said(&two, "Then a swim", false), said(&one, "Add two runs", false)]),
            ),
            (
                &one,
                json!({"kind": "hold", "held": true}),
                json!([said(&two, "Then a swim", false), said(&one, "Add two runs", true)]),
            ),
            (
                &two,
                json!({"kind": "cancel"}),
                json!([said(&one, "Add two runs", true)]),
            ),
        ];
        for (turn, change, now) in changes {
            let args = json!({"session": "a", "message": turn, "change": change});
            let changed = command(&mut host, "changeQueuedMessage", args).await;
            assert_eq!(changed["ok"], json!({}), "{changed}");
            assert_eq!(queue(&mut host).await, now);
        }

        // The hold it has already, and an event of the turn that runs, say nothing of the queue.
        let again = json!({"session": "a", "message": one, "change": {"kind": "hold", "held": true}});
        assert_eq!(command(&mut host, "changeQueuedMessage", again).await["ok"], json!({}));
        let text = json!({"kind": "text", "id": "m_1", "text": "Done", "parent": null});
        host.sessions["a"]
            .does(serde_json::from_value(text).expect("an event"))
            .expect("stored");
        assert_eq!(frame(&mut host).await["event"], "sessionEvents");
        assert!(matches!(host.receive().await, Received::Quiet));
    });
}

/// A file goes in chunks, and a message names it by its id. An image goes to the agent as an image.
#[test]
fn a_message_takes_the_uploads_it_names() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let mut upload = async |name: &str, media: &str, chunk: &str, done: bool| {
            let args = json!({"session": "a", "upload": format!("the app's {name}"), "name": name,
                "mediaType": media, "data": STANDARD.encode(chunk), "done": done});
            command(&mut host, "uploadAttachment", args).await["ok"]["attachment"].take()
        };
        assert_eq!(upload("notes.txt", "text/plain", "first, ", false).await, Value::Null);
        let notes = upload("notes.txt", "text/plain", "then", true).await;
        let image = upload("a.png", "image/png", "png", true).await;
        let args = json!({"session": "a", "text": "Read", "attachments": [notes, image]});
        let sent = command(&mut host, "sendSessionMessage", args).await;
        assert!(sent["ok"]["turn"].is_string(), "{sent}");

        let message = events(&mut host, "user").await.remove(0);
        assert_eq!(message["images"][0]["mediaType"], "image/png");
        let text = message["text"].as_str().expect("a text");
        let (_, path) = text.rsplit_once("\"notes.txt\": ").expect("the file's place");
        let path: String = serde_json::from_str(path).expect("a path");
        assert_eq!(std::fs::read_to_string(path).expect("the file"), "first, then");

        let args = json!({"session": "a", "text": "Read", "attachments": ["none"]});
        let missing = command(&mut host, "sendSessionMessage", args).await;
        assert_eq!(missing["error"]["param"], "attachments");
    });
}

/// Another app made the session's folder and removes it while an app watches the list. An app shows these words as they
/// are, and nothing but the message tells the list.
#[test]
fn a_message_to_a_session_whose_folder_is_gone_says_so_and_so_does_the_list() {
    on_a_still_clock(async {
        let mut host = host(&[], json!({})).await;
        let folder = host.folder().join("theirs");
        std::fs::create_dir(&folder).expect("the other app's folder");
        let path = folder.to_string_lossy().into_owned();
        let worktree = json!({"path": &path, "branch": "theirs", "base": "main", "borrowed": true});
        let Value::Object(summary) = json!({"agent": "claude", "worktree": worktree}) else {
            unreachable!()
        };
        let facts = Facts {
            id: "b".into(),
            title: "b".into(),
            scope: SCOPE.into(),
            summary,
            folder: host.folder().to_path_buf(),
            ..Facts::default()
        };
        let workbench = host.server.api.workbench().clone();
        let _agent = workbench.play_session(&facts, &[]).expect("a session");
        assert!(
            call(&mut host, "watchSessions", json!({"details": true})).await["ok"].is_object(),
            "the list"
        );
        let page = frame(&mut host).await["payload"].take();
        let before = &page["rows"][0]["details"]["worktree"];
        assert_eq!(before["borrowed"], true, "{page}");
        assert_ne!(before["removed"], true, "{page}");

        std::fs::remove_dir(&folder).expect("the other app removes it");
        let args = json!({"session": "b", "text": "Go on"});
        // The answer and the change of the list come in either order.
        let mut refused = command(&mut host, "sendSessionMessage", args).await;
        let mut change = frame(&mut host).await;
        if refused["error"].is_null() {
            std::mem::swap(&mut refused, &mut change);
        }
        assert_eq!(refused["error"]["code"], "invalid_request", "{refused}");
        let words = format!(
            "Another app made this session's folder, and {path} is not there any more, so it can't run any more."
        );
        assert_eq!(refused["error"]["message"], words);
        let row = &change["payload"]["rows"][0];
        assert_eq!(row["id"], "b", "{change}");
        assert_eq!(row["details"]["worktree"]["removed"], true, "{change}");
    });
}

#[test]
fn a_question_takes_its_answer_as_text() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let question = json!({"kind": "approval", "requestId": "rq", "toolUseId": "tool_1", "tool": "AskUserQuestion",
            "input": {"questions": [{"question": "Which one?"}]}, "description": null, "suggestions": []});
        asks(&mut host, question).await;
        let mut answer = async |more: Value| {
            let mut args = json!({"session": "a", "requestId": "rq", "decision": "allow"});
            args.as_object_mut()
                .expect("args")
                .extend(more.as_object().expect("fields").clone());
            command(&mut host, "answerSessionPrompt", args).await
        };
        assert_eq!(answer(json!({})).await["error"]["param"], "message");
        assert_eq!(
            answer(json!({"decision": "allowSession"})).await["error"]["param"],
            "decision"
        );
        let answered = answer(json!({"message": "The second"})).await;
        assert_eq!(answered["ok"], json!({}), "{answered}");
        host.settle().await;
        let told = host.sessions.get_mut("a").expect("the session").told().join("\n");
        assert!(told.contains(r#""Which one?":"The second""#), "{told}");
    });
}

/// Each question gets its own answer, not the one text the log keeps.
#[test]
fn each_question_takes_its_own_answer() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let questions = json!([{"question": "Which one?"}, {"question": "Which colours?", "id": "colours"}]);
        let question = json!({"kind": "approval", "requestId": "rq", "toolUseId": "tool_1", "tool": "AskUserQuestion",
            "input": {"questions": questions}, "description": null, "suggestions": []});
        asks(&mut host, question).await;
        let args = |decision: &str, answers: Value| {
            json!({"session": "a", "requestId": "rq", "decision": decision, "message": "For the log",
                "answers": answers})
        };
        let denied = command(
            &mut host,
            "answerSessionPrompt",
            args("deny", json!({"colours": ["red"]})),
        )
        .await;
        assert_eq!(denied["error"]["param"], "answers", "{denied}");
        let unknown = command(
            &mut host,
            "answerSessionPrompt",
            args("allow", json!({"Which?": ["red"]})),
        )
        .await;
        assert_eq!(unknown["error"]["param"], "answers", "{unknown}");
        let partial = command(
            &mut host,
            "answerSessionPrompt",
            args("allow", json!({"colours": ["red"]})),
        )
        .await;
        assert_eq!(partial["error"]["param"], "answers", "{partial}");
        let now = call(&mut host, "getSession", json!({"session": "a"})).await;
        assert_eq!(now["ok"]["prompts"][0]["requestId"], "rq", "still open: {now}");
        let given = json!({"Which one?": ["The first", "The second"], "colours": ["red", "blue"]});
        let answered = command(&mut host, "answerSessionPrompt", args("allow", given)).await;
        assert_eq!(answered["ok"], json!({}), "{answered}");
        host.settle().await;
        let told = host.sessions.get_mut("a").expect("the session").told().join("\n");
        assert!(told.contains(r#""Which one?":"The first, The second""#), "{told}");
        assert!(told.contains(r#""colours":["red","blue"]"#), "{told}");
    });
}

/// A machine that stops while its agent waits closes the question. The answer that comes after it reaches the agent as
/// the person's message, and an app that got no reply may send it again.
#[test]
fn an_answer_after_the_machine_stopped_goes_as_a_message_once() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let question = json!({"kind": "approval", "requestId": "rq", "toolUseId": "tool_1", "tool": "AskUserQuestion",
            "input": {"questions": [{"question": "Which one?"}, {"question": "Which colours?", "id": "colours"}]},
            "description": null, "suggestions": []});
        asks(&mut host, question).await;
        host.sessions["a"].withdraws("rq").expect("expired");
        let args = |given: Value| json!({"session": "a", "requestId": "rq", "decision": "allow", "answers": given});
        let given = json!({"Which one?": ["The second"], "colours": ["red", "blue"]});
        let withdrawn = command(&mut host, "answerSessionPrompt", args(given.clone())).await;
        assert_eq!(
            withdrawn["error"]["code"], "prompt_not_open",
            "no stop closed it: {withdrawn}"
        );
        for ended in [
            json!({"kind": "turnEnd", "turnId": "tu_1", "status": "interrupted", "costUsd": null, "durationMs": 0,
                "error": null}),
            json!({"kind": "notice", "text": "Stopped when this machine shut down."}),
        ] {
            asks(&mut host, ended).await;
        }
        let unfit = command(&mut host, "answerSessionPrompt", args(json!({"colours": ["red"]}))).await;
        assert_eq!(unfit["error"]["param"], "answers", "{unfit}");
        for _ in 0..2 {
            let answered = command(&mut host, "answerSessionPrompt", args(given.clone())).await;
            assert_eq!(answered["ok"], json!({}), "{answered}");
        }
        let sent = events(&mut host, "user").await;
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0]["text"], "The second\n\nred, blue");
        host.settle().await;
        let told = host.sessions.get_mut("a").expect("the session").told().join("\n");
        assert!(told.contains("The second"), "{told}");
    });
}

/// Answers cannot go out with a permission: it asks nothing, so nobody would read them.
#[test]
fn a_permission_takes_no_answers() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let approval = json!({"kind": "approval", "requestId": "rq", "toolUseId": "tool_1", "tool": "Bash",
            "input": {"command": "npm test"}, "description": null, "suggestions": []});
        asks(&mut host, approval).await;
        let args = json!({"session": "a", "requestId": "rq", "decision": "allow", "answers": {"colours": ["red"]}});
        let refused = command(&mut host, "answerSessionPrompt", args).await;
        assert_eq!(refused["error"]["param"], "answers", "{refused}");
        let now = call(&mut host, "getSession", json!({"session": "a"})).await;
        assert_eq!(now["ok"]["prompts"][0]["requestId"], "rq", "still open: {now}");
    });
}

/// The agent gets its own rule back unchanged, so it saves it where it said.
#[test]
fn always_allow_hands_the_agent_its_saved_rule() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let rule = json!({"type": "addRules", "destination": "localSettings", "behavior": "allow",
            "rules": [{"toolName": "Bash", "ruleContent": "npm test:*"}]});
        let approval = json!({"kind": "approval", "requestId": "rq", "toolUseId": "tool_1", "tool": "Bash",
            "input": {"command": "npm test"}, "description": null,
            "suggestions": [{"type": "addRules", "label": "Always", "raw": rule}]});
        asks(&mut host, approval).await;
        let now = call(&mut host, "getSession", json!({"session": "a"})).await;
        let offered = &now["ok"]["prompts"][0]["options"][1];
        assert_eq!(
            (&offered["decision"], &offered["rule"]),
            (&json!("allowAlways"), &json!("Bash(npm test:*)"))
        );
        let args = json!({"session": "a", "requestId": "rq", "decision": "allowAlways"});
        let answered = command(&mut host, "answerSessionPrompt", args).await;
        assert_eq!(answered["ok"], json!({}), "{answered}");
        host.settle().await;
        let told = host.sessions.get_mut("a").expect("the session").told();
        let line: Value = serde_json::from_str(told.last().expect("an answer")).expect("a line");
        assert_eq!(
            line.pointer("/response/response/updatedPermissions/0"),
            Some(&rule),
            "{line}"
        );
    });
}

/// The app did not get the answer, so it sends the same call again on a new connection.
#[test]
fn a_retry_after_a_reconnect_gets_the_first_answer() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let args = |text: &str| json!({"session": "a", "text": text, "idempotencyKey": "k"});
        let first = call(&mut host, "sendSessionMessage", args("Hi")).await;
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
        frame(&mut host).await;
        let again = call(&mut host, "sendSessionMessage", args("Hi")).await;
        assert!(first["ok"]["turn"].is_string(), "{first}");
        assert_eq!(again, first);
        assert_eq!(events(&mut host, "user").await.len(), 1);
        let other = call(&mut host, "sendSessionMessage", args("Bye")).await;
        assert_eq!(other["error"]["code"], "idempotency_key_reused");
    });
}

#[test]
fn an_interrupt_does_not_wait_behind_a_pull() {
    let mut lanes = Lanes::default();
    let mut line_up = |name: &str| {
        let call = json!({"id": 1, "call": name, "args": {"session": "a"}});
        lanes.line_up(&serde_json::from_value(call).expect("a call"))
    };
    let pull = line_up("runSessionGit");
    let mut write = line_up("writeSessionFile");
    assert!(line_up("interruptSession").comes().now_or_never().is_some());
    assert!(write.comes().now_or_never().is_none(), "one folder has one order");
    drop(pull);
}

/// The request goes from the list before the command ends, so a watch can read the new list before the answer is sent.
#[test]
fn what_a_command_on_a_request_changed_waits_for_its_answer() {
    let running = Running::new();
    let starts = |name: &str| {
        let call = json!({"id": 1, "call": name, "args": {"session": "a"}});
        running.starts(&serde_json::from_value(call).expect("a call"))
    };
    let answered = || running.answered("a").now_or_never().is_some();
    for name in ["answerSessionRequest", "undoSessionAction"] {
        let runs = starts(name);
        assert!(!answered(), "{name}");
        drop(runs);
        assert!(answered(), "{name}");
    }
    let _message = starts("sendSessionMessage");
    assert!(answered(), "a message can wait for its agent to start");
}

#[test]
fn only_a_call_that_ends_a_terminal_stops_waiting_for_the_keys_before_it() {
    on_a_still_clock(async {
        let mut lanes = Lanes::default();
        let mut line_up = |name: &str, change: Value| {
            let args = json!({"session": "a", "terminal": "t", "change": change});
            let call = json!({"id": 1, "call": name, "args": args});
            lanes.line_up(&serde_json::from_value(call).expect("a call"))
        };
        let ends = [
            ("closeTerminal", Value::Null),
            ("changeTerminal", json!({"kind": "stop"})),
        ];
        for (name, change) in ends {
            let keys = line_up("writeTerminal", Value::Null);
            let mut end = line_up(name, change.clone());
            assert!(end.comes().now_or_never().is_none(), "{name} keeps the order at first");
            drop(keys);
            let keys = line_up("writeTerminal", Value::Null);
            let mut end = line_up(name, change);
            let waited = tokio::time::Instant::now();
            end.comes().await;
            assert_eq!(waited.elapsed().as_secs(), 1, "{name}");
            drop(keys);
        }
        let keys = line_up("writeTerminal", Value::Null);
        let mut rename = line_up("changeTerminal", json!({"kind": "rename", "title": "x"}));
        let waits = tokio::time::timeout(std::time::Duration::from_secs(60), rename.comes()).await;
        assert!(waits.is_err(), "any other call waits");
        drop(keys);
    });
}

#[test]
fn a_restart_is_told_apart_from_a_stop() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let restarts = |notices: Vec<Value>| {
            let restarts = notices
                .iter()
                .filter(|notice| notice["noticeKind"]["type"] == "agentRestarted");
            restarts.count()
        };
        let stopped = command(&mut host, "stopSession", json!({"session": "a", "restart": false})).await;
        assert_eq!(stopped["ok"], json!({}), "{stopped}");
        assert_eq!(restarts(events(&mut host, "notice").await), 0);
        host.sessions.clear();
        let restarted = command(&mut host, "stopSession", json!({"session": "a", "restart": true})).await;
        assert_eq!(restarted["ok"], json!({}), "{restarted}");
        let notices = events(&mut host, "notice").await;
        assert_eq!(restarts(notices.clone()), 1, "{notices:?}");
    });
}

#[test]
fn a_session_refuses_a_payer_or_an_agent_it_cannot_have() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        for (args, param) in [
            // It did not start on a plan, so there is none to go back to.
            (json!({"via": "subscription"}), json!("via")),
            (json!({"agent": "codex", "via": "a friend"}), json!("via")),
            (
                json!({"agent": "codex", "expectedAgent": "nobody"}),
                json!("expectedAgent"),
            ),
            (
                json!({"agent": "codex", "expectedAgent": "antigravity"}),
                json!("expectedAgent"),
            ),
        ] {
            let mut args = args;
            args["session"] = "a".into();
            let refused = command(&mut host, "configureSession", args).await;
            assert_eq!(refused["error"]["param"], param, "{refused}");
        }
        let now = call(&mut host, "getSession", json!({"session": "a"})).await["ok"]["row"]["agent"].clone();
        let args = json!({"session": "a", "agent": now, "expectedAgent": now, "orchestration": false});
        let allowed = command(&mut host, "configureSession", args).await;
        assert_eq!(allowed["ok"]["row"]["agent"], now, "{allowed}");
        let summary = host.server.api.workbench().threads().expect("sessions").remove(0);
        assert!(!summary.orchestration, "{summary:?}");
    });
}

/// Only the person's app merges a session's branch. What an agent holds is the credential of its tools, which opens no
/// connection of an app, and no third-party token can have the operation.
#[test]
fn an_agent_cannot_merge_a_session_back() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let relay = AppRelay::bind(host.server.hub.clone(), Arc::new(Default::default)).expect("the agents' socket");
        let held = relay.grant("a", SCOPE, "run", "me");
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": held}})).await;
        let refused = frame(&mut host).await;
        assert_eq!(refused["error"]["code"], "invalid_token", "{refused}");
        relay.close();
    });
    let finish = ops::TABLE.iter().find(|entry| entry.info.name == "finishSession");
    let info = &finish.expect("finishSession").info;
    assert_eq!((info.level, info.scope), (Level::Internal, None));
}
