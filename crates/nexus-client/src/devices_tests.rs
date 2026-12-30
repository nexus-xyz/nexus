use super::*;

#[test]
fn paths_name_each_route_once() {
    assert_eq!(approve("dev_1"), "/v1/devices/dev_1/approve");
    assert_eq!(revoke("dev_1"), "/v1/devices/dev_1/revoke");
    assert_eq!(member_reset("user_1"), "/v1/orgs/members/user_1/device-reset");
    assert_eq!(RESET, "/v1/devices/reset");
    assert_eq!(RESET_CANCEL, "/v1/devices/reset/cancel");
    assert_eq!(RESET_CLAIM, "/v1/devices/reset/claim");
}

#[test]
fn each_new_refusal_has_its_own_words_and_others_keep_gateways() {
    let codes = [
        "device_reset_not_ready",
        "invalid_claim_code",
        "device_reset_not_found",
        "device_reset_self",
        "device_reset_open",
        "device_resets_unavailable",
        "member_not_found",
        "invalid_signature",
        "device_approvals_invalid",
    ];
    let texts: std::collections::HashSet<&str> = codes.iter().filter_map(|code| refusal_text(code)).collect();
    assert_eq!(texts.len(), codes.len(), "one text for each code");
    assert_eq!(refusal_text("forbidden"), None);
}

#[test]
fn a_reset_is_open_while_it_waits_and_ready_after_its_hold() {
    let row = serde_json::json!({
        "id": "dr_1", "tenantId": "org_1", "personId": "user_1", "startedBy": "user_admin", "state": "waiting",
        "createdAt": 1_000, "readyAt": 3_601_000, "expiresAt": 90_000_000, "closedAt": null, "closedBy": null,
        "deviceId": null, "claimCode": "ABCDE-FGHJK",
    });
    let started = reset(&row).expect("a reset");
    assert_eq!(started.claim_code.as_deref(), Some("ABCDE-FGHJK"));
    assert!(started.is_open());
    assert!(!started.is_ready(3_600_999), "the hold is still running");
    assert!(started.is_ready(3_601_000));
    let open = open_reset(&serde_json::json!({ "reset": row })).expect("open");
    assert_eq!(open.id, "dr_1");
    let mut canceled = row.clone();
    canceled["state"] = "canceled".into();
    assert_eq!(open_reset(&serde_json::json!({ "reset": canceled.clone() })), None);
    assert!(!reset(&canceled).expect("a reset").is_ready(i64::MAX));
    assert_eq!(open_reset(&serde_json::json!({ "reset": null })), None);
    assert_eq!(reset(&serde_json::json!({ "id": "dr_2" })), None, "no state or readyAt");
}

#[test]
fn last_seen_is_read_on_this_computers_clock_by_gateways_ages() {
    // Gateway's clock runs an hour ahead of this one: the ages still hold.
    let gateway_now = 10_000_000 + 3_600_000;
    let answer = serde_json::json!({
        "devices": [
            { "deviceId": "dev_phone", "lastSeenAt": gateway_now - 20_000 },
            { "deviceId": "dev_old", "lastSeenAt": gateway_now - 600_000 },
            { "deviceId": 7, "lastSeenAt": gateway_now },
        ],
        "serverTime": gateway_now,
    });
    let now = 10_000_000;
    let seen = last_seen(&answer, now);
    assert_eq!(seen.len(), 2, "a malformed row is left out");
    assert_eq!(seen["dev_phone"], now - 20_000);
    assert_eq!(seen["dev_old"], now - 600_000);
    assert!(online(seen["dev_phone"], now));
    assert!(!online(seen["dev_old"], now));
    assert!(!online(now - ONLINE_MS, now));
    assert!(
        last_seen(&serde_json::json!({ "devices": [] }), now).is_empty(),
        "no serverTime, no data"
    );
}
