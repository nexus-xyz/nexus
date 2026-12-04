use serde_json::{Value, json};

use super::*;

#[test]
fn paths_name_each_route_once_and_encode_the_receipt() {
    assert_eq!(SUMMARY, "/v1/billing");
    assert_eq!(PLANS, "/v1/billing/plans");
    assert_eq!(RECEIPTS, "/v1/billing/receipts");
    assert_eq!(PAYMENT_METHOD, "/v1/billing/payment-method");
    assert_eq!(CONFIRM_PAYMENT, "/v1/billing/confirm-payment");
    assert_eq!(PORTAL, "/v1/billing/portal");
    assert_eq!(CREDITS, "/v1/billing/credits");
    assert_eq!(AUTO_TOPUP, "/v1/billing/auto-topup");
    assert_eq!(AFTER_THE_FACT, "/v1/billing/after-the-fact");
    assert_eq!(receipt("pi_3Abc-9.x~"), "/v1/billing/receipts/pi_3Abc-9.x~");
    assert_eq!(receipt("month:2026-10"), "/v1/billing/receipts/month%3A2026-10");
    // Stricter than `encodeURIComponent`: the page always encoded these too.
    assert_eq!(receipt("a!b*(c)'/ d"), "/v1/billing/receipts/a%21b%2A%28c%29%27%2F%20d");
}

#[test]
fn links_and_confirmations_read_leniently() {
    assert_eq!(
        read::<Link>(&json!({ "url": "https://pay" })).url.as_deref(),
        Some("https://pay")
    );
    assert_eq!(read::<Link>(&json!({ "url": 7 })).url, None);
    assert_eq!(read::<Link>(&json!(["https://pay"])).url, None);
    assert_eq!(read::<Link>(&Value::Null).url, None);

    let redirect: Confirmation = read(&json!({ "status": "redirect", "url": "https://bank" }));
    assert_eq!(
        (redirect.status.as_deref(), redirect.url.as_deref()),
        (Some("redirect"), Some("https://bank"))
    );
    let bare: Confirmation = read(&json!({ "status": "redirect", "url": null }));
    assert_eq!((bare.status.as_deref(), bare.url), (Some("redirect"), None));
}

#[test]
fn a_purchase_reads_its_amount_as_text() {
    let credited: Purchase = read(&json!({ "status": "credited", "amountUsd": "25.00" }));
    assert_eq!(credited.status.as_deref(), Some("credited"));
    assert_eq!(credited.amount_usd.as_deref(), Some("25.00"));
    assert_eq!(
        read::<Purchase>(&json!({ "amountUsd": 25 })).amount_usd.as_deref(),
        Some("25")
    );
    assert_eq!(
        read::<Purchase>(&json!({ "amountUsd": 12.5 })).amount_usd.as_deref(),
        Some("12.5")
    );
    assert_eq!(read::<Purchase>(&json!({ "amountUsd": true })).amount_usd, None);
    let checkout: Purchase = read(&json!({ "url": "" }));
    assert_eq!((checkout.status, checkout.url.as_deref()), (None, Some("")));
}

#[test]
fn plans_drop_what_does_not_read() {
    let plans: Plans = read(&json!({ "plans": [
        { "plan": "pro", "includedHours": 40 },
        { "plan": "plus", "includedHours": 1.5 },
        { "plan": 3, "includedHours": -1 },
        "teams_pro"
    ]}));
    assert_eq!(plans.plans.len(), 3);
    assert_eq!(
        (plans.plans[0].plan.as_deref(), plans.plans[0].included_hours),
        (Some("pro"), Some(40))
    );
    assert_eq!(plans.plans[1].included_hours, None);
    assert_eq!(
        (plans.plans[2].plan.as_deref(), plans.plans[2].included_hours),
        (None, None)
    );
    assert!(read::<Plans>(&json!({ "plans": "pro" })).plans.is_empty());
    assert!(read::<Plans>(&Value::Null).plans.is_empty());
}
