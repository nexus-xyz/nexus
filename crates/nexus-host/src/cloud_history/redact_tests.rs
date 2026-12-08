use super::*;
use serde_json::json;

#[test]
fn replaces_each_exact_occurrence() {
    let mut redactor = Redactor::default();
    redactor.remember("fake-secret");
    redactor.remember("fake-secret");
    assert_eq!(
        redactor
            .text("fake-secret/fake-secret FAKE-SECRET fake-secre")
            .as_deref(),
        Some("[redacted]/[redacted] FAKE-SECRET fake-secre")
    );
}

#[test]
fn longer_values_cover_the_shorter_values_inside_them() {
    let mut redactor = Redactor::default();
    redactor.remember("fake-secret");
    redactor.remember("long-fake-secret-suffix");
    assert_eq!(
        redactor.text("long-fake-secret-suffix fake-secret").as_deref(),
        Some("[redacted] [redacted]")
    );
}

#[test]
fn ignores_empty_and_short_values() {
    let mut redactor = Redactor::default();
    for value in ["", "ordinary", "shorter", "été"] {
        redactor.remember(value);
    }
    assert_eq!(
        redactor.text("ordinary shorter été").as_deref(),
        Some("[redacted] shorter été")
    );
}

#[test]
fn redacts_nested_fields_and_keys_after_json_unescaping() {
    let mut redactor = Redactor::default();
    let secret = "fake-\"secret\"";
    redactor.remember(secret);
    let body = json!({
        "input": [{ "name": secret, "count": 2, "valid": true }, null],
        "output": json!({ "response": [secret] }).to_string(),
        (secret): "field with a sensitive name",
    });
    let body_text = body.to_string();
    let sent: Value = serde_json::from_str(&redactor.body(&body_text)).expect("event");
    assert_eq!(
        sent,
        json!({
            "input": [{ "name": "[redacted]", "count": 2, "valid": true }, null],
            "output": r#"{"response":["[redacted]"]}"#,
            "[redacted]": "field with a sensitive name",
        })
    );
    assert_eq!(
        redactor.body(r#"{ "unrelated": "keeps its formatting" }"#),
        r#"{ "unrelated": "keeps its formatting" }"#
    );
}
