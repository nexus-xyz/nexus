use super::*;

fn native(mode: PermissionMode) -> Option<&'static str> {
    match mode {
        PermissionMode::Plan => Some("plan"),
        PermissionMode::Default | PermissionMode::Auto | PermissionMode::BypassPermissions => Some("agent"),
        PermissionMode::AcceptEdits => None,
    }
}

fn value(mode: PermissionMode) -> Option<&'static str> {
    match mode {
        PermissionMode::Plan | PermissionMode::Default => Some("off"),
        PermissionMode::Auto => Some("auto"),
        PermissionMode::BypassPermissions => Some("on"),
        PermissionMode::AcceptEdits => None,
    }
}

fn profile() -> Profile {
    Profile {
        modes: Some(ModeMapping {
            native,
            requested: |mode, _| native(mode),
            observed: |mode| match mode {
                Some("agent") => Some(PermissionMode::Default),
                Some("plan") => Some(PermissionMode::Plan),
                _ => None,
            },
            at_start: |_, _| false,
            confirm_opening: true,
            accepts_unreported_opening: false,
            opening_notice: |_| None,
        }),
        mode_option: Some(ModeOption {
            option: "allow_all",
            value,
        }),
        auto: None,
        reports_auto_offered: false,
        ..ACP_PROFILE
    }
}

fn peer(mode: PermissionMode) -> (Driver, Value) {
    let mut driver = Driver::new(&Start { mode, ..start() }, profile());
    let init = sent(&driver.open()).remove(0);
    let request = sent(&result(&mut driver, &init, json!({"protocolVersion":1}))).remove(0);
    (driver, request)
}

fn config(value: &str) -> Value {
    json!({"configOptions":[{"id":"allow_all","currentValue":value}]})
}

fn opened(mode: &str, value: Option<&str>) -> Value {
    let mut reply = json!({"sessionId": SESSION, "modes":{"currentModeId":mode}});
    if let Some(value) = value {
        reply["configOptions"] = config(value)["configOptions"].clone();
    }
    reply
}

fn result(driver: &mut Driver, request: &Value, result: Value) -> Vec<Out> {
    driver.read(&json!({"jsonrpc":"2.0","id":request["id"],"result":result}).to_string())
}

fn refused(driver: &mut Driver, request: &Value) -> Vec<Out> {
    driver.read(
        &json!({
            "jsonrpc":"2.0","id":request["id"],"error":{"code":-32602,"message":"setting refused"}
        })
        .to_string(),
    )
}

fn user(driver: &mut Driver, text: &str) -> Vec<Out> {
    driver.say(Say::User {
        text: text.into(),
        images: vec![],
    })
}

fn setting(out: &[Out], method: &str, key: &str, value: &str) -> Value {
    assert_eq!(methods(out), [method]);
    let request = sent(out).remove(0);
    assert_eq!(request["params"][key], value);
    request
}

#[test]
fn the_first_prompt_waits_for_the_mode_and_option() {
    let (mut driver, open) = peer(PermissionMode::Plan);
    assert!(sent(&user(&mut driver, "held")).is_empty());
    let out = result(&mut driver, &open, opened("agent", Some("on")));
    let option = setting(&out, "session/set_config_option", "value", "off");
    let out = result(&mut driver, &option, config("off"));
    let mode = setting(&out, "session/set_mode", "modeId", "plan");
    let out = result(&mut driver, &mode, json!({}));
    assert_eq!(methods(&out), ["session/prompt"]);
}

#[test]
fn a_missing_refused_or_different_option_closes_before_the_first_prompt() {
    for reply in [None, Some(json!({})), Some(config("on"))] {
        let (mut driver, open) = peer(PermissionMode::Default);
        user(&mut driver, "booked");
        let out = result(&mut driver, &open, opened("agent", Some("off")));
        let option = setting(&out, "session/set_config_option", "value", "off");
        let out = match reply {
            None => refused(&mut driver, &option),
            Some(reply) => result(&mut driver, &option, reply),
        };
        assert!(sent(&out).is_empty());
        assert!(out.contains(&Out::Close));
    }
    for opening in [opened("agent", None), opened("autopilot", Some("on"))] {
        let (mut driver, open) = peer(PermissionMode::Default);
        user(&mut driver, "booked");
        let out = result(&mut driver, &open, opening);
        assert!(sent(&out).is_empty());
        assert!(out.contains(&Out::Close));
    }
}

#[test]
fn a_refused_second_step_keeps_the_stricter_mode_and_releases_messages_in_order() {
    let (mut driver, open) = peer(PermissionMode::BypassPermissions);
    let out = result(&mut driver, &open, opened("agent", Some("off")));
    let option = setting(&out, "session/set_config_option", "value", "on");
    assert!(sent(&result(&mut driver, &option, config("on"))).is_empty());

    let out = driver.say(Say::Mode {
        request: "change".into(),
        mode: PermissionMode::Plan,
    });
    let option = setting(&out, "session/set_config_option", "value", "off");
    assert!(sent(&user(&mut driver, "first")).is_empty());
    assert!(sent(&user(&mut driver, "second")).is_empty());
    let out = result(&mut driver, &option, config("off"));
    let mode = setting(&out, "session/set_mode", "modeId", "plan");
    let out = refused(&mut driver, &mode);
    assert!(out.contains(&Out::Observe(json!({"permissions":"default"}))));
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Ack { request_id, error: Some(_) } if request_id == "change"))
    );
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Event(WbEvent::Notice { text, .. }) if text.contains("default mode")))
    );
    let first = setting(&out, "session/prompt", "sessionId", SESSION);
    assert_eq!(
        first.pointer("/params/prompt/0/text").and_then(Value::as_str),
        Some("first")
    );
    let out = result(&mut driver, &first, json!({"stopReason":"end_turn"}));
    let second = setting(&out, "session/prompt", "sessionId", SESSION);
    assert_eq!(
        second.pointer("/params/prompt/0/text").and_then(Value::as_str),
        Some("second")
    );
}

#[test]
fn a_live_downgrade_waits_for_the_current_turn_and_closes_if_refused() {
    let (mut driver, open) = peer(PermissionMode::BypassPermissions);
    let out = result(&mut driver, &open, opened("agent", Some("off")));
    let option = setting(&out, "session/set_config_option", "value", "on");
    result(&mut driver, &option, config("on"));

    let out = user(&mut driver, "active");
    let active = setting(&out, "session/prompt", "sessionId", SESSION);
    assert!(
        sent(&driver.say(Say::Mode {
            request: "change".into(),
            mode: PermissionMode::Default
        }))
        .is_empty()
    );
    assert!(sent(&user(&mut driver, "queued")).is_empty());
    let out = result(&mut driver, &active, json!({"stopReason":"end_turn"}));
    let option = setting(&out, "session/set_config_option", "value", "off");
    let out = refused(&mut driver, &option);
    assert!(sent(&out).is_empty());
    assert!(out.contains(&Out::Close));
}

#[test]
fn a_refused_option_restores_the_native_mode_if_the_first_step_loosened_it() {
    let (mut driver, open) = peer(PermissionMode::Plan);
    let out = result(&mut driver, &open, opened("plan", Some("off")));
    let option = setting(&out, "session/set_config_option", "value", "off");
    result(&mut driver, &option, config("off"));

    let out = driver.say(Say::Mode {
        request: "change".into(),
        mode: PermissionMode::Auto,
    });
    let native = setting(&out, "session/set_mode", "modeId", "agent");
    let out = result(&mut driver, &native, json!({}));
    let option = setting(&out, "session/set_config_option", "value", "auto");
    assert!(sent(&user(&mut driver, "held")).is_empty());
    let out = refused(&mut driver, &option);
    let native = setting(&out, "session/set_mode", "modeId", "plan");
    let out = result(&mut driver, &native, json!({}));
    assert!(out.contains(&Out::Observe(json!({"permissions":"plan"}))));
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Ack { request_id, error: Some(_) } if request_id == "change"))
    );
    assert_eq!(methods(&out), ["session/prompt"]);
}

#[test]
fn an_unconfirmed_live_change_rejects_queued_setting_requests_before_closing() {
    let (mut driver, open) = peer(PermissionMode::Default);
    let out = result(&mut driver, &open, opened("agent", Some("off")));
    let option = setting(&out, "session/set_config_option", "value", "off");
    result(&mut driver, &option, config("off"));

    let out = driver.say(Say::Mode {
        request: "first".into(),
        mode: PermissionMode::Auto,
    });
    let option = setting(&out, "session/set_config_option", "value", "auto");
    assert!(
        sent(&driver.say(Say::Mode {
            request: "second".into(),
            mode: PermissionMode::BypassPermissions
        }))
        .is_empty()
    );
    let out = result(&mut driver, &option, config("on"));
    assert!(sent(&out).is_empty());
    assert!(out.contains(&Out::Close));
    for id in ["first", "second"] {
        assert!(
            out.iter()
                .any(|out| matches!(out, Out::Ack { request_id, error: Some(_) } if request_id == id))
        );
    }
}
