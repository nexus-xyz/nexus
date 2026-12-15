use super::*;

fn in_turn() -> Driver {
    let mut peer = driver(false);
    peer.open();
    response(&mut peer, 1, json!({"protocolVersion": 1}));
    response(&mut peer, 2, json!({"sessionId": "sample"}));
    peer.say(user("first"));
    peer
}

fn options() -> Value {
    json!([choice("yes", "allow_once"), choice("no", "reject_once")])
}

fn ask(id: Value, call: Value) -> Value {
    json!({
        "jsonrpc": "2.0", "id": id, "method": "session/request_permission",
        "params": {"sessionId": "sample", "toolCall": call, "options": options()},
    })
}

fn tool(id: &str) -> Value {
    json!({"toolCallId": id, "kind": "read", "title": "Read sample", "status": "pending"})
}

fn update(peer: &mut Driver, update: Value) -> Vec<Out> {
    frame(
        peer,
        json!({
            "jsonrpc": "2.0", "method": "session/update",
            "params": {"sessionId": "sample", "update": update},
        }),
    )
}

#[test]
fn conflicting_edit_snapshots_cancel_the_ask_and_any_visible_approval() {
    let edit = |text: &str| {
        json!({
            "sessionUpdate": "tool_call", "toolCallId": "edit", "kind": "edit", "title": "Edit sample",
            "content": [{"type": "diff", "path": "sample.txt", "oldText": "before", "newText": text}],
        })
    };
    let mut peer = in_turn();
    update(&mut peer, edit("first"));
    let conflicted = frame(&mut peer, ask(json!("ask"), edit("second")));
    assert!(matches!(conflicted.as_slice(), [Out::Reply(_)]));
    assert_eq!(outcome(&conflicted), json!({"outcome": "cancelled"}));

    for malformed_options in [false, true] {
        let mut peer = in_turn();
        update(&mut peer, edit("first"));
        let request = approval(&frame(&mut peer, ask(json!("ask"), edit("first"))));
        let conflicted = if malformed_options {
            let mut changed = ask(json!("other"), edit("second"));
            changed["params"]["options"] = json!([]);
            frame(&mut peer, changed)
        } else {
            let mut changed = edit("second");
            changed["sessionUpdate"] = json!("tool_call_update");
            update(&mut peer, changed)
        };
        let replies = sent(&conflicted);
        assert_eq!(replies.len(), if malformed_options { 2 } else { 1 });
        assert!(
            replies
                .iter()
                .all(|reply| reply["result"]["outcome"]["outcome"] == "cancelled")
        );
        assert!(
            conflicted
                .iter()
                .any(|out| matches!(out, Out::Cancelled { request_id } if request_id == &request))
        );
        assert!(peer.say(allow(request, None)).is_empty());
    }
}

#[test]
fn duplicate_in_flight_ids_close_without_answering_either_request() {
    for method in ["session/request_permission", "terminal/create"] {
        let mut peer = in_turn();
        let first = approval(&frame(&mut peer, ask(json!("repeat"), tool("first"))));
        let second = approval(&frame(&mut peer, ask(json!("other"), tool("second"))));
        assert!(matches!(peer.say(user("queued")).as_slice(), [Out::TurnQueued(_)]));
        let mut duplicate = ask(json!("repeat"), tool("third"));
        duplicate["method"] = json!(method);
        let out = frame(&mut peer, duplicate);
        assert!(sent(&out).is_empty());
        for request in [first, second] {
            assert!(
                out.iter()
                    .any(|out| matches!(out, Out::Cancelled { request_id } if request_id == &request))
            );
            assert!(peer.say(allow(request, None)).is_empty());
        }
        assert!(
            out.iter()
                .any(|out| matches!(out, Out::Result { error: Some(text), .. } if text.contains("reused")))
        );
        assert!(matches!(out.last(), Some(Out::Close)));
    }
}

#[test]
fn malformed_requests_cancel_permissions_or_return_invalid_request() {
    let mut peer = in_turn();
    for (field, value, remove) in [
        ("jsonrpc", Value::Null, true),
        ("result", json!({}), false),
        ("error", json!({"code": -1, "message": "test"}), false),
        ("params", json!(5), false),
    ] {
        let mut request = ask(json!("bad-ask"), tool("read"));
        if remove {
            request.as_object_mut().expect("request object").remove(field);
        } else {
            request[field] = value;
        }
        let out = frame(&mut peer, request);
        assert!(matches!(out.as_slice(), [Out::Reply(_)]));
        assert_eq!(outcome(&out), json!({"outcome": "cancelled"}));
    }
    let malformed = frame(&mut peer, json!({"jsonrpc": "2.0", "id": "bad", "method": 42}));
    let reply = sent(&malformed);
    assert_eq!(reply[0]["id"], "bad");
    assert_eq!(reply[0]["error"]["code"], -32600);

    // A valid request may use the same ID as a client-originated prompt.
    let request = approval(&frame(&mut peer, ask(json!(3), tool("read"))));
    assert_eq!(
        outcome(&peer.say(allow(request, None))),
        json!({"outcome": "selected", "optionId": "yes"})
    );

    for id in [Value::Null, json!(true), json!([]), json!({}), json!(0.5), json!("")] {
        let mut peer = in_turn();
        let out = frame(&mut peer, ask(id, tool("read")));
        assert!(sent(&out).is_empty());
        assert!(matches!(
            out.as_slice(),
            [Out::Result { error: Some(_), .. }, Out::Close]
        ));
    }
}

#[test]
fn malformed_pending_responses_fail_visibly_at_each_stage() {
    let bad = [
        json!({"result": {}}),
        json!({"jsonrpc": "2.0", "result": {}, "error": {"code": -1, "message": "test"}}),
        json!({"jsonrpc": "2.0"}),
        json!({"jsonrpc": "2.0", "error": {"code": "wrong", "message": "test"}}),
        json!({"jsonrpc": "2.0", "method": 42, "result": {}}),
        json!({"jsonrpc": "2.0", "method": "terminal/create", "result": {}}),
    ];
    // Initialize, new, load, prompt.
    for (resume, id) in [(false, 1), (false, 2), (true, 2), (false, 3)] {
        for payload in &bad {
            let mut peer = driver(resume);
            peer.open();
            if id > 1 {
                response(
                    &mut peer,
                    1,
                    json!({"protocolVersion": 1, "agentCapabilities": {"loadSession": resume}}),
                );
            }
            if id == 3 {
                response(&mut peer, 2, json!({"sessionId": "sample"}));
            }
            peer.say(user("first"));
            peer.say(user("queued"));
            let mut payload = payload.clone();
            payload["id"] = json!(id);
            let out = frame(&mut peer, payload);
            assert!(sent(&out).is_empty());
            assert!(matches!(out.last(), Some(Out::Close)));
            assert_eq!(
                out.iter()
                    .filter(|out| matches!(
                        out,
                        Out::Event(WbEvent::Error { .. }) | Out::Result { error: Some(_), .. }
                    ))
                    .count(),
                1
            );
            assert!(peer.asked.is_empty());
            assert!(peer.say(user("after close")).is_empty());
        }
    }
}

#[test]
fn unsupported_version_and_invalid_load_or_prompt_results_never_release_follow_ups() {
    for version in [Value::Null, json!(2), json!("1")] {
        let mut peer = driver(false);
        peer.open();
        peer.say(user("waiting"));
        let out = response(&mut peer, 1, json!({"protocolVersion": version}));
        assert!(
            matches!(out.as_slice(), [Out::Event(WbEvent::Error { text, .. }), Out::Close] if text.contains("protocol version"))
        );
    }
    for result in [Value::Null, json!(false), json!([])] {
        let mut peer = driver(true);
        peer.open();
        response(
            &mut peer,
            1,
            json!({"protocolVersion": 1, "agentCapabilities": {"loadSession": true}}),
        );
        peer.say(user("waiting"));
        let out = response(&mut peer, 2, result);
        assert!(
            matches!(out.as_slice(), [Out::Event(WbEvent::Error { text, .. }), Out::Close] if text.contains("invalid load result"))
        );
    }
    for result in [
        Value::Null,
        json!({}),
        json!(false),
        json!({"stopReason": false}),
        json!({"stopReason": "unknown"}),
        json!({"stopReason": "refusal"}),
        json!({"stopReason": "max_tokens"}),
    ] {
        let mut peer = in_turn();
        peer.say(user("queued"));
        let out = response(&mut peer, 3, result);
        assert!(sent(&out).is_empty());
        assert_eq!(
            out.iter()
                .filter(|out| matches!(out, Out::Result { error: Some(_), .. }))
                .count(),
            1
        );
        assert!(matches!(out.last(), Some(Out::Close)));
        assert!(response(&mut peer, 3, json!({"stopReason": "end_turn"})).is_empty());
    }
}

#[test]
fn stop_rejects_late_asks_until_the_next_prompt() {
    let mut peer = in_turn();
    let request = approval(&frame(&mut peer, ask(json!("first-ask"), tool("first"))));
    peer.say(user("queued"));
    peer.say(Say::Interrupt { request: "stop".into() });
    assert!(peer.say(allow(request, None)).is_empty());
    let late = frame(&mut peer, ask(json!("late-ask"), tool("late")));
    assert!(matches!(late.as_slice(), [Out::Reply(_)]));
    assert_eq!(outcome(&late), json!({"outcome": "cancelled"}));
    let result = response(&mut peer, 3, json!({"stopReason": "end_turn"}));
    assert!(matches!(
        result.as_slice(),
        [Out::Result { interrupted: true, .. }, Out::Reply(_)]
    ));
    assert!(!approval(&frame(&mut peer, ask(json!("next-ask"), tool("next")))).is_empty());
}

#[test]
fn repeated_persistent_choices_stay_hidden_and_task_progress_still_streams() {
    let mut peer = in_turn();
    let mut request = ask(json!("ask"), tool("first"));
    request["params"]["options"] = json!([
        choice("yes", "allow_once"),
        choice("no", "reject_once"),
        choice("repeat-a", "allow_always"),
        choice("repeat-b", "allow_always")
    ]);
    let request = approval(&frame(&mut peer, request));
    assert_eq!(
        outcome(&peer.say(allow(request, None))),
        json!({"outcome": "selected", "optionId": "yes"})
    );
    let out = update(
        &mut peer,
        json!({"sessionUpdate": "plan", "entries": [
            {"content":"Read sample", "priority": "medium", "status":"in_progress"}
        ]}),
    );
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Event(WbEvent::Tool { name, .. }) if name == "TodoWrite"))
    );
}
