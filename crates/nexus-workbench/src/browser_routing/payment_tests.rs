use super::*;
use serde_json::json;

fn probe(url: &str, fields: Value, frames: Value) -> Value {
    json!({"acts": true, "url": url, "fields": fields, "frames": frames})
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
    let page = probe(
        "https://shop.example.com/order",
        json!([]),
        json!(["https://js.stripe.com/v3/elements-inner-card-abc.html#locale=en"]),
    );
    assert_eq!(hold(&page), Some(Hold::CardFrame));
}

#[test]
fn a_button_on_a_checkout_page_is_held() {
    for url in [
        "https://shop.example.com/checkouts/cn/abc?step=payment",
        "https://checkout.stripe.com/c/pay/cs_test_1",
        "https://shop.example.com/Checkout",
    ] {
        assert_eq!(hold(&probe(url, json!([]), json!([]))), Some(Hold::Checkout), "{url}");
    }
}

#[test]
fn buy_and_add_buttons_on_a_product_page_pass() {
    // Express-pay buttons and pay-later banners show on product pages: they are no card form.
    let page = probe(
        "https://shop.example.com/products/mug?ref=checkout",
        json!([{"type": "number", "name": "quantity"}, {"type": "text", "name": "q", "label": "Search"}]),
        json!([
            "https://js.stripe.com/v3/elements-inner-payment-request-abc.html",
            "https://www.paypal.com/smart/buttons",
            "https://www.youtube.com/embed/x",
        ]),
    );
    assert_eq!(hold(&page), None);
}

#[test]
fn a_click_that_does_not_act_passes_on_a_payment_page() {
    // Focusing the card field or following a link pays nothing; typing a card number stays refused on its own.
    let mut page = probe(
        "https://shop.example.com/checkout",
        json!([{"autocomplete": "cc-number"}]),
        json!([]),
    );
    page["acts"] = json!(false);
    assert_eq!(hold(&page), None);
    assert_eq!(hold(&json!("Element not found")), None);
}
