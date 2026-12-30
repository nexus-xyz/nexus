use super::*;

#[test]
fn a_directory_entry_reads_gateways_answer_and_ignores_what_it_does_not_know() {
    let entry: DirectoryEntry = serde_json::from_value(json!({
        "id": "cs_1", "kind": "cloud", "ownerId": "usr_a", "title": "Fix it", "status": "running",
        "projectName": "acme/web", "computerId": null, "botId": null, "online": true, "reach": "direct",
        "updatedAt": "2026-01-01T00:00:00Z"
    }))
    .expect("entry");
    assert_eq!(entry.id, "cs_1");
    assert_eq!(entry.kind, "cloud");
    assert_eq!(entry.project_name.as_deref(), Some("acme/web"));
    assert!(entry.online);
    assert_eq!(entry.reach, "direct");
    let bare: DirectoryEntry = serde_json::from_value(json!({"id": "t-1"})).expect("bare");
    assert_eq!(bare.title, "");
    assert!(!bare.online);
}

#[test]
fn a_relay_refusal_names_the_inbox_rule_gateway_applied() {
    let body = |code: &str| serde_json::to_vec(&json!({"error": {"code": code, "message": "x"}})).expect("json");
    let full = refused(429, &body("mail_sender_full"));
    assert_eq!(full.code, OrchCode::InboxFull);
    assert_eq!(full.gateway_code.as_deref(), Some("mail_sender_full"));
    assert_eq!(refused(409, &body("mail_loop")).code, OrchCode::Paused);
    assert_eq!(refused(409, &body("session_ended")).code, OrchCode::BadInput);
    let missing = refused(404, b"not json");
    assert_eq!(
        (missing.code, missing.message.as_str()),
        (OrchCode::BadInput, UNREACHABLE)
    );
    assert_eq!(refused(500, b"").code, OrchCode::Failed);
}

#[test]
fn a_mail_token_never_shows_in_a_refusal() {
    let error = refused(
        401,
        br#"{"error":{"code":"invalid_mail_token","message":"nxm_secret"}}"#,
    );
    assert!(!error.message.contains("nxm_"), "{}", error.message);
}
