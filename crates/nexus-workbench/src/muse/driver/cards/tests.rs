use super::*;

fn request(d: &mut Driver, method: &str, params: Value) -> Vec<Out> {
    let out = read(
        d,
        json!({"jsonrpc":"2.0","id":"native-request","method":method,"params":params}),
    );
    assert_eq!(
        wires(&out)[0],
        json!({"jsonrpc":"2.0","id":"native-request","result":{}})
    );
    out
}

fn approval(turn: &Value) -> Value {
    json!({
        "sessionId": SID, "turnId": turn, "approvalId": "a", "itemId": "i",
        "toolName": "bash", "rawArgs": "{\"command\":\"printf hi\",\"cwd\":\"/project\"}",
        "currentRequirementId": {"approvalId":"a","sourceIndex":0},
        "availableChoices": [
            {"choiceId":"saved","decision":"approvedPolicyAmendment","scope":"localPersistent"},
            {"choiceId":"once-id","decision":"approved","scope":"once"},
            {"choiceId":"session-id","decision":"approvedForSession","scope":"session"},
            {"choiceId":"no-id","decision":"abort","scope":"once","acceptsFeedback":true}
        ]
    })
}

fn allow(id: &str, remember: Option<Value>, answers: Option<Value>) -> Say {
    Say::Allow {
        request_id: id.into(),
        input: Value::Null,
        remember,
        answers: answers.map(|answers| answers.as_object().expect("answer map").clone()),
    }
}

fn deny(id: &str) -> Say {
    Say::Deny {
        request_id: id.into(),
        message: Some("Use the sample.".into()),
    }
}

fn child(mut params: Value) -> Value {
    params["subagentOrigin"] = json!({"subagentId":"child"});
    params
}

fn question(turn: &Value, mode: &str) -> Value {
    json!({"sessionId":SID,"turnId":turn,"userInputId":"q","questions":[
        {"id":"color","question":"Which color?","options":[{"label":"Red"},{"label":"Blue"}],"selection":{"mode":mode}}
    ]})
}

fn fail(d: &mut Driver, cmd: &Value, kind: &str) -> Vec<Out> {
    read(
        d,
        json!({"jsonrpc":"2.0","id":cmd["id"],"error":{"code":-32030,"message":"Rejected","data":{"kind":kind}}}),
    )
}

#[test]
fn approval_uses_the_real_input_and_offered_choice() {
    for (answer, choice) in [
        (allow("approval/a/0", None, None), "once-id"),
        (
            allow("approval/a/0", Some(json!("acceptForSession")), None),
            "session-id",
        ),
        (deny("approval/a/0"), "deny-id"),
    ] {
        let mut d = live();
        let lead = person_turn(&mut d);
        let mut params = approval(id(&lead));
        params["availableChoices"]
            .as_array_mut()
            .expect("approval choices")
            .push(json!({"choiceId":"deny-id","decision":"denied","scope":"once"}));
        let out = request(&mut d, "approval/request", params.clone());
        let [
            Out::Reply(_),
            Out::Event(WbEvent::Approval {
                tool,
                input,
                suggestions,
                ..
            }),
        ] = out.as_slice()
        else {
            panic!("expected a card");
        };
        assert_eq!(tool, "bash");
        assert_eq!(input, &json!({"command":"printf hi","cwd":"/project"}));
        assert_eq!(
            (suggestions[0].kind.as_str(), suggestions[0].raw.as_str()),
            ("acceptForSession", Some("acceptForSession"))
        );
        let out = d.say(answer);
        let cmd = &wires(&out)[0];
        assert_eq!(cmd["params"]["choiceId"], choice);
        assert_eq!(cmd["params"]["requirementId"], params["currentRequirementId"]);
        assert!(cmd["params"]["feedback"].is_null());
        assert_eq!(
            out.iter().any(|out| matches!(out, Out::Event(WbEvent::Notice { .. }))),
            choice == "deny-id"
        );
        assert_eq!(request(&mut d, "approval/request", params).len(), 1);
    }
}

#[test]
fn persistent_only_approvals_stop_once_or_close_for_a_child() {
    for child_request in [false, true] {
        let mut d = live();
        let lead = person_turn(&mut d);
        let mut params = approval(id(&lead));
        params["availableChoices"] = json!([params["availableChoices"][0]]);
        if child_request {
            let out = request(&mut d, "approval/request", child(params));
            assert!(matches!(
                out.as_slice(),
                [Out::Reply(_), Out::Event(WbEvent::Error { .. }), Out::Close]
            ));
        } else {
            let out = request(&mut d, "approval/request", params.clone());
            let interrupt = &wires(&out)[1];
            assert_eq!(interrupt["method"], "turn/interrupt");
            params["currentRequirementId"]["sourceIndex"] = json!(1);
            assert_eq!(wires(&request(&mut d, "approval/request", params)).len(), 1);
            assert!(wires(&stop(&mut d)).is_empty());
        }
        assert!(d.say(allow("approval/a/0", Some(json!("saved")), None)).is_empty());
    }
}

#[test]
fn wrong_turn_requests_leave_the_approval_eligible_and_cancel_the_question() {
    let mut d = live();
    let turn = json!("future-turn");
    let params = approval(&turn);
    assert!(matches!(
        request(&mut d, "approval/request", params.clone()).as_slice(),
        [Out::Reply(_), Out::Event(WbEvent::Notice { .. })]
    ));
    let out = request(&mut d, "userInput/request", question(&turn, "single"));
    assert_eq!(wires(&out)[1]["method"], "userInput/cancel");
    started(&mut d, &turn);
    assert!(matches!(
        request(&mut d, "approval/request", params).as_slice(),
        [Out::Reply(_), Out::Event(WbEvent::Approval { .. })]
    ));
}

#[test]
fn later_requirements_and_settlement_make_old_answers_inert() {
    let mut d = live();
    let lead = person_turn(&mut d);
    let mut params = approval(id(&lead));
    request(&mut d, "approval/request", params.clone());
    params["currentRequirementId"]["sourceIndex"] = json!(1);
    let out = request(&mut d, "approval/request", params);
    assert!(
        matches!(out.as_slice(), [Out::Reply(_), Out::Cancelled { request_id }, Out::Event(WbEvent::Approval { .. })] if request_id == "approval/a/0")
    );
    assert!(d.say(deny("approval/a/0")).is_empty());
    let cmd = &wires(&d.say(deny("approval/a/1")))[0];
    assert_eq!(cmd["params"]["feedback"], "Use the sample.");
    event(&mut d, "approval/resolved", json!({"approvalId":"a"}));
    assert!(fail(&mut d, cmd, "invalidParams").is_empty());
}

#[test]
fn card_errors_stop_only_when_the_request_is_still_waiting() {
    for kind in [
        "approvalAlreadyResolved",
        "approvalNotFound",
        "approvalRequirementStale",
        "invalidParams",
    ] {
        let mut d = live();
        let lead = person_turn(&mut d);
        request(&mut d, "approval/request", approval(id(&lead)));
        let cmd = &wires(&d.say(deny("approval/a/0")))[0];
        let out = fail(&mut d, cmd, kind);
        if kind == "invalidParams" {
            assert_eq!(wires(&out)[0]["method"], "turn/interrupt");
        } else {
            assert!(out.is_empty());
        }
    }
    for (method, params, answer) in [
        ("approval/request", approval(&json!("child-turn")), deny("approval/a/0")),
        (
            "userInput/request",
            question(&json!("child-turn"), "single"),
            allow("question/q/0", None, Some(json!({"color":["Red"]}))),
        ),
    ] {
        let mut d = live();
        request(&mut d, method, child(params));
        let cmd = &wires(&d.say(answer))[0];
        assert!(matches!(
            fail(&mut d, cmd, "invalidParams").as_slice(),
            [Out::Event(WbEvent::Error { .. }), Out::Close]
        ));
    }
}

#[test]
fn questions_answer_or_cancel_with_a_visible_reason() {
    for (mode, values, key, expected) in [
        ("single", json!(["Red"]), "selectedLabel", json!("Red")),
        (
            "multiple",
            json!(["Red", "Blue"]),
            "selectedLabels",
            json!(["Red", "Blue"]),
        ),
        ("single", json!(["Mauve"]), "freeText", json!("Mauve")),
    ] {
        let mut d = live();
        let lead = person_turn(&mut d);
        let mut params = question(id(&lead), mode);
        if mode == "multiple" {
            params["questions"][0]["selection"]["maxSelections"] = json!(3);
        }
        request(&mut d, "userInput/request", params);
        let out = d.say(allow("question/q/0", None, Some(json!({"color":values}))));
        let cmd = &wires(&out)[0];
        assert_eq!(cmd["method"], "userInput/answer");
        let answer = &cmd["params"]["answers"][0];
        assert_eq!(answer[key], expected);
        let out = fail(&mut d, cmd, "userInputAnswerInvalid");
        assert!(matches!(&out[0], Out::Event(WbEvent::Notice { .. })));
        let cancel = &wires(&out)[0];
        assert_eq!(cancel["method"], "userInput/cancel");
        assert!(fail(&mut d, cancel, "userInputAlreadySettled").is_empty());
    }
    let mut d = live();
    let lead = person_turn(&mut d);
    request(&mut d, "userInput/request", question(id(&lead), "single"));
    let cancel = &wires(&d.say(deny("question/q/0")))[0];
    assert_eq!(cancel["params"]["reason"], "The question was not answered.");
    let mut malformed = question(id(&lead), "multiple");
    malformed["userInputId"] = json!("malformed");
    malformed["questions"][0]["selection"]["minSelections"] = json!("1");
    let out = request(&mut d, "userInput/request", malformed);
    assert_eq!(wires(&out)[1]["method"], "userInput/cancel");
}

/// Muse Code reads each answer by the question's id, and drops them all when one is missing. So a partial answer must be
/// refused before it gets here (`nexus_protocol::prompt_events::unfit_answers`).
#[test]
fn a_question_card_answers_each_question_by_its_id_or_none() {
    let told = |given: Option<Value>| {
        let mut d = live();
        let lead = person_turn(&mut d);
        let mut params = question(id(&lead), "single");
        let more = json!({"id":"size","question":"Which size?","options":[{"label":"Red"},{"label":"Big"}],
            "selection":{"mode":"single"}});
        params["questions"].as_array_mut().expect("questions").push(more);
        let out = request(&mut d, "userInput/request", params);
        let input = out.iter().find_map(|out| match out {
            Out::Event(WbEvent::Approval { input, .. }) => Some(input.clone()),
            _ => None,
        });
        let input = input.expect("a card");
        let given = given.map(|given| serde_json::from_value(given).expect("answers"));
        let unfit = given
            .as_ref()
            .and_then(|given| nexus_protocol::prompt_events::unfit_answers(&input, given));
        let answers = crate::session_commands::answers(&input, given.as_ref(), "Red");
        let out = d.say(allow("question/q/0", None, Some(Value::Object(answers))));
        (wires(&out)[0].clone(), unfit)
    };
    let (sent, unfit) = told(None);
    let both = json!([{"questionId":"color","selectedLabel":"Red"},{"questionId":"size","selectedLabel":"Red"}]);
    assert_eq!((&sent["params"]["answers"], unfit), (&both, None), "one text for all");
    let (sent, unfit) = told(Some(json!({"color": ["Blue"], "size": ["Big"]})));
    let each = json!([{"questionId":"color","selectedLabel":"Blue"},{"questionId":"size","selectedLabel":"Big"}]);
    assert_eq!((&sent["params"]["answers"], unfit), (&each, None));
    let (sent, unfit) = told(Some(json!({"color": ["Blue"]})));
    assert_eq!(
        sent["method"], "userInput/cancel",
        "Muse Code would lose the first answer too"
    );
    assert_eq!(unfit.as_deref(), Some("The question \"size\" has no answer."));
}

#[tokio::test]
async fn a_background_approval_crosses_lead_turns_without_opening_one() {
    use crate::{
        Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench,
        store::{Store, test_record},
    };
    use std::sync::Arc;

    struct Quiet;
    impl Host for Quiet {
        fn launch(&self, _: LaunchRequest) -> futures::future::BoxFuture<'static, crate::Result<Launch>> {
            Box::pin(async { panic!("this test does not launch an agent") })
        }
        fn ended(&self, _: String, _: ProcessEnd) -> futures::future::BoxFuture<'static, bool> {
            Box::pin(async { true })
        }
        fn price(&self, _: &str, _: &crate::event::Usage) -> Option<f64> {
            None
        }
        fn emit(&self, _: Emit) {}
    }
    let store = Store::in_memory().expect("store");
    let mut record = test_record("t", "scope-a");
    record.summary.agent = SessionAgent::Muse;
    store.insert_thread(&record).expect("session");
    let wb = Workbench::new(
        store,
        Arc::new(Quiet),
        Config {
            scope: "scope-a".into(),
            ..Config::default()
        },
    )
    .expect("workbench");
    let (mut run, mut input) = crate::test_live::test_live(live());
    Arc::get_mut(&mut run).expect("only test owns the run").agent = SessionAgent::Muse;
    run.state().initialized = true;
    wb.inner.live.lock().expect("runs").insert("t".into(), run.clone());
    let apply = |frame: Value| {
        let out = run.protocol().read(&frame.to_string());
        wb.outs("t", &run, out).expect("workbench handles the frame");
    };

    let params = child(approval(&json!("child-turn")));
    apply(json!({"jsonrpc":"2.0","id":"native-request","method":"approval/request","params":params}));
    assert!(!run.state().has_open_turn());
    assert_eq!(run.state().pending["approval/a/0"].owner.as_deref(), Some("child"));

    apply(wire::notification(
        "turn/started",
        Some(json!({"sessionId":SID,"turnId":"lead-turn"})),
    ));
    assert!(run.state().has_open_turn());
    let mut lead = approval(&json!("lead-turn"));
    lead["approvalId"] = json!("lead");
    lead["currentRequirementId"]["approvalId"] = json!("lead");
    apply(json!({"jsonrpc":"2.0","id":"lead-request","method":"approval/request","params":lead}));
    assert_eq!(wb.open_prompts("t").expect("both cards").len(), 2);
    run.tell(Say::Interrupt { request: "stop".into() });
    apply(wire::notification(
        "turn/completed",
        Some(json!({
            "sessionId":SID,"turnId":"lead-turn","terminal":"cancelled"
        })),
    ));
    assert!(!run.state().has_open_turn());
    assert_eq!(wb.open_prompts("t").expect("open prompts").len(), 1);
    wb.approve("t", "approval/a/0", crate::event::Decision::Deny, None, None, None)
        .expect("answer the card");
    let commands = std::iter::from_fn(|| input.try_recv().ok()).filter_map(|input| match input {
        crate::Input::Line(line) => serde_json::from_str::<Value>(&line).ok(),
        _ => None,
    });
    assert!(
        commands
            .into_iter()
            .any(|command| command["method"] == "approval/decide" && command["params"]["choiceId"] == "no-id")
    );
    assert!(wb.open_prompts("t").expect("open prompts").is_empty());
    assert_eq!(
        wb.record("t").expect("session").summary.status,
        crate::event::ThreadStatus::Idle
    );
}
