use super::*;

#[test]
fn context_updates_survive_load_and_do_not_start_or_acknowledge_a_turn() {
    let mut driver = test_context_usage_driver(true);
    let init = sent(&driver.open()).remove(0);
    let load = sent(&reply(&mut driver, &init, json!({"protocolVersion":1}))).remove(0);
    assert_eq!(load["method"], "session/load");

    assert!(reading(&mut driver, "other-session", json!(999), 999).is_empty());
    assert!(reading(&mut driver, SESSION, json!(70), 100).is_empty());
    let opened = reply(&mut driver, &load, json!({}));
    assert!(opened.contains(&Out::ContextUsage {
        used: Some(70),
        size: Some(100)
    }));
    assert!(
        opened
            .iter()
            .all(|out| matches!(out, Out::Init { .. } | Out::ContextUsage { .. }))
    );
    assert_eq!(
        reading(&mut driver, SESSION, json!("unavailable"), 200),
        [Out::ContextUsage {
            used: None,
            size: Some(200)
        }]
    );
    assert!(!driver.own_turn);

    let prompt = driver.say(Say::User {
        text: "one".into(),
        images: vec![],
    });
    assert_eq!(methods(&prompt), ["session/prompt"]);
    assert_eq!(
        reading(&mut driver, SESSION, json!(18), 200),
        [Out::ContextUsage {
            used: Some(18),
            size: Some(200)
        }]
    );
    assert_eq!(driver.prompted.as_deref(), Some("one"));
}

fn reading(driver: &mut Driver, session: &str, used: Value, size: u64) -> Vec<Out> {
    driver.read(
        &json!({
            "jsonrpc":"2.0","method":"session/update","params":{"sessionId":session,"update":{
                "sessionUpdate":"usage_update","used":used,"size":size
            }}
        })
        .to_string(),
    )
}

fn reply(driver: &mut Driver, request: &Value, result: Value) -> Vec<Out> {
    driver.read(&json!({"jsonrpc":"2.0","id":request["id"],"result":result}).to_string())
}

#[test]
fn a_before_open_reading_applies_only_to_the_confirmed_session() {
    for confirmed in [SESSION, "another"] {
        let mut driver = test_context_usage_driver(false);
        let init = sent(&driver.open()).remove(0);
        let open = sent(&reply(&mut driver, &init, json!({"protocolVersion":1}))).remove(0);
        assert!(reading(&mut driver, SESSION, json!(19), 200).is_empty());
        let out = reply(&mut driver, &open, json!({"sessionId":confirmed}));
        let reading = Out::ContextUsage {
            used: Some(19),
            size: Some(200),
        };
        assert_eq!(out.contains(&reading), confirmed == SESSION);
        assert!(!out.iter().any(|out| matches!(out, Out::Result { .. } | Out::Event(_))));
    }
}

#[test]
fn a_legacy_profile_keeps_its_window_and_prompt_usage_on_new_and_load() {
    for (resume, expected_window) in [(false, Some(90)), (true, None)] {
        let mut driver = Driver::new(
            &Start {
                resume,
                native_id: SESSION,
                ..start()
            },
            ACP_PROFILE,
        );
        let init = sent(&driver.open()).remove(0);
        let out = reply(&mut driver, &init, json!({"protocolVersion":1}));
        assert_eq!(methods(&out), [if resume { "session/load" } else { "session/new" }]);
        assert!(reading(&mut driver, SESSION, json!(35), 90).is_empty());
        let out = reply(&mut driver, &sent(&out)[0], json!({"sessionId":SESSION}));
        assert!(matches!(out.as_slice(), [Out::Init { native_id, .. }] if native_id == SESSION));

        let out = driver.say(Say::User {
            text: "hello".into(),
            images: vec![],
        });
        assert_eq!(methods(&out), ["session/prompt"]);
        let out = reply(
            &mut driver,
            &sent(&out)[0],
            json!({
                "stopReason":"end_turn","usage":{"inputTokens":70,"outputTokens":10}
            }),
        );
        assert!(matches!(out.as_slice(), [
            Out::Taken { .. },
            Out::Call { usage: Usage { input_tokens: 70, output_tokens: 10, .. }, .. },
            Out::Result { context_window, .. },
        ] if *context_window == expected_window));
    }
}
