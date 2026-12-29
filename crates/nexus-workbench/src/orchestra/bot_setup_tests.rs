use serde_json::{Value, json};

use super::*;

fn args(value: Value) -> Map<String, Value> {
    value.as_object().expect("object").clone()
}

fn refused(status: u16, code: &str) -> OrchError {
    let error = nexus_client::Error::Core(Box::new(nexus_client::CoreError {
        status,
        message: "Gateway's own words".into(),
        code: Some(code.into()),
        interval: None,
        details: None,
    }));
    answer(Err(error)).expect_err(code)
}

#[test]
fn a_proposal_goes_out_in_gateway_s_words_and_keeps_what_it_leaves_out() {
    let trigger = json!({"kind": "time", "prompt": "Sum up", "schedule": {"cron": "0 9 * * 1-5"}});
    let body = proposal(&args(json!({
        "bot_id": "bot_ci", "add_triggers": [trigger], "remove_triggers": ["trg_1"], "projects": null
    })))
    .expect("a proposal");
    assert_eq!(body, json!({"addTriggers": [trigger], "removeTriggers": ["trg_1"]}));
}

#[test]
fn a_proposal_never_carries_the_bot_s_own_rights() {
    for field in ["trust", "limits", "pays", "owner", "allowed_senders", "model"] {
        let error = proposal(&args(json!({"bot_id": "bot_ci", "instructions": "x", field: "x"}))).expect_err(field);
        assert_eq!(error.code, OrchCode::BadInput, "{field}");
    }
}

#[test]
fn a_refusal_keeps_gateway_s_code_and_says_what_to_do_and_an_unknown_one_keeps_its_words() {
    let error = refused(403, "bot_setup_owner_only");
    assert_eq!(error.gateway_code.as_deref(), Some("bot_setup_owner_only"));
    assert!(error.message.contains("owner's message"), "{}", error.message);
    // What the bot can fix itself reaches it as Gateway wrote it.
    assert_eq!(refused(400, "invalid_bot_setup").message, "Gateway's own words");
}
