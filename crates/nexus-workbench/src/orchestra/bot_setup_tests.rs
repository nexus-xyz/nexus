use serde_json::{Value, json};

use super::*;

fn args(value: Value) -> Map<String, Value> {
    value.as_object().expect("object").clone()
}

fn refused(status: u16, code: &str) -> OrchError {
    let error = nexus_client::Error::Core(Box::new(nexus_client::CoreError {
        status,
        message: "Gateway's own words.".into(),
        code: Some(code.into()),
        interval: None,
        details: None,
    }));
    answer(Err(error)).expect_err(code)
}

fn definition(name: &str) -> Value {
    definitions()
        .into_iter()
        .find(|tool| tool["name"] == name)
        .unwrap_or_else(|| panic!("{name} is defined"))
}

#[test]
fn a_proposal_goes_out_in_gateway_s_words_and_keeps_what_it_leaves_out() {
    let trigger = json!({"kind": "time", "prompt": "Sum up", "schedule": {"cron": "0 9 * * 1-5"}});
    let body = change(
        &args(json!({
            "bot_id": "bot_ci", "add_triggers": [trigger], "remove_triggers": ["trg_1"], "projects": null
        })),
        PROPOSE,
    )
    .expect("a proposal");
    assert_eq!(body, json!({"addTriggers": [trigger], "removeTriggers": ["trg_1"]}));
}

#[test]
fn a_proposal_never_carries_the_bot_s_own_rights() {
    for tool in [PROPOSE, PREVIEW] {
        for field in ["trust", "limits", "pays", "owner", "allowed_senders", "model", "name"] {
            let error = change(
                &args(json!({"bot_id": "bot_ci", "instructions": "x", field: "x"})),
                tool,
            )
            .expect_err(field);
            assert_eq!(error.code, OrchCode::BadInput, "{tool}: {field}");
            assert!(error.message.contains(tool), "{}", error.message);
        }
    }
}

#[test]
fn a_preview_takes_the_same_arguments_as_a_proposal_and_changes_nothing() {
    let (preview, propose) = (definition(PREVIEW), definition(PROPOSE));
    assert_eq!(preview["inputSchema"], propose["inputSchema"]);
    assert_eq!(preview["annotations"]["readOnlyHint"], true);
    assert_eq!(propose["annotations"]["readOnlyHint"], false);
    let description = preview["description"].as_str().expect("a description");
    assert!(description.contains("changes nothing"), "{description}");
}

#[test]
fn a_new_bot_goes_out_in_gateway_s_words() {
    let trigger = json!({"kind": "time", "prompt": "Sum up", "schedule": {"cron": "0 9 * * 1-5"}});
    let body = new_bot(&args(json!({
        "name": "Support digest", "job": "Sum up #support.", "projects": ["prj_1"], "triggers": [trigger],
        "runtime": {"agent": "claude", "model": null, "runs_on": "local"}
    })))
    .expect("a new bot");
    assert_eq!(
        body,
        json!({
            "name": "Support digest", "job": "Sum up #support.", "projects": ["prj_1"], "triggers": [trigger],
            "runtime": {"agent": "claude", "runsOn": "local"}
        })
    );
    let schema = &definition(PROPOSE_BOT)["inputSchema"];
    assert_eq!(schema["required"], json!(["name", "job"]));
    assert_eq!(schema["properties"]["name"]["maxLength"], 40);
    assert_eq!(schema["properties"]["job"]["maxLength"], 4000);
    assert_eq!(
        schema["properties"]["triggers"]["items"],
        definition(PROPOSE)["inputSchema"]["properties"]["add_triggers"]["items"]
    );
}

#[test]
fn a_new_bot_refuses_what_it_does_not_know_and_needs_a_name_and_a_job() {
    for wrong in [
        json!({"name": "A", "job": "B", "trust": "full"}),
        json!({"name": "A", "job": "B", "bot_id": "bot_ci"}),
        json!({"name": "A", "job": "B", "runtime": {"budget": 5}}),
        json!({"name": "A", "job": "B", "runtime": {"model": "x"}}),
        json!({"name": "A", "job": "B", "runtime": {"runsOn": "cloud"}}),
        json!({"name": "A", "job": "B", "runtime": "cloud"}),
        json!({"name": "A"}),
        json!({"name": " ", "job": "B"}),
    ] {
        let error = new_bot(&args(wrong.clone())).expect_err("refused");
        assert_eq!(error.code, OrchCode::BadInput, "{wrong}");
    }
}

#[test]
fn the_next_step_says_only_what_gateway_said() {
    let open = next(&json!({"id": "prp_1", "state": "open"}));
    assert!(open.contains("Nothing has changed yet"), "{open}");
    // No state at all reads as open: it never claims a change Gateway did not report.
    assert_eq!(next(&json!({"id": "prp_1"})), open);
    let applied = next(&json!({"state": "applied", "undoUntil": 1_798_621_200_000_i64}));
    assert!(applied.contains("It is done"), "{applied}");
    assert!(
        applied.contains("undo it for 24 hours, until Wed 2026-12-30 09:00 UTC."),
        "{applied}"
    );
    // An undo time as a string passes as it is.
    let applied = next(&json!({"state": "applied", "undoUntil": "tomorrow at 9"}));
    assert!(applied.ends_with("for 24 hours, until tomorrow at 9."), "{applied}");
    assert!(next(&json!({"state": "applied"})).ends_with("for 24 hours."));
    assert!(!next(&json!({"state": "rejected"})).contains("done"));
}

#[test]
fn a_preview_shows_its_times_as_text_and_its_reasons_in_words() {
    let seen = json!({
        "at": 1_798_563_600_000_i64,
        "triggers": [
            {"index": 0, "kind": "time", "timezone": "Europe/Lisbon",
             "nextRuns": [1_798_621_200_000_i64, 1_798_707_600_000_i64]},
            {"index": 1, "kind": "github", "events": [{"at": 1_798_563_600_000_i64, "summary": "CI failed on main"}]},
            {"index": 2, "kind": "slack", "events": [], "reason": "events_not_kept"},
            {"index": 3, "kind": "linear", "events": [], "reason": "no_recent_events"}
        ]
    });
    let shown = preview(&seen);
    assert_eq!(shown["at"], "Tue 2026-12-29 17:00 UTC");
    let triggers = &shown["triggers"];
    assert_eq!(
        triggers[0]["nextRuns"],
        json!(["Wed 2026-12-30 09:00 UTC", "Thu 2026-12-31 09:00 UTC"])
    );
    assert_eq!(triggers[0]["timezone"], "Europe/Lisbon");
    assert_eq!(triggers[1]["events"][0]["at"], "Tue 2026-12-29 17:00 UTC");
    assert_eq!(triggers[1]["events"][0]["summary"], "CI failed on main");
    // The code stays beside the words.
    assert_eq!(triggers[2]["reason"], "events_not_kept");
    assert!(
        triggers[2]["reasonText"]
            .as_str()
            .expect("words")
            .contains("does not keep")
    );
    assert!(
        triggers[3]["reasonText"]
            .as_str()
            .expect("words")
            .contains("No recent event")
    );
    assert!(shown["next"].as_str().expect("next").contains("UTC"));
    // An answer without triggers still reads.
    assert_eq!(preview(&json!({}))["triggers"], json!([]));
}

#[test]
fn a_refusal_keeps_gateway_s_code_and_says_what_to_do_and_an_unknown_one_keeps_its_words() {
    for (status, code, says) in [
        (403, "bot_setup_owner_only", "owner's message"),
        (403, "bot_setup_forbidden", "not a current run"),
        (403, "bot_read_only", "read-only"),
        (403, "bot_self_setup_off", "Bots policy turned off"),
        (404, "bot_setup_off", "is off for this organization"),
        (409, "bot_setup_changed", "read_bot_setup again"),
        (503, "bot_setup_not_migrated", "not ready"),
    ] {
        let error = refused(status, code);
        assert_eq!(error.gateway_code.as_deref(), Some(code));
        assert_eq!(error.code, OrchCode::Failed, "{code}");
        assert!(error.message.contains(says), "{code}: {}", error.message);
    }
    // What the bot can fix itself reaches it in Gateway's words, with what to do.
    for code in [
        "invalid_bot_setup",
        "invalid_bot_proposal",
        "invalid_trigger",
        "trigger_too_often",
    ] {
        let error = refused(400, code);
        assert_eq!(error.message, "Gateway's own words. Fix that and call again.", "{code}");
        assert_eq!(error.gateway_code.as_deref(), Some(code));
    }
    assert_eq!(refused(400, "something_new").message, "Gateway's own words.");
}

#[tokio::test]
async fn offered_on_any_machine_signed_in_to_a_gateway_that_serves_it() {
    assert!(!offered(None).await, "signed out: none");
    // A Gateway that does not answer: none, without waiting past the account timeout.
    let gateway = nexus_client::Client::new(nexus_client::ClientOptions::new("http://127.0.0.1:9"));
    assert!(!offered(Some(gateway)).await);
}
