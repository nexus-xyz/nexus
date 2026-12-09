use super::*;
use serde_json::json;

fn control(text: &str) -> Value {
    json!({"text": text, "tag": "button", "page": {"url": "https://shop.example.com/product/1", "title": "Mug"}})
}

#[test]
fn controls_that_complete_a_purchase_are_found_by_their_words() {
    for text in [
        "Buy now",
        "Pay $12.00",
        "Place order",
        "Place your order",
        "Purchase",
        "Subscribe",
        "Confirm order",
        "Complete purchase",
        "Confirm and pay",
        "Submit payment",
        "Buy with PayPal",
    ] {
        assert!(detect(&control(text)).is_some(), "{text}");
    }
    // The words may be the label or the title of an icon button.
    assert!(detect(&json!({"text": "", "label": "Place order", "page": {"url": "https://a.example/"}})).is_some());
}

#[test]
fn controls_that_only_fill_a_cart_or_go_on_are_clicked() {
    for text in [
        "Add to cart",
        "Buy: add to basket",
        "Add to bag",
        "Proceed to checkout",
        "Continue to payment",
        "Payment method",
        "PayPal",
        "Order history",
        "Search",
        "",
    ] {
        assert_eq!(detect(&control(text)), None, "{text}");
    }
}

#[test]
fn a_form_submit_on_a_checkout_page_is_a_purchase() {
    let submit = |url: &str, title: &str, card: bool| {
        detect(&json!({"text": "Continue", "submits": true, "page": {"url": url, "title": title, "card": card}}))
    };
    assert!(submit("https://shop.example.com/checkout/step-3", "Shop", false).is_some());
    assert!(submit("https://shop.example.com/s/1", "Payment details", false).is_some());
    assert!(submit("https://shop.example.com/s/1", "Shop", true).is_some());
    assert_eq!(submit("https://shop.example.com/contact", "Contact us", false), None);
    // A plain click on a checkout page that submits nothing is not a purchase.
    assert_eq!(
        detect(
            &json!({"text": "Edit address", "submits": false, "page": {"url": "https://shop.example.com/checkout"}})
        ),
        None
    );
}

#[test]
fn prices_read_as_the_page_writes_them() {
    for (text, want) in [
        ("Pay $1,234.56 now", "$1,234.56"),
        ("USD 12", "USD 12"),
        ("12,00 €", "12,00 €"),
        ("€9.99", "€9.99"),
        ("£5", "£5"),
        ("Total: 1.234,50 EUR", "1.234,50 EUR"),
        ("R$ 10,50", "R$ 10,50"),
        ("US$20.00", "US$20.00"),
        ("¥1,200", "¥1,200"),
        ("199 kr", "199 kr"),
    ] {
        assert_eq!(price(text).as_deref(), Some(want), "{text}");
    }
    for text in ["Order 12345", "2 items", "SKU-123", "Step 3 of 4", ""] {
        assert_eq!(price(text), None, "{text}");
    }
}

#[test]
fn the_total_is_the_price_after_the_last_total() {
    let summary = "Mug $10.00\nShipping $4.00\nSubtotal $14.00\nTax $1.12\nTotal\n$15.12\nPlace order";
    assert_eq!(total(summary).as_deref(), Some("$15.12"));
    assert_eq!(total("Order total: 12,00 €").as_deref(), Some("12,00 €"));
    assert_eq!(total("Amount due USD 30").as_deref(), Some("USD 30"));
    // No "Total": the last price near the control.
    assert_eq!(total("Mug $10.00 Bag $3.00").as_deref(), Some("$3.00"));
    assert_eq!(total("Free shipping on orders"), None);
}

#[test]
fn the_prompt_shows_the_price_from_the_control_or_its_summary() {
    let found = detect(&json!({
        "text": "Place order",
        "near": "Subtotal $14.00 Total $15.12 Place order",
        "page": {"url": "https://shop.example.com/checkout", "title": "Checkout"},
    }))
    .expect("a purchase");
    assert_eq!(
        found,
        Purchase {
            merchant: "shop.example.com".into(),
            price: Some("$15.12".into()),
        }
    );
    assert_eq!(
        found.prompt("Claude Code"),
        "Claude Code wants to pay $15.12 on shop.example.com."
    );
    // The control's own price wins over the summary's.
    let own = detect(&json!({"text": "Pay €9.99", "totals": "Total €20.00", "page": {"url": "https://a.example/"}}));
    assert_eq!(own.and_then(|found| found.price).as_deref(), Some("€9.99"));
}

#[test]
fn a_purchase_without_a_price_still_asks() {
    let found = detect(&json!({"text": "Subscribe", "page": {"url": "https://news.example.com/plans"}})).expect("asks");
    assert_eq!(found.price, None);
    assert_eq!(
        found.prompt("Nexus"),
        "Nexus wants to complete a purchase on news.example.com. Price not shown on the page."
    );
    assert_eq!(
        detect(&json!({"text": "Buy"})).map(|found| found.merchant).as_deref(),
        Some("this site")
    );
}

#[test]
fn a_confirmation_page_is_found_by_its_words_or_address() {
    let page = |url: &str, title: &str, text: &str| json!({"url": url, "title": title, "text": text});
    assert!(confirmed(&page(
        "https://a.example/x",
        "Shop",
        "Thank you for your order!"
    )));
    assert!(confirmed(&page("https://a.example/x", "Order confirmed", "")));
    assert!(confirmed(&page(
        "https://a.example/x",
        "Shop",
        "You\u{2019}re subscribed."
    )));
    assert!(confirmed(&page("https://a.example/checkout/thank-you", "Shop", "")));
    assert!(confirmed(&page("https://a.example/order/receipt/9", "Shop", "")));
    assert!(!confirmed(&page(
        "https://a.example/checkout",
        "Checkout",
        "Your card was declined."
    )));
    assert!(!confirmed(&json!({})));
}
