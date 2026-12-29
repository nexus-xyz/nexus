//! The hand-written readers that replaced pattern and URL crates: the forms they take and the ones they refuse.

use nexus_theme_rules::{account, account_theme, colour, layout::https_domain};

#[test]
fn an_https_host_is_read_only_in_its_plain_form() {
    let host = |address: &str| https_domain(address);
    assert_eq!(
        host("https://arxiv.org/list/cs.AI/recent").as_deref(),
        Some("arxiv.org")
    );
    assert_eq!(host(" HTTPS://ArXiv.ORG:443?q#f ").as_deref(), Some("arxiv.org"));
    assert_eq!(host("https://my_host.example.").as_deref(), Some("my_host.example."));
    assert_eq!(host("https://arxiv.org:8443/").as_deref(), Some("arxiv.org"));
    // A local-sounding label that is not the last one is a public name.
    assert_eq!(host("https://localhost.example/").as_deref(), Some("localhost.example"));
    assert_eq!(host("https://local.example").as_deref(), Some("local.example"));
    // An international name, in Unicode letters or in punycode.
    assert_eq!(
        host("https://b\u{fc}cher.example/").as_deref(),
        Some("b\u{fc}cher.example")
    );
    assert_eq!(
        host("https://B\u{dc}CHER.example").as_deref(),
        Some("b\u{fc}cher.example")
    );
    assert_eq!(
        host("https://xn--bcher-kva.example").as_deref(),
        Some("xn--bcher-kva.example")
    );
    assert_eq!(
        host("https://XN--nxasmq6b.example").as_deref(),
        Some("xn--nxasmq6b.example")
    );
    assert_eq!(
        host("https://\u{65e5}\u{672c}.example").as_deref(),
        Some("\u{65e5}\u{672c}.example")
    );
    assert_eq!(
        host("https://\u{939}\u{93f}\u{902}\u{926}\u{940}.example").as_deref(),
        Some("\u{939}\u{93f}\u{902}\u{926}\u{940}.example")
    );
    for refused in [
        "http://arxiv.org",
        "javascript:alert(1)",
        "https://",
        "https://:443",
        "https://user:pass@arxiv.org",
        "https://@arxiv.org",
        "https://arxiv.org\\@evil.example",
        "https://arxiv.org:99999",
        "https://a..b",
        "https://%61rxiv.org",
        "https://b%C3%BCcher.example",
        "https://xn--.example",
        "https://xn--b\u{fc}cher.example",
        "https://b\u{fc}cher\u{3002}example",
        "https://\u{2603}.example",
        "https://b\u{fc}cher .example",
        "https:b\u{fc}cher.example",
        "https://b\u{fc}cher.example\\x",
        "https://1.2.3",
        "https://0x7f.0.0.1",
        "https://010.0.0.1",
        "https://1.2.3.4.",
        "https://[::1]/",
        // No IP address, and no name only the local network answers.
        "https://10.0.0.1/",
        "https://127.0.0.1:8443/",
        "https://localhost/",
        "https://LOCALHOST:8443/",
        "https://app.localhost./",
        "https://printer.local/",
        "https://Printer.LOCAL./",
        "https://intranet/",
        "https://intranet./",
        "https://wiki.internal/",
        "https://router.home.arpa/",
        "https://nas.lan/",
        // A last label in Unicode: a compatibility form the browser maps to `local` or a digit, or any other.
        "https://app.\u{ff4c}\u{ff4f}\u{ff43}\u{ff41}\u{ff4c}/",
        "https://\u{ff11}\u{ff12}\u{ff17}.0.0.\u{ff11}/",
        "https://example.\u{65e5}\u{672c}/",
    ] {
        assert_eq!(host(refused), None, "{refused}");
    }
}

#[test]
fn css_colours_read_as_the_server_patterns_do() {
    let hex = |text: &str| colour::parse_css(text).map(colour::to_hex);
    assert_eq!(hex("#ABC").as_deref(), Some("#aabbcc"));
    assert_eq!(hex(" #11223380 ").as_deref(), Some("#11223380"));
    assert_eq!(hex("rgb(255 0 0)").as_deref(), Some("#ff0000"));
    assert_eq!(hex("RGBA(255,0 , 0,50%)").as_deref(), Some("#ff000080"));
    assert_eq!(hex("rgb(100% 0% 0% / .5)").as_deref(), Some("#ff000080"));
    assert_eq!(hex("rgb(1. .5 +2)").as_deref(), Some("#010102"));
    assert_eq!(hex("oklch(100% 0 0deg)").as_deref(), Some("#ffffff"));
    assert_eq!(hex("o\u{212A}lch(0 0 0 / 1)").as_deref(), Some("#000000"));
    for refused in [
        "#abcde",
        "#ggg",
        "rgb(255 0)",
        "rgb(2550 0)",
        "rgb(255 0 0 0.5)",
        "rgb(255 0 0))",
        "rgb(.  0 0)",
        "rgb(255 0 0) x",
        "oklch(0.5 0.1% 120)",
        "oklch(0.5,0.1,120)",
        "oklch(1.5 0 0)",
        "oklch(0.5 0.6 0)",
        "oklch(0.5 0.1 120turn)",
        "red",
    ] {
        assert_eq!(hex(refused), None, "{refused}");
    }
}

#[test]
fn names_and_slugs_read_as_the_server_patterns_do() {
    for name in [
        "Paper",
        "Caf\u{e9} 2",
        "\u{65e5}\u{672c}",
        "2 o'clock_v.1-b",
        "\u{661}x",
    ] {
        assert!(account_theme::name_ok(name), "{name}");
    }
    for name in ["", " x", "-x", "a\u{301}", "a!", "a\n", &"x".repeat(41)] {
        assert!(!account_theme::name_ok(name), "{name:?}");
    }
    for slug in ["a", "graphite", "a-1", &format!("a{}", "b".repeat(63))] {
        assert!(account::is_slug(slug), "{slug}");
    }
    for slug in ["", "1a", "-a", "A", "a_b", "\u{e9}", &format!("a{}", "b".repeat(64))] {
        assert!(!account::is_slug(slug), "{slug}");
    }
}
