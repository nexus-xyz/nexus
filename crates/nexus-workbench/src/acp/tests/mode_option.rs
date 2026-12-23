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
            listed_only: false,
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

pub(crate) fn ready(mode: PermissionMode) -> Driver {
    let (mut driver, open) = peer(mode);
    let out = result(
        &mut driver,
        &open,
        opened(native(mode).expect("supported test mode"), Some("off")),
    );
    let wanted = value(mode).expect("supported test option");
    let option = setting(&out, "session/set_config_option", "value", wanted);
    assert!(sent(&result(&mut driver, &option, config(wanted))).is_empty());
    driver
}

fn mode(driver: &mut Driver, request: &str, mode: PermissionMode) -> Vec<Out> {
    driver.say(Say::Mode {
        request: request.into(),
        mode,
    })
}

fn update(driver: &mut Driver, update: Value) -> Vec<Out> {
    driver.read(
        &json!({
            "jsonrpc":"2.0","method":"session/update","params":{"sessionId":SESSION,"update":update}
        })
        .to_string(),
    )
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
fn a_partly_applied_tightening_stops_before_releasing_queued_messages() {
    let mut driver = ready(PermissionMode::BypassPermissions);
    let out = mode(&mut driver, "change", PermissionMode::Plan);
    let option = setting(&out, "session/set_config_option", "value", "off");
    assert!(sent(&user(&mut driver, "first")).is_empty());
    assert!(sent(&user(&mut driver, "second")).is_empty());
    let out = result(&mut driver, &option, config("off"));
    let mode = setting(&out, "session/set_mode", "modeId", "plan");
    let out = refused(&mut driver, &mode);
    assert!(sent(&out).is_empty());
    assert!(out.contains(&Out::Close));
    assert!(!out.iter().any(|out| matches!(out, Out::Ack { .. })));
}

#[test]
fn confirmed_mode_changes_release_queued_messages_in_order() {
    let mut driver = ready(PermissionMode::Default);
    let out = mode(&mut driver, "change", PermissionMode::Auto);
    let option = setting(&out, "session/set_config_option", "value", "auto");
    assert!(sent(&user(&mut driver, "first")).is_empty());
    assert!(sent(&user(&mut driver, "second")).is_empty());
    let out = result(&mut driver, &option, config("auto"));
    let first = setting(&out, "session/prompt", "sessionId", SESSION);
    assert_eq!(first["params"]["prompt"][0]["text"], "first");
    let out = result(&mut driver, &first, json!({"stopReason":"end_turn"}));
    let second = setting(&out, "session/prompt", "sessionId", SESSION);
    assert_eq!(second["params"]["prompt"][0]["text"], "second");
}

#[test]
fn a_live_downgrade_applies_during_a_turn_and_holds_the_next_prompt() {
    let mut driver = ready(PermissionMode::BypassPermissions);
    let active = setting(&user(&mut driver, "active"), "session/prompt", "sessionId", SESSION);
    let out = mode(&mut driver, "change", PermissionMode::Default);
    let option = setting(&out, "session/set_config_option", "value", "off");
    assert!(sent(&user(&mut driver, "queued")).is_empty());
    assert!(sent(&result(&mut driver, &active, json!({"stopReason":"end_turn"}))).is_empty());
    let out = result(&mut driver, &option, config("off"));
    assert_eq!(methods(&out), ["session/prompt"]);
}

#[test]
fn a_refused_option_restores_the_native_mode_if_the_first_step_loosened_it() {
    let mut driver = ready(PermissionMode::Plan);

    let out = mode(&mut driver, "change", PermissionMode::Auto);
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
fn an_unconfirmed_live_change_leaves_mode_requests_unanswered() {
    let mut driver = ready(PermissionMode::Default);

    let out = mode(&mut driver, "first", PermissionMode::Auto);
    let option = setting(&out, "session/set_config_option", "value", "auto");
    assert!(sent(&mode(&mut driver, "second", PermissionMode::BypassPermissions)).is_empty());
    let out = result(&mut driver, &option, config("on"));
    assert!(sent(&out).is_empty());
    assert!(out.contains(&Out::Close));
    assert!(!out.iter().any(|out| matches!(out, Out::Ack { .. })));
}

#[test]
fn stopping_an_agent_turn_preserves_the_prompt_waiting_for_a_mode_change() {
    let mut driver = ready(PermissionMode::Default);
    update(
        &mut driver,
        json!({"sessionUpdate":"agent_message_chunk","content":{"text":"background"}}),
    );
    let out = mode(&mut driver, "change", PermissionMode::Auto);
    let option = setting(&out, "session/set_config_option", "value", "auto");
    driver.waiting.push_back(("queued".into(), vec![]));
    let out = driver.say(Say::Interrupt { request: "stop".into() });
    assert_eq!(methods(&out), ["session/cancel"]);
    assert_eq!(
        out.iter()
            .filter(|out| matches!(out, Out::Result { interrupted: true, .. }))
            .count(),
        1
    );
    let out = result(&mut driver, &option, config("auto"));
    let prompt = setting(&out, "session/prompt", "sessionId", SESSION);
    assert_eq!(prompt["params"]["prompt"][0]["text"], "queued");
}

#[test]
fn a_stricter_update_is_kept_and_a_looser_update_cancels_before_closing() {
    let mut driver = ready(PermissionMode::Auto);
    let out = user(&mut driver, "active");
    assert_eq!(methods(&out), ["session/prompt"]);
    let update_option = |value: &str| {
        let mut event = config(value);
        event["sessionUpdate"] = json!("config_option_update");
        event
    };
    assert_eq!(
        update(&mut driver, update_option("off")),
        [Out::Observe(json!({"permissions":"default"}))]
    );

    let approval = json!({
        "jsonrpc":"2.0","id":"ask","method":"session/request_permission","params":{
            "sessionId":SESSION,"toolCall":{"toolCallId":"tool","title":"test"},
            "options":[{"kind":"allow_once","optionId":"allow","name":"Allow"}]
        }
    });
    let out = driver.read(&approval.to_string());
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Event(WbEvent::Approval { .. })))
    );
    let out = update(&mut driver, update_option("on"));
    assert_eq!(methods(&out), ["session/cancel", r#"answer "ask""#]);
    assert_eq!(sent(&out)[1]["result"]["outcome"]["outcome"], "cancelled");
    assert!(matches!(out.last(), Some(Out::Close)));
}

#[test]
fn model_and_effort_replies_cannot_silently_loosen_permissions() {
    for change in [
        Say::Model {
            request: "model".into(),
            model: Some("next".into()),
        },
        effort(),
    ] {
        let mut driver = ready(PermissionMode::Default);
        update(&mut driver, level_update("off"));
        let reply_to = sent(&driver.say(change)).remove(0);
        let out = result(&mut driver, &reply_to, config("on"));
        assert!(out.contains(&Out::Close));
        assert!(!out.iter().any(|out| matches!(out, Out::Ack { error: None, .. })));
    }
}

#[test]
fn a_stricter_report_also_applies_the_effort_options_in_its_snapshot() {
    let mut driver = ready(PermissionMode::Auto);
    assert_eq!(
        update(&mut driver, level_update("off")),
        [Out::Observe(json!({"permissions":"default"}))]
    );
    setting(&driver.say(effort()), "session/set_config_option", "value", "high");
}

fn effort() -> Say {
    Say::Effort {
        request: "effort".into(),
        effort: Some(Effort::High),
    }
}

fn level_update(allow: &str) -> Value {
    json!({"sessionUpdate":"config_option_update","configOptions":[
        {"id":"allow_all","currentValue":allow},
        {"id":"thought_level","currentValue":"high","options":[{"value":"high"}]}
    ]})
}

#[test]
fn an_unavailable_opening_effort_cannot_release_the_first_prompt() {
    let mut driver = Driver::new(
        &Start {
            mode: PermissionMode::Plan,
            effort: Some(Effort::High),
            ..start()
        },
        profile(),
    );
    let init = sent(&driver.open()).remove(0);
    let open = sent(&result(&mut driver, &init, json!({"protocolVersion":1}))).remove(0);
    user(&mut driver, "waiting");
    let mut reply = opened("agent", Some("on"));
    reply["configOptions"]
        .as_array_mut()
        .expect("opening configuration")
        .push(json!({
            "id":"thought_level","currentValue":"low","options":[{"value":"low"}]
        }));
    let out = result(&mut driver, &open, reply);
    let option = setting(&out, "session/set_config_option", "value", "off");
    let out = result(&mut driver, &option, config("off"));
    let native = setting(&out, "session/set_mode", "modeId", "plan");
    assert_eq!(methods(&result(&mut driver, &native, json!({}))), ["session/prompt"]);
}

#[test]
fn a_mode_update_that_reverts_before_acknowledgement_stops_the_turn() {
    let mut driver = ready(PermissionMode::BypassPermissions);
    assert_eq!(methods(&user(&mut driver, "active")), ["session/prompt"]);
    let out = mode(&mut driver, "tighten", PermissionMode::Plan);
    let option = setting(&out, "session/set_config_option", "value", "off");
    let out = result(&mut driver, &option, config("off"));
    let native = setting(&out, "session/set_mode", "modeId", "plan");
    let native_update = |id| json!({"sessionUpdate":"current_mode_update","currentModeId":id});
    assert!(update(&mut driver, native_update("plan")).is_empty());
    let out = update(&mut driver, native_update("agent"));
    assert_eq!(methods(&out), ["session/cancel"]);
    assert!(out.contains(&Out::Close));
    assert!(result(&mut driver, &native, json!({})).is_empty());
}

#[test]
fn a_failed_confirmation_closes_even_when_the_cached_tightening_matches() {
    let mut driver = ready(PermissionMode::Default);
    let out = mode(&mut driver, "tighten", PermissionMode::Plan);
    let native = setting(&out, "session/set_mode", "modeId", "plan");
    let out = result(&mut driver, &native, json!({}));
    let option = setting(&out, "session/set_config_option", "value", "off");
    let out = refused(&mut driver, &option);
    assert!(out.contains(&Out::Close));
    assert!(out.iter().all(|out| !matches!(out, Out::Ack { .. })));
}

#[test]
fn a_failed_loosening_rollback_rejects_only_the_failed_request() {
    let mut driver = ready(PermissionMode::Plan);
    let out = mode(&mut driver, "loosen", PermissionMode::BypassPermissions);
    let native = setting(&out, "session/set_mode", "modeId", "agent");
    let out = result(&mut driver, &native, json!({}));
    let option = setting(&out, "session/set_config_option", "value", "on");
    assert!(mode(&mut driver, "newer", PermissionMode::Default).is_empty());
    let out = refused(&mut driver, &option);
    let restore = setting(&out, "session/set_mode", "modeId", "plan");
    let out = refused(&mut driver, &restore);
    assert!(out.contains(&Out::Close));
    assert_eq!(
        out.iter()
            .filter_map(|out| match out {
                Out::Ack {
                    request_id,
                    error: Some(_),
                } => Some(request_id.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        ["loosen"],
    );
}

#[test]
fn a_complete_snapshot_missing_permissions_closes_the_session() {
    let mut driver = ready(PermissionMode::Default);
    let out = update(
        &mut driver,
        json!({"sessionUpdate":"config_option_update","configOptions":[]}),
    );
    assert!(out.contains(&Out::Close));

    let mut driver = ready(PermissionMode::Default);
    let request = sent(&driver.say(Say::Model {
        request: "model".into(),
        model: Some("next".into()),
    }))
    .remove(0);
    let out = result(
        &mut driver,
        &request,
        json!({"configOptions":[{"id":"model","currentValue":"next"}]}),
    );
    assert!(out.contains(&Out::Close));
}
