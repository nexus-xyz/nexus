use super::*;

const SID: &str = "018f0000-0000-7000-8000-000000000001";

fn driver(mode: PermissionMode) -> Driver {
    Driver::new(&Start {
        on_subscription: true,
        mode,
        model: Some("test-model"),
        effort: None,
        fast: false,
        native_id: SID,
        resume: false,
        fork: false,
        cwd: "/project",
        rewind: None,
        rewind_required: false,
        instructions: None,
        prompt: None,
        name: None,
    })
}

fn wires(out: &[Out]) -> Vec<Value> {
    out.iter()
        .filter_map(|out| match out {
            Out::Reply(line) => Some(serde_json::from_str(line).expect("MSP reply JSON")),
            _ => None,
        })
        .collect()
}

fn read(d: &mut Driver, frame: Value) -> Vec<Out> {
    d.read(&frame.to_string())
}

fn reply(d: &mut Driver, frame: &Value, result: Value) -> Vec<Out> {
    read(d, json!({"jsonrpc":"2.0","id":frame["id"],"result":result}))
}

fn event(d: &mut Driver, method: &str, mut params: Value) -> Vec<Out> {
    params["sessionId"] = json!(SID);
    read(d, wire::notification(method, Some(params)))
}

fn opening(d: &mut Driver) -> Value {
    let init = wires(&d.open()).remove(0);
    let frames = wires(&reply(
        d,
        &init,
        json!({"serverInfo":{"version":"1.5.1"},"schema":{"version":1,"compatibilityEpoch":2}}),
    ));
    frames[1].clone()
}

fn opened(profile: &str) -> Value {
    json!({"session":{"sessionId":SID,"modelId":"test-model","permissionState":{"profileId":profile}}})
}

fn live() -> Driver {
    let mut d = driver(PermissionMode::Plan);
    let start = opening(&mut d);
    assert!(
        matches!(reply(&mut d, &start, opened(":read-only")).as_slice(), [Out::Init { native_id, .. }] if native_id == SID)
    );
    d
}

fn user(d: &mut Driver) -> Vec<Out> {
    d.say(Say::User {
        text: "Hello".into(),
        images: vec![],
    })
}

fn id(frame: &Value) -> &Value {
    &frame["params"]["commandId"]
}

fn started(d: &mut Driver, id: &Value) -> Vec<Out> {
    event(d, "turn/started", json!({"turnId":id,"commandId":id}))
}

fn end(d: &mut Driver, id: &Value, terminal: &str) -> Vec<Out> {
    event(d, "turn/completed", json!({"turnId":id,"terminal":terminal}))
}

fn person_turn(d: &mut Driver) -> Value {
    let frame = wires(&user(d)).remove(0);
    let uuid: Uuid = id(&frame).as_str().expect("commandId").parse().expect("UUID");
    assert_eq!(uuid.get_version_num(), 7);
    started(d, id(&frame));
    frame
}

fn steer(d: &mut Driver, person: bool, seq: i64) -> Value {
    wires(&d.say_with_seq(
        Say::Steer {
            text: "Follow up".into(),
            images: vec![],
            person,
            setup_authority: None,
        },
        person.then_some(seq),
    ))
    .remove(0)
}

fn echo(d: &mut Driver, turn: &Value, command: &Value) -> Vec<Out> {
    event(
        d,
        "item/completed",
        json!({"item":{"turnId":turn,"commandId":command,"kind":"userMessage"}}),
    )
}

fn stop(d: &mut Driver) -> Vec<Out> {
    d.say(Say::Interrupt { request: "stop".into() })
}

#[test]
fn an_unoffered_mode_never_opens_a_connection() {
    assert!(matches!(
        driver(PermissionMode::Default).open().as_slice(),
        [Out::Event(WbEvent::Error { .. }), Out::Close]
    ));
}

#[test]
fn opening_with_an_active_turn_closes_before_a_prompt() {
    let mut d = driver(PermissionMode::Plan);
    let frame = opening(&mut d);
    user(&mut d);
    let mut active = opened(":read-only");
    active["session"]["activeTurnId"] = json!("existing-turn");
    let out = reply(&mut d, &frame, active);
    assert!(matches!(
        out.as_slice(),
        [Out::Event(WbEvent::Error { .. }), Out::Close]
    ));
}

#[test]
fn modes_requested_while_opening_acknowledge_before_the_first_prompt() {
    let mut d = driver(PermissionMode::BypassPermissions);
    let frame = opening(&mut d);
    assert!(
        d.say(Say::Mode {
            request: "lower".into(),
            mode: PermissionMode::Plan
        })
        .is_empty()
    );
    assert!(user(&mut d).is_empty());
    let out = reply(&mut d, &frame, opened(":unrestricted"));
    assert!(matches!(out.first(), Some(Out::Init { .. })));
    let mode = wires(&out).remove(0);
    assert_eq!(mode["params"]["profileId"], ":read-only");
    let out = reply(
        &mut d,
        &mode,
        json!({"status":"accepted","applyOutcome":"completed",
        "permissionState":{"profileId":":read-only"}}),
    );
    assert_eq!(out[0], ack("lower".into(), None));
    assert_eq!(wires(&out)[0]["method"], "turn/start");
}

#[test]
fn stop_settles_input_waiting_for_open() {
    let mut d = driver(PermissionMode::Plan);
    let frame = opening(&mut d);
    assert!(user(&mut d).is_empty());
    assert_eq!(
        stop(&mut d),
        [ack("stop".into(), None), turns::result_event(None, true, 0)]
    );
    assert!(wires(&reply(&mut d, &frame, opened(":read-only"))).is_empty());
}

#[test]
fn stop_reaches_an_own_turn_and_it_settles_once() {
    let mut d = live();
    let own = json!("own-turn");
    assert_eq!(
        started(&mut d, &own),
        [Out::OwnTurnStarted, notice("Muse Code started a turn on its own.")]
    );
    assert_eq!(wires(&stop(&mut d))[0]["params"]["turnId"], own);
    assert!(matches!(
        end(&mut d, &own, "cancelled").as_slice(),
        [Out::OwnTurnResult { interrupted: true, .. }]
    ));
    assert!(end(&mut d, &own, "cancelled").is_empty());
}

#[test]
fn an_accepted_steer_that_starts_after_stop_is_reserved_and_confirmed_once() {
    let mut d = live();
    let lead = person_turn(&mut d);
    let steer = steer(&mut d, true, 42);
    reply(&mut d, &steer, json!({"status":"accepted","turnId":id(&lead)}));
    stop(&mut d);
    assert!(matches!(
        end(&mut d, id(&lead), "cancelled").as_slice(),
        [
            Out::TurnQueued(QueuedTurn::DriverInput(None)),
            Out::Result { interrupted: true, .. }
        ]
    ));
    started(&mut d, id(&steer));
    assert!(matches!(echo(&mut d, id(&steer), id(&steer)).as_slice(),
        [Out::InputConfirmed {origins}] if origins == &[InputOrigin::Message(42)]));
    assert!(echo(&mut d, id(&steer), id(&steer)).is_empty());
    assert!(matches!(
        end(&mut d, id(&steer), "completed").as_slice(),
        [Out::Result { interrupted: false, .. }]
    ));
}

#[test]
fn a_queued_start_settles_after_its_own_events_in_either_reply_order() {
    for early in [false, true] {
        let mut d = live();
        let person = wires(&user(&mut d)).remove(0);
        let result = json!({"turnId":id(&person),"disposition":"queued","status":"accepted"});
        if early {
            assert!(reply(&mut d, &person, result.clone()).is_empty());
        }
        let own = json!("own");
        started(&mut d, &own);
        assert!(matches!(
            end(&mut d, &own, "completed").as_slice(),
            [Out::OwnTurnResult { .. }]
        ));
        started(&mut d, id(&person));
        if !early {
            assert!(reply(&mut d, &person, result.clone()).is_empty());
        }
        assert!(matches!(
            end(&mut d, id(&person), "completed").as_slice(),
            [Out::Result { .. }]
        ));
    }
}

#[test]
fn stop_reclaims_a_queued_prompt_and_interrupts_the_running_turn() {
    let mut d = live();
    let person = wires(&user(&mut d)).remove(0);
    let own = json!("own");
    started(&mut d, &own);
    let stopped = stop(&mut d);
    assert!(matches!(stopped.first(), Some(Out::Ack { error: None, .. })));
    let frames = wires(&stopped);
    assert_eq!(frames[0]["params"]["turnId"], *id(&person));
    assert_eq!(frames[1]["params"]["turnId"], own);
    assert!(event(&mut d, "turn/unqueued", json!({"turnId":id(&person)})).is_empty());
    assert!(matches!(
        end(&mut d, &own, "cancelled").as_slice(),
        [Out::OwnTurnResult { .. }, Out::Result { interrupted: true, .. }]
    ));
}

#[test]
fn a_late_steer_error_queues_once_even_when_the_error_is_unknown() {
    let mut d = live();
    let lead = person_turn(&mut d);
    let steer = steer(&mut d, true, 42);
    end(&mut d, id(&lead), "completed");
    let error = json!({"jsonrpc":"2.0","id":steer["id"],"error":{"code":-32099,"message":"server error"}});
    let out = read(&mut d, error.clone());
    assert!(matches!(
        out.as_slice(),
        [Out::TurnQueued(QueuedTurn::DriverInput(None)), Out::Reply(_)]
    ));
    assert_eq!(wires(&out)[0]["params"]["input"][0]["text"], "Follow up");
    assert!(read(&mut d, error).is_empty());
}

#[test]
fn a_notice_ack_and_echo_confirm_only_one_notice() {
    let mut d = live();
    let lead = person_turn(&mut d);
    let first = steer(&mut d, false, 0);
    let _second = steer(&mut d, false, 0);
    assert!(matches!(
        reply(&mut d, &first, json!({"turnId":id(&lead)})).as_slice(),
        [Out::NoticeInjected { .. }]
    ));
    assert!(echo(&mut d, id(&lead), id(&first)).is_empty());
}

#[test]
fn an_unsupported_request_between_turns_reports_without_opening_a_turn() {
    let mut d = live();
    let out = read(
        &mut d,
        json!({"jsonrpc":"2.0","id":17,"method":"future/request","params":{}}),
    );
    assert!(matches!(
        out.as_slice(),
        [Out::Reply(_), Out::Event(WbEvent::Notice { .. })]
    ));
    assert_eq!(wires(&out)[0]["error"]["code"], -32601);
    assert!(end(&mut d, &json!("old-crashed-turn"), "failed").is_empty());
    let lead = person_turn(&mut d);
    let interrupt = wires(&stop(&mut d)).remove(0);
    end(&mut d, id(&lead), "completed");
    assert!(
        read(
            &mut d,
            json!({"jsonrpc":"2.0","id":interrupt["id"],"error":{"code":-32030,"message":"late"}})
        )
        .is_empty()
    );
}

#[path = "driver/cards/tests.rs"]
mod cards;
