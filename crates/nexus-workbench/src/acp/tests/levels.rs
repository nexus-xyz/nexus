use super::*;

fn reply(driver: &mut Driver, request: &Value, result: Value) -> Vec<Out> {
    driver.read(&json!({"jsonrpc": "2.0", "id": request["id"], "result": result}).to_string())
}

fn select_model(driver: &mut Driver, model: &str) -> Value {
    sent(&driver.say(Say::Model {
        request: model.into(),
        model: Some(model.into()),
    }))
    .remove(0)
}

fn select_default(driver: &mut Driver) -> Vec<Out> {
    driver.say(Say::Effort {
        request: "default-level".into(),
        effort: None,
    })
}

fn model_b() -> Value {
    json!({"configOptions": [
        {"id": "model", "type": "select", "currentValue": "model-b"},
        {
            "id": "thought_level", "category": "thought_level", "type": "select",
            "currentValue": "medium",
            "options": [{"value": "low"}, {"value": "medium"}]
        }
    ]})
}

#[test]
fn default_waiting_for_a_model_change_uses_the_new_models_level() {
    let mut driver = antigravity(&start());
    opened(&mut driver);
    let model = select_model(&mut driver, "model-b");
    assert!(select_default(&mut driver).is_empty());

    let out = reply(&mut driver, &model, model_b());
    let requests = sent(&out);
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["params"]["configId"], "thought_level");
    assert_eq!(requests[0]["params"]["value"], "medium");
    assert!(matches!(
        &driver.say(Say::Effort { request: "high".into(), effort: Some(Effort::High) })[..],
        [Out::Ack { request_id, error: Some(_) }] if request_id == "high"
    ));
}

#[test]
fn model_config_notification_supplies_levels_when_the_reply_has_none() {
    for before_reply in [true, false] {
        let mut driver = antigravity(&start());
        opened(&mut driver);
        let model = select_model(&mut driver, "model-b");
        let update = json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {"sessionId": SESSION, "update": {
                "sessionUpdate": "config_option_update", "configOptions": model_b()["configOptions"]
            }}
        });
        if before_reply {
            driver.read(&update.to_string());
        }
        reply(&mut driver, &model, json!({}));
        if !before_reply {
            driver.read(&update.to_string());
        }
        let requests = sent(&select_default(&mut driver));
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["params"]["value"], "medium");
    }
}

#[test]
fn a_model_refusal_rejects_all_held_levels_without_sending_them() {
    let mut driver = antigravity(&start());
    opened(&mut driver);
    let model = select_model(&mut driver, "model-b");
    assert!(
        driver
            .say(Say::Effort {
                request: "xhigh".into(),
                effort: Some(Effort::Xhigh),
            })
            .is_empty()
    );
    assert!(select_default(&mut driver).is_empty());
    let out = refuse_model(&mut driver, &model);

    assert!(sent(&out).is_empty());
    for expected in ["xhigh", "default-level"] {
        assert!(out.iter().any(|out| matches!(out,
            Out::Ack { request_id, error: Some(error) }
                if request_id == expected && error.contains("model change was refused")
        )));
    }
}

#[test]
fn default_on_a_model_without_thinking_levels_requires_no_rpc() {
    let mut driver = antigravity(&start());
    opened(&mut driver);
    let model = select_model(&mut driver, "model-b");
    assert!(select_default(&mut driver).is_empty());
    let out = reply(
        &mut driver,
        &model,
        json!({"configOptions": [
            {"id": "model", "currentValue": "model-b"}
        ]}),
    );
    assert!(sent(&out).is_empty());
    assert!(out.contains(&Out::Ack {
        request_id: "default-level".into(),
        error: None,
    }));
}

fn refuse_model(driver: &mut Driver, request: &Value) -> Vec<Out> {
    driver.read(
        &json!({
            "jsonrpc": "2.0", "id": request["id"],
            "error": {"code": -32602, "message": "No such model"}
        })
        .to_string(),
    )
}

fn pick_level(driver: &mut Driver, request: &str, effort: Effort) -> Vec<Out> {
    driver.say(Say::Effort {
        request: request.into(),
        effort: Some(effort),
    })
}

fn update_config(driver: &mut Driver, options: &Value) {
    assert!(
        driver
            .read(
                &json!({
                    "jsonrpc": "2.0", "method": "session/update",
                    "params": {"sessionId": SESSION, "update": {
                        "sessionUpdate": "config_option_update", "configOptions": options
                    }}
                })
                .to_string()
            )
            .is_empty()
    );
}

#[test]
fn model_answers_release_only_their_own_levels_in_either_order() {
    for newer_first in [false, true] {
        let mut driver = antigravity(&start());
        opened(&mut driver);
        let older = select_model(&mut driver, "model-b");
        assert!(pick_level(&mut driver, "older-level", Effort::Low).is_empty());
        let newer = select_model(&mut driver, "model-c");
        assert!(pick_level(&mut driver, "newer-level", Effort::High).is_empty());

        let (refused, accepted) = if newer_first {
            let accepted = reply(&mut driver, &newer, json!({}));
            (refuse_model(&mut driver, &older), accepted)
        } else {
            let refused = refuse_model(&mut driver, &older);
            (refused, reply(&mut driver, &newer, json!({})))
        };
        assert!(sent(&refused).is_empty());
        assert!(refused.iter().any(|out| matches!(out, Out::Ack {
            request_id, error: Some(error)
        } if request_id == "older-level" && error.contains("model change was refused"))));
        assert!(
            !refused
                .iter()
                .any(|out| matches!(out, Out::Ack { request_id, .. } if request_id == "newer-level"))
        );
        let [level]: [Value; 1] = sent(&accepted).try_into().expect("newer model's level");
        assert_eq!(level["params"]["value"], "high");
        assert_eq!(
            reply(&mut driver, &level, json!({})),
            [Out::Ack {
                request_id: "newer-level".into(),
                error: None
            }]
        );
        assert_eq!(driver.model.as_deref(), Some("model-c"));
    }
}

#[test]
fn absent_or_empty_level_options_at_open_are_unavailable() {
    for options in [
        json!([]),
        json!([{
            "id": "effort", "currentValue": "high", "options": []
        }]),
    ] {
        let mut driver = Driver::new(&start(), crate::harness::opencode::ACP_PROFILE);
        let init = sent(&driver.open()).remove(0);
        let new = sent(&reply(&mut driver, &init, json!({"protocolVersion": 1}))).remove(0);
        reply(
            &mut driver,
            &new,
            json!({"sessionId": SESSION, "configOptions": options}),
        );
        assert_eq!(
            select_default(&mut driver),
            [Out::Ack {
                request_id: "default-level".into(),
                error: None
            }]
        );
        assert!(matches!(&pick_level(&mut driver, "high", Effort::High)[..], [Out::Ack {
            request_id, error: Some(error)
        }] if request_id == "high" && error.contains("offers no thinking levels")));
    }
}

#[test]
fn a_level_override_cannot_become_the_default_after_an_empty_model_reply() {
    for config_in_reply in [false, true] {
        let mut driver = antigravity(&start());
        opened(&mut driver);
        let model = select_model(&mut driver, "model-b");
        reply(&mut driver, &model, json!({}));
        let [low]: [Value; 1] = sent(&pick_level(&mut driver, "low", Effort::Low))
            .try_into()
            .expect("low level");
        let mut config = model_b();
        config["configOptions"][1]["currentValue"] = json!("low");
        config["configOptions"][1]["options"] = json!([{"value": "low"}, {"value": "high"}]);
        let result = if config_in_reply { config.clone() } else { json!({}) };
        reply(&mut driver, &low, result);
        if !config_in_reply {
            update_config(&mut driver, &config["configOptions"]);
        }
        let [default]: [Value; 1] = sent(&select_default(&mut driver)).try_into().expect("fallback default");
        assert_eq!(default["params"]["value"], "high");
        assert!(matches!(
            &pick_level(&mut driver, "medium", Effort::Medium)[..],
            [Out::Ack { error: Some(_), .. }]
        ));
    }
}

#[test]
fn a_pending_model_uses_only_a_notification_that_names_it() {
    let mut driver = antigravity(&start());
    opened(&mut driver);
    let model = select_model(&mut driver, "model-b");
    assert!(select_default(&mut driver).is_empty());
    update_config(&mut driver, &model_b()["configOptions"]);

    let mut option_without_model = model_b()["configOptions"][1].clone();
    option_without_model["currentValue"] = json!("low");
    update_config(&mut driver, &json!([option_without_model]));

    let [default]: [Value; 1] = sent(&reply(&mut driver, &model, json!({})))
        .try_into()
        .expect("new model default");
    assert_eq!(default["params"]["value"], "medium");
}

#[test]
fn a_required_launch_model_refusal_reports_only_the_fatal_error() {
    let mut driver = antigravity(&Start {
        model: Some("model-b"),
        effort: Some(Effort::Low),
        ..start()
    });
    driver.required_launch_model = true;
    assert!(driver.prompt("hello".into(), vec![]).is_empty());
    let opening = sent(&opened(&mut driver));
    let model = opening.last().expect("model request");
    assert_eq!(model["params"]["configId"], "model");
    assert!(matches!(&refuse_model(&mut driver, model)[..], [
        Out::Event(WbEvent::Error { text, .. }), Out::Close
    ] if text == "Antigravity could not select this session's saved server model."));
    assert!(!driver.closed);
}
