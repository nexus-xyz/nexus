use super::*;

#[test]
fn malformed_replacement_permissions_expire_the_visible_ask() {
    for status in [None, Some(json!("completed")), Some(Value::Null)] {
        let mut peer = in_turn();
        let shown = approval(&frame(&mut peer, ask(json!("original"), tool("read"))));
        let mut call = tool("read");
        if let Some(status) = &status {
            call["status"] = status.clone();
        }
        let mut invalid = ask(json!("malformed"), call);
        invalid["jsonrpc"] = json!("1.0");
        let out = frame(&mut peer, invalid);
        let replies = sent(&out);
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0]["id"], "original");
        assert_eq!(replies[1]["id"], "malformed");
        assert!(
            replies
                .iter()
                .all(|reply| reply["result"]["outcome"]["outcome"] == "cancelled")
        );
        assert!(
            out.iter()
                .any(|out| matches!(out, Out::Cancelled {request_id} if request_id == &shown))
        );
        assert!(peer.say(allow(shown, None)).is_empty());

        let out = frame(&mut peer, ask(json!("fresh"), tool("read")));
        if status.is_some() {
            assert_eq!(outcome(&out), json!({"outcome": "cancelled"}));
        } else {
            let fresh = approval(&out);
            assert_eq!(
                outcome(&peer.say(allow(fresh, None))),
                json!({"outcome": "selected", "optionId": "yes"})
            );
        }
    }
}

fn edit(text: &str) -> Value {
    json!({
        "toolCallId": "edit", "kind": "edit", "title": "Edit sample",
        "content": [{"type": "diff", "path": "sample.txt", "oldText": "before", "newText": text}],
        "rawInput": {"replacement": text}
    })
}

#[test]
fn disputed_input_requires_an_update_or_all_disputed_fields_in_one_fresh_ask() {
    for recover_with_update in [false, true] {
        let mut peer = in_turn();
        let first = approval(&frame(&mut peer, ask(json!("first"), edit("old"))));
        let out = frame(&mut peer, ask(json!("replacement"), edit("new")));
        assert_eq!(sent(&out).len(), 2);
        assert!(
            sent(&out)
                .iter()
                .all(|reply| reply["result"]["outcome"]["outcome"] == "cancelled")
        );
        assert!(
            out.iter()
                .any(|out| matches!(out, Out::Cancelled {request_id} if request_id == &first))
        );
        assert!(peer.say(allow(first.clone(), None)).is_empty());

        let details = edit("new");
        let bare = json!({"toolCallId": "edit", "kind": "edit", "title": "Edit sample"});
        let mut only_content = bare.clone();
        only_content["content"] = details["content"].clone();
        let mut only_input = bare.clone();
        only_input["rawInput"] = details["rawInput"].clone();

        for (id, partial) in [
            ("bare", bare.clone()),
            ("diff", only_content.clone()),
            ("input", only_input.clone()),
        ] {
            assert_eq!(
                outcome(&frame(&mut peer, ask(json!(id), partial))),
                json!({"outcome": "cancelled"})
            );
        }

        let mut incomplete = details.clone();
        incomplete.as_object_mut().expect("edit object").remove("title");
        assert_eq!(
            outcome(&frame(&mut peer, ask(json!("no-title"), incomplete))),
            json!({"outcome": "cancelled"})
        );

        let fresh = if recover_with_update {
            only_content["sessionUpdate"] = json!("tool_call_update");
            update(&mut peer, only_content);
            assert_eq!(
                outcome(&frame(&mut peer, ask(json!("still-partial"), bare.clone()))),
                json!({"outcome": "cancelled"})
            );
            only_input["sessionUpdate"] = json!("tool_call_update");
            update(&mut peer, only_input);
            bare
        } else {
            details.clone()
        };
        let out = frame(&mut peer, ask(json!("fresh"), fresh));
        assert_eq!(approval_input(&out)["content"], details["content"]);
        assert_eq!(approval_input(&out)["rawInput"], details["rawInput"]);
        let fresh = approval(&out);
        assert!(peer.say(allow(first, None)).is_empty());
        assert_eq!(
            outcome(&peer.say(allow(fresh, None))),
            json!({"outcome": "selected", "optionId": "yes"})
        );
    }
}

#[test]
fn correlated_rpc_protocol_errors_close_before_the_next_prompt() {
    for code in [-32700, -32600, -32601, -32602] {
        for stopped in [false, true] {
            let mut peer = in_turn();
            peer.say(user("queued"));
            if stopped {
                peer.say(Say::Interrupt { request: "stop".into() });
            }
            let reply = json!({"jsonrpc": "2.0", "id": 3, "error": {"code": code, "message": "Invalid request"}});
            let out = frame(&mut peer, reply.clone());
            assert!(sent(&out).is_empty());
            assert!(
                matches!(out.as_slice(), [Out::Result { error: Some(text), interrupted, .. }, Out::Close]
                if text.contains("Invalid request") && *interrupted == stopped)
            );
            assert!(frame(&mut peer, reply).is_empty());
        }
    }

    // A stray error cannot terminate the prompt with a different numeric ID.
    let mut peer = in_turn();
    let stray = json!({"jsonrpc": "2.0", "id": 7, "error": {"code": -32600, "message": "Stray"}});
    assert!(frame(&mut peer, stray).is_empty());
    assert!(
        response(&mut peer, 3, json!({"stopReason": "end_turn"}))
            .iter()
            .any(|out| matches!(out, Out::Result { error: None, .. }))
    );
}

#[test]
fn null_preview_fields_do_not_erase_input_or_resolve_a_dispute() {
    let mut peer = in_turn();
    let raw_input = json!({"command": ["build", "a b"], "cwd": "/sample"});
    let content = json!([
        {"type": "diff", "path": "a.rs", "oldText": "before a", "newText": "after a"},
        {"type": "diff", "path": "b.rs", "oldText": "before b", "newText": "after b"}
    ]);
    let locations = json!([{"path": "a.rs"}, {"path": "b.rs"}]);
    update(
        &mut peer,
        json!({
            "sessionUpdate": "tool_call", "toolCallId": "build", "status": "pending",
            "title": "Build", "kind": "execute", "rawInput": raw_input, "content": content, "locations": locations
        }),
    );
    let nulls = json!({
        "sessionUpdate": "tool_call_update", "toolCallId": "build",
        "rawInput": null, "content": null, "locations": null, "title": null
    });
    update(&mut peer, nulls.clone());
    let bare = json!({"toolCallId": "build"});
    let out = frame(&mut peer, ask(json!("first"), bare.clone()));
    let input = approval_input(&out);
    assert_eq!(input["rawInput"], raw_input);
    assert_eq!(input["content"], content);
    assert_eq!(input["locations"], locations);
    assert_eq!(input["title"], "Build");
    let first = approval(&out);

    assert!(update(&mut peer, nulls.clone()).is_empty());
    let replacement = json!({"toolCallId": "build", "rawInput": {"command": ["check"]}});
    let out = frame(&mut peer, ask(json!("replacement"), replacement.clone()));
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Cancelled {request_id} if request_id == &first))
    );
    assert!(peer.say(allow(first, None)).is_empty());

    update(&mut peer, nulls.clone());
    assert_eq!(
        outcome(&frame(&mut peer, ask(json!("bare"), bare))),
        json!({"outcome": "cancelled"})
    );
    assert_eq!(
        outcome(&frame(&mut peer, ask(json!("null"), nulls))),
        json!({"outcome": "cancelled"})
    );
    let mut full = replacement;
    full["kind"] = json!("execute");
    full["title"] = json!("Build");
    full["content"] = content.clone();
    full["locations"] = locations;
    let out = frame(&mut peer, ask(json!("fresh"), full));
    assert_eq!(approval_input(&out)["rawInput"], json!({"command": ["check"]}));
    assert_eq!(approval_input(&out)["content"], content);
}
