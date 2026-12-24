use super::*;
use serde_json::json;

const TAB: &str = "https://shop.example.com/product/1";

/// A whole description, as `window.__nxPreview.purchase` gives it, with `fields` over a plain button's.
fn described(fields: Value) -> Value {
    let mut control = json!({
        "text": "", "label": "", "title": "", "role": "", "tag": "button", "type": "", "form": "",
        "submits": false, "button": true, "near": "", "totals": "",
        "page": {"url": TAB, "title": "Mug", "lang": "en", "card": false},
    });
    for (key, value) in fields.as_object().expect("fields") {
        control[key] = value.clone();
    }
    control
}

fn control(text: &str) -> Value {
    described(json!({"text": text}))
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
        assert!(detect(&control(text), TAB).is_some(), "{text}");
    }
    // The words may be the label or the title of an icon button.
    assert!(detect(&described(json!({"label": "Place order"})), TAB).is_some());
    assert!(detect(&described(json!({"title": "Buy"})), TAB).is_some());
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
        assert_eq!(detect(&control(text), TAB), None, "{text}");
    }
}

#[test]
fn a_form_submit_on_a_checkout_page_is_a_purchase() {
    let submit = |url: &str, title: &str, card: bool| {
        let page = json!({"url": url, "title": title, "lang": "en", "card": card});
        detect(
            &described(json!({"text": "Continue", "submits": true, "page": page})),
            url,
        )
    };
    assert!(submit("https://shop.example.com/checkout/step-3", "Shop", false).is_some());
    assert!(submit("https://shop.example.com/s/1", "Payment details", false).is_some());
    assert!(submit("https://shop.example.com/s/1", "Shop", true).is_some());
    assert!(submit("https://checkout.example.com/s/1", "Shop", false).is_some());
    assert!(submit("https://shop.example.com/#/checkout", "Shop", false).is_some());
    assert!(submit("https://shop.example.com/s/1", "Zur Kasse", false).is_some());
    assert_eq!(submit("https://shop.example.com/contact", "Contact us", false), None);
    // A plain click on a checkout page that submits nothing is not a purchase.
    let page = json!({"url": "https://shop.example.com/checkout", "title": "Checkout", "lang": "en", "card": true});
    assert_eq!(
        detect(&described(json!({"text": "Edit address", "page": page})), TAB),
        None
    );
}

#[test]
fn a_purchase_is_found_in_the_language_of_the_page() {
    for (lang, text) in [
        ("es", "Realizar pedido"),
        ("pt-BR", "FINALIZAR COMPRA"),
        ("fr", "Régler ma commande"),
        ("it", "Acquista ora"),
        ("de", "Zahlungspflichtig bestellen"),
        ("nl", "Bestelling plaatsen"),
        ("sv", "Slutför köp"),
        ("pl", "Kupuję i płacę"),
        ("tr", "SATIN AL"),
        ("el", "Πληρωμή"),
        ("ru", "Оформить заказ"),
        ("ar", "اشتر الآن"),
        ("he", "לתשלום"),
        ("hi", "अभी खरीदें"),
        ("th", "สั่งซื้อเลย"),
        ("vi", "Đặt hàng"),
        ("zh-CN", "立即购买"),
        ("ja", "注文を確定する"),
        ("ko", "결제하기"),
    ] {
        let page = json!({"url": TAB, "title": "", "lang": lang, "card": false});
        let link = json!({"text": text, "button": false, "page": page});
        assert!(detect(&described(link), TAB).is_some(), "{text}");
    }
    // A cart button beside a price stays a plain click, and "pay" is never excused by the cart.
    for (lang, text) in [
        ("es", "Comprar: añadir al carrito"),
        ("de", "In den Warenkorb"),
        ("ja", "カートに入れる"),
    ] {
        let page = json!({"url": TAB, "title": "", "lang": lang, "card": false});
        let cart = json!({"text": text, "near": "12,00 €", "page": page});
        assert_eq!(detect(&described(cart), TAB), None, "{text}");
    }
    assert!(detect(&control("Pay for your cart"), TAB).is_some());
    // A cart drawn beside "Buy now" by an icon font does not excuse it.
    assert!(detect(&control("shopping_cartBuy now\nshopping_cart\nBuy now"), TAB).is_some());
}

#[test]
fn a_button_that_the_words_do_not_explain_asks_where_it_can_pay() {
    let button = |text: &str, near: &str, page: Value| {
        detect(&described(json!({"text": text, "near": near, "page": page})), TAB).is_some()
    };
    let shop = |lang: &str| json!({"url": TAB, "title": "Mug", "lang": lang, "card": false});
    let checkout =
        |lang: &str| json!({"url": "https://shop.example.com/checkout", "title": "", "lang": lang, "card": false});
    // A language with no word list: only a price beside the button, or a checkout page, makes it one that can pay.
    assert!(button("Kaupa núna", "Bolli 1.200 kr", shop("is")));
    assert!(!button("Leita", "", shop("is")));
    // A page that states no language, or the wrong one, is not trusted to be English.
    assert!(button("Kaupa", "Bolli 1.200 kr", shop("")));
    assert!(button("Kaupa núna", "Bolli 1.200 kr", shop("en")));
    // An icon with no name, and a plain "Confirm", beside a price.
    assert!(button("", "Mug $10.00", shop("en")));
    assert!(button("Confirm", "You will be charged $10.00", shop("en")));
    assert!(!button("Confirm", "Delete this file?", shop("en")));
    // A price on the button itself.
    assert!(button("Get it for $10.00", "", shop("en")));
    // Any button on a checkout page that is not known to leave the payment alone.
    assert!(button("Continue", "", checkout("en")));
    assert!(button("Get my tickets", "", checkout("en")));
    // What people click while they shop stays a plain click.
    for text in ["Search", "Show reviews", "Size M", "+"] {
        assert!(!button(text, "Mug $10.00", shop("en")), "{text}");
    }
    for text in ["Edit address", "Remove", "×"] {
        assert!(!button(text, "Total $10.00", checkout("en")), "{text}");
    }
    // A link that only opens an address, beside a price.
    let link = json!({"text": "Bolli", "button": false, "near": "1.200 kr", "page": shop("is")});
    assert_eq!(detect(&described(link), TAB), None);
}

#[test]
fn a_description_that_is_missing_or_broken_asks_without_a_price() {
    let asked = Purchase {
        merchant: "shop.example.com".into(),
        price: None,
    };
    let unknown = Some(asked.clone());
    // No description at all: the page script was missing, timed out or threw.
    assert_eq!(detect(&Value::Null, TAB), unknown);
    assert_eq!(detect(&json!("Clicked"), TAB), unknown);
    assert_eq!(detect(&json!({}), TAB), unknown);
    // One field missing, even on an ordinary-looking control: never "not a purchase" by default.
    for key in ["text", "label", "title", "submits", "button", "near", "totals", "page"] {
        let mut control = control("Search");
        control.as_object_mut().expect("object").remove(key);
        assert_eq!(detect(&control, TAB), unknown, "without {key}");
    }
    for key in ["url", "title", "lang", "card"] {
        let mut control = control("Search");
        control["page"].as_object_mut().expect("page").remove(key);
        assert_eq!(detect(&control, TAB), unknown, "without page.{key}");
    }
    // A field of the wrong type does not parse either.
    assert_eq!(detect(&described(json!({"submits": "no"})), TAB), unknown);
    assert_eq!(detect(&described(json!({"text": null})), TAB), unknown);
    // It still says so in the prompt.
    assert_eq!(
        asked.prompt("Claude Code"),
        "Claude Code wants to complete a purchase on shop.example.com. Price not shown on the page."
    );
    // The merchant is the tab's, whatever the page reports, and "this site" when the tab has no host.
    let page = json!({"url": "https://elsewhere.example/", "title": "", "lang": "", "card": false});
    let found = detect(&described(json!({"text": "Buy", "page": page})), TAB).expect("asks");
    assert_eq!(found.merchant, "shop.example.com");
    assert_eq!(
        detect(&Value::Null, "about:blank")
            .map(|found| found.merchant)
            .as_deref(),
        Some("this site")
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
        ("kr. 199", "kr. 199"),
        ("Rp 10.000", "Rp 10.000"),
        ("1 299 ₽", "1 299 ₽"),
        ("1,200円", "1,200円"),
        ("Qty 2 $10.00", "$10.00"),
    ] {
        assert_eq!(price(text).as_deref(), Some(want), "{text}");
    }
    for text in ["Order 12345", "2 items", "SKU-123", "Step 3 of 4", "ARM 64", ""] {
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
    let found = detect(
        &described(json!({"text": "Place order", "near": "Subtotal $14.00 Total $15.12 Place order"})),
        TAB,
    )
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
    let own = detect(&described(json!({"text": "Pay €9.99", "totals": "Total €20.00"})), TAB);
    assert_eq!(own.and_then(|found| found.price).as_deref(), Some("€9.99"));
}

#[test]
fn a_purchase_without_a_price_still_asks() {
    let found = detect(&control("Subscribe"), "https://news.example.com/plans").expect("asks");
    assert_eq!(found.price, None);
    assert_eq!(
        found.prompt("Nexus"),
        "Nexus wants to complete a purchase on news.example.com. Price not shown on the page."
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
