use super::*;

fn peer(resume: bool) -> Driver {
    let mut driver = Driver::new(
        &Start {
            resume,
            native_id: SESSION,
            ..start()
        },
        Profile {
            usage: UsageCounts {
                running_total: true,
                input_includes_cached: true,
            },
            ..ACP_PROFILE
        },
    );
    let initialize = sent(&driver.open()).remove(0);
    let open = sent(&answer(&mut driver, &initialize, json!({"protocolVersion": 1}))).remove(0);
    assert_eq!(open["method"], if resume { "session/load" } else { "session/new" });
    answer(&mut driver, &open, json!({"sessionId": SESSION}));
    driver
}

fn answer(driver: &mut Driver, request: &Value, result: Value) -> Vec<Out> {
    driver.read(&json!({"jsonrpc":"2.0","id":request["id"],"result":result}).to_string())
}

fn prompt(driver: &mut Driver) -> Value {
    let out = driver.say(Say::User {
        text: "prompt".into(),
        images: vec![],
    });
    assert_eq!(methods(&out), ["session/prompt"]);
    sent(&out).remove(0)
}

fn turn(driver: &mut Driver, stop: &str, usage: Value) -> Option<(u64, u64, u64, u64)> {
    let request = prompt(driver);
    let out = answer(driver, &request, json!({"stopReason":stop,"usage":usage}));
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Result { interrupted, .. } if *interrupted == (stop == "cancelled")))
    );
    out.iter().find_map(|out| match out {
        Out::Call { usage, .. } => Some((
            usage.input_tokens,
            usage.output_tokens,
            usage.cache_read_tokens,
            usage.cache_write_tokens,
        )),
        _ => None,
    })
}

fn totals(input: u64, output: u64, read: u64, write: u64) -> Value {
    json!({"inputTokens":input,"outputTokens":output,"cachedReadTokens":read,"cachedWriteTokens":write})
}

#[test]
fn running_totals_count_cancelled_turns_and_skip_errors_until_the_next_reply() {
    let mut driver = peer(false);
    assert_eq!(
        turn(&mut driver, "end_turn", totals(100, 12, 30, 5)),
        Some((65, 12, 30, 5))
    );
    assert_eq!(
        turn(&mut driver, "end_turn", totals(150, 20, 32, 6)),
        Some((47, 8, 2, 1))
    );
    assert_eq!(
        turn(&mut driver, "cancelled", totals(200, 20, 40, 10)),
        Some((38, 0, 8, 4))
    );

    assert_eq!(turn(&mut driver, "cancelled", totals(200, 20, 40, 10)), None);

    let request = prompt(&mut driver);
    let failed = driver.read(
        &json!({
            "jsonrpc":"2.0","id":request["id"],"error":{"code":-32603,"message":"failed"}
        })
        .to_string(),
    );
    assert!(
        failed
            .iter()
            .any(|out| matches!(out, Out::Result { error: Some(_), .. }))
    );
    assert!(failed.iter().all(|out| !matches!(out, Out::Call { .. })));
    assert_eq!(
        turn(&mut driver, "end_turn", totals(350, 40, 70, 20)),
        Some((110, 20, 30, 10))
    );
}

#[test]
fn resume_and_reset_use_the_first_new_total() {
    let mut driver = peer(false);
    turn(&mut driver, "end_turn", totals(700, 90, 200, 60));
    let mut driver = peer(true);
    assert_eq!(turn(&mut driver, "end_turn", totals(50, 5, 3, 2)), Some((45, 5, 3, 2)));
    assert_eq!(turn(&mut driver, "end_turn", totals(4, 1, 5, 2)), Some((0, 1, 5, 2)));
}

#[test]
fn missing_or_invalid_input_and_output_leave_the_baseline_intact() {
    for (field, invalid) in [("inputTokens", None), ("outputTokens", Some(json!("invalid")))] {
        let mut driver = peer(false);
        assert_eq!(
            turn(&mut driver, "end_turn", totals(100, 10, 30, 5)),
            Some((65, 10, 30, 5))
        );
        let mut incomplete = totals(120, 12, 33, 8);
        if let Some(invalid) = invalid {
            incomplete[field] = invalid;
        } else {
            incomplete.as_object_mut().expect("usage payload").remove(field);
        }
        assert_eq!(turn(&mut driver, "end_turn", incomplete), None);
        assert_eq!(
            turn(&mut driver, "end_turn", totals(140, 15, 36, 10)),
            Some((29, 5, 6, 5))
        );
    }
}

#[test]
fn missing_cache_counts_leave_tokens_in_input_and_resume_from_a_new_cache_baseline() {
    let mut driver = peer(false);
    turn(&mut driver, "end_turn", totals(100, 10, 30, 5));
    let incomplete = json!({
        "inputTokens":150,"outputTokens":15,"cachedWriteTokens":10,"thoughtTokens":42,"extra":{}
    });
    assert_eq!(turn(&mut driver, "end_turn", incomplete), Some((45, 5, 0, 5)));
    assert_eq!(
        turn(&mut driver, "end_turn", totals(200, 20, 60, 13)),
        Some((47, 5, 0, 3))
    );
    assert_eq!(
        turn(&mut driver, "end_turn", totals(220, 25, 63, 17)),
        Some((13, 5, 3, 4))
    );
}

#[test]
fn exclusive_input_can_account_for_cache_reads_reported_after_an_omission() {
    let mut totals = super::super::usage::Totals::default();
    let settings = UsageCounts {
        running_total: true,
        input_includes_cached: false,
    };
    for (report, expected_cache) in [
        (json!({"inputTokens":100,"outputTokens":10,"cachedReadTokens":30}), 30),
        (json!({"inputTokens":200,"outputTokens":20}), 0),
        (json!({"inputTokens":300,"outputTokens":30,"cachedReadTokens":60}), 30),
    ] {
        let usage = totals.read(&report, settings).expect("reported usage");
        assert_eq!((usage.input_tokens, usage.cache_read_tokens), (100, expected_cache));
    }
}
