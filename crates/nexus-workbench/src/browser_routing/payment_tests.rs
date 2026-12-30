use super::*;
use serde_json::json;

fn probe(url: &str, fields: Value, frames: Value) -> Value {
    json!({"acts": true, "siteLink": false, "url": url, "fields": fields, "frames": frames})
}

#[test]
fn a_pay_button_beside_a_card_field_is_held() {
    let page = probe(
        "https://shop.example.com/order",
        json!([{"type": "text", "name": "email"}, {"type": "text", "autocomplete": "cc-number"}]),
        json!([]),
    );
    assert_eq!(hold(&page), Some(Hold::CardField));
}

#[test]
fn a_button_beside_a_card_frame_is_held() {
    for frame in [
        "https://js.stripe.com/v3/elements-inner-card-abc.html#locale=en",
        "https://js.stripe.com/v3/elements-inner-payment-abc.html",
        "https://assets.braintreegateway.com/web/3.97.2/html/hosted-fields-frame.min.html#abc",
        "https://checkoutshopper-live.adyen.com/checkoutshopper/securedfields/key/4.0/securedFields.html",
    ] {
        let page = probe("https://shop.example.com/order", json!([]), json!([frame]));
        assert_eq!(hold(&page), Some(Hold::CardFrame), "{frame}");
    }
}

#[test]
fn a_hosted_checkout_or_a_checkout_address_with_a_billing_form_is_held() {
    let hosted = probe("https://checkout.stripe.com/c/pay/cs_test_1", json!([]), json!([]));
    assert_eq!(hold(&hosted), Some(Hold::Checkout));
    let billing = probe(
        "https://shop.example.com/Checkouts/cn/abc?step=payment",
        json!([{"type": "text", "autocomplete": "section-a billing street-address"}]),
        json!([]),
    );
    assert_eq!(hold(&billing), Some(Hold::Checkout));
}

#[test]
fn checkout_or_payment_words_in_an_address_alone_pass() {
    // Pages that coding agents read every day.
    for url in [
        "https://github.com/actions/checkout",
        "https://github.com/acme/payments/pull/12",
        "https://docs.stripe.com/payments/accept-a-payment",
        "https://shop.example.com/checkout",
    ] {
        let page = probe(
            url,
            json!([{"type": "text", "name": "q", "label": "Search"}]),
            json!([]),
        );
        assert_eq!(hold(&page), None, "{url}");
    }
}

#[test]
fn buy_and_add_buttons_beside_other_payment_frames_pass() {
    // Pricing tables, buy buttons, express-pay buttons and pay-later banners take no card details.
    let page = probe(
        "https://shop.example.com/products/mug?ref=checkout",
        json!([{"type": "number", "name": "quantity"}]),
        json!([
            "https://js.stripe.com/v3/pricing-table-inner-abc.html",
            "https://js.stripe.com/v3/buy-button-inner-abc.html",
            "https://js.stripe.com/v3/elements-inner-payment-request-abc.html",
            "https://js.stripe.com/v3/elements-inner-express-checkout-abc.html",
            "https://www.paypal.com/smart/buttons",
            "https://www.youtube.com/embed/x",
        ]),
    );
    assert_eq!(hold(&page), None);
}

#[test]
fn a_site_link_acts_on_a_payment_page() {
    // A "Place order" link whose script submits the order.
    let mut page = probe(
        "https://shop.example.com/order",
        json!([{"autocomplete": "cc-number"}]),
        json!([]),
    );
    page["acts"] = json!(false);
    page["siteLink"] = json!(true);
    assert_eq!(hold(&page), Some(Hold::CardField));
}

#[test]
fn a_click_that_does_not_act_passes_on_a_payment_page() {
    // Focusing the card field or following a link off the site pays nothing; typing a card number stays refused.
    let mut page = probe(
        "https://checkout.stripe.com/c/pay/cs_test_1",
        json!([{"autocomplete": "cc-number"}]),
        json!([]),
    );
    page["acts"] = json!(false);
    assert_eq!(hold(&page), None);
    assert_eq!(hold(&json!("Element not found")), None);
}
