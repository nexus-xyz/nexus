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

fn card(out: &[Out]) -> &WbEvent {
    match out {
        [Out::Reply(_), Out::Event(card @ WbEvent::Approval { .. })] => card,
        _ => panic!("expected one card after the receipt"),
    }
}

fn allow(request_id: &str, remember: Option<Value>, answers: Option<Value>) -> Say {
    Say::Allow {
        request_id: request_id.into(),
        input: Value::Null,
        remember,
        answers: answers.map(|answers| answers.as_object().expect("answer map").clone()),
    }
}

fn deny(request_id: &str) -> Say {
    Say::Deny {
        request_id: request_id.into(),
        message: Some("Use the sample.".into()),
    }
}

#[test]
fn an_approval_presents_and_sends_only_the_offered_choice() {
    for (answer, choice) in [
        (allow("approval/a/0", None, None), "once-id"),
        (
            allow("approval/a/0", Some(json!("acceptForSession")), None),
            "session-id",
        ),
        (deny("approval/a/0"), "no-id"),
    ] {
        let mut d = live();
        let lead = person_turn(&mut d);
        let params = approval(id(&lead));
        let out = request(&mut d, "approval/request", params.clone());
        let WbEvent::Approval {
            tool,
            input,
            suggestions,
            ..
        } = card(&out)
        else {
            unreachable!()
        };
        assert_eq!(tool, "bash");
        assert_eq!(input, &json!({"command":"printf hi","cwd":"/project"}));
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].kind, "acceptForSession");
        assert_eq!(suggestions[0].raw, "acceptForSession");
        let cmd = wires(&d.say(answer)).remove(0);
        assert_eq!(cmd["method"], "approval/decide");
        assert_eq!(cmd["params"]["choiceId"], choice);
        assert_eq!(cmd["params"]["requirementId"], params["currentRequirementId"]);
        assert_eq!(
            cmd["params"]["feedback"].as_str(),
            (choice == "no-id").then_some("Use the sample.")
        );
        assert_eq!(request(&mut d, "approval/request", params).len(), 1);
    }
}

#[test]
fn a_persistent_only_approval_stops_with_a_notice_and_cannot_be_answered() {
    let mut d = live();
    let lead = person_turn(&mut d);
    let mut params = approval(id(&lead));
    params["availableChoices"] = json!([params["availableChoices"][0]]);
    let out = request(&mut d, "approval/request", params);
    assert!(matches!(
        out.as_slice(),
        [Out::Reply(_), Out::Event(WbEvent::Notice { .. }), Out::Reply(_)]
    ));
    assert_eq!(wires(&out)[1]["method"], "turn/interrupt");
    assert!(d.say(allow("approval/a/0", Some(json!("saved")), None)).is_empty());
}

#[test]
fn a_new_requirement_replaces_the_card_and_the_old_answer_does_nothing() {
    let mut d = live();
    let lead = person_turn(&mut d);
    let mut params = approval(id(&lead));
    request(&mut d, "approval/request", params.clone());
    let old = params.clone();
    params["currentRequirementId"]["sourceIndex"] = json!(1);
    let out = request(&mut d, "approval/request", params.clone());
    assert!(matches!(out.as_slice(), [
        Out::Reply(_), Out::Cancelled { request_id: old }, Out::Event(WbEvent::Approval { request_id: new, .. })
    ] if old == "approval/a/0" && new == "approval/a/1"));
    assert!(d.say(deny("approval/a/0")).is_empty());
    assert_eq!(request(&mut d, "approval/request", old).len(), 1);
    let out = event(
        &mut d,
        "approval/updated",
        json!({"approvalId":"a","change":{
            "kind":"stageResolved","requirementId":params["currentRequirementId"],
        }}),
    );
    assert!(matches!(out.as_slice(), [Out::Cancelled { request_id }] if request_id == "approval/a/1"));
    assert_eq!(request(&mut d, "approval/request", params.clone()).len(), 1);
    params["currentRequirementId"]["sourceIndex"] = json!(2);
    request(&mut d, "approval/request", params.clone());
    let out = event(&mut d, "approval/resolved", json!({"approvalId":"a"}));
    assert!(matches!(out.as_slice(), [Out::Cancelled { request_id }] if request_id == "approval/a/2"));
    assert_eq!(request(&mut d, "approval/request", params).len(), 1);
}

#[test]
fn a_failed_decision_interrupts_its_turn_unless_muse_already_resolved_it() {
    for code in [-32051, -32602] {
        let mut d = live();
        let lead = person_turn(&mut d);
        request(&mut d, "approval/request", approval(id(&lead)));
        let cmd = wires(&d.say(deny("approval/a/0"))).remove(0);
        let out = read(
            &mut d,
            json!({"jsonrpc":"2.0","id":cmd["id"],"error":{"code":code,"message":"Rejected"}}),
        );
        if code == -32051 {
            assert!(out.is_empty());
        } else {
            assert!(matches!(
                out.as_slice(),
                [Out::Event(WbEvent::Notice { .. }), Out::Reply(_)]
            ));
            let interrupt = &wires(&out)[0];
            assert_eq!(interrupt["method"], "turn/interrupt");
            assert_eq!(&interrupt["params"]["turnId"], id(&lead));
        }
    }
}

#[test]
fn questions_send_answers_or_cancel_with_the_reason_they_were_skipped() {
    let mut d = live();
    let lead = person_turn(&mut d);
    let mut params = json!({"sessionId":SID,"turnId":id(&lead),"userInputId":"q0","questions":[
        {"id":"one","question":"Which one?","options":[{"label":"Red"},{"label":"Blue"}],"selection":{"mode":"single"}},
        {"id":"many","question":"Which ones?","options":[{"label":"Red"},{"label":"Blue"}],"selection":{"mode":"multiple"}},
        {"id":"words","question":"What color?","options":[{"label":"Red"},{"label":"Blue"}],"selection":{"mode":"single"}}
    ]});
    let shown = request(&mut d, "userInput/request", params.clone());
    assert!(matches!(card(&shown), WbEvent::Approval { tool, input, .. }
        if tool == "AskUserQuestion" && input["questions"][1]["multiSelect"] == true));
    let choices = json!({"one":["Red"],"many":["Red","Blue"],"words":["Mauve"]});
    let wire = wires(&d.say(allow("question/q0/0", None, Some(choices.clone())))).remove(0);
    assert_eq!(wire["method"], "userInput/answer");
    assert_eq!(
        wire["params"]["answers"],
        json!([
            {"questionId":"one","selectedLabel":"Red"},{"questionId":"many","selectedLabels":["Red","Blue"]},
            {"questionId":"words","freeText":"Mauve"}
        ])
    );

    params["userInputId"] = json!("settled");
    request(&mut d, "userInput/request", params.clone());
    let out = event(&mut d, "userInput/settled", json!({"userInputId":"settled"}));
    assert!(matches!(out.as_slice(), [Out::Cancelled { request_id }] if request_id == "question/settled/0"));

    for (index, answer) in [
        (1, Some(deny("question/q1/0"))),
        (
            2,
            Some(allow(
                "question/q2/0",
                None,
                Some(json!({"one":["Red"],"many":["Red","Mauve"],"words":["Blue"]})),
            )),
        ),
        (3, None),
    ] {
        let prompt = format!("q{index}");
        params["userInputId"] = json!(prompt);
        if answer.is_none() {
            params["questions"][0]["options"][0]["preview"] = json!({"format":"markdown","content":"# Red"});
        }
        let shown = request(&mut d, "userInput/request", params.clone());
        let out = answer.map_or_else(|| shown, |answer| d.say(answer));
        let frames = wires(&out);
        let wire = frames.last().expect("cancel");
        assert_eq!(wire["method"], "userInput/cancel");
        assert_eq!(wire["params"]["userInputId"], prompt);
        assert_eq!(
            out.iter().any(|out| matches!(out, Out::Event(WbEvent::Notice { .. }))),
            index != 1
        );
    }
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

    let mut params = approval(&json!("child-turn"));
    params["subagentOrigin"] = json!({"subagentId":"child"});
    apply(json!({"jsonrpc":"2.0","id":"native-request","method":"approval/request","params":params}));
    assert!(!run.state().has_open_turn());
    assert_eq!(run.state().pending["approval/a/0"].owner.as_deref(), Some("child"));

    apply(wire::notification(
        "turn/started",
        Some(json!({"sessionId":SID,"turnId":"lead-turn"})),
    ));
    assert!(run.state().has_open_turn());
    apply(wire::notification(
        "turn/completed",
        Some(json!({
            "sessionId":SID,"turnId":"lead-turn","terminal":"completed"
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
