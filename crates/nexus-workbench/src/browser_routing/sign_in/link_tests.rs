use super::*;

const GOOGLE: &str =
    "https://accounts.google.com/o/oauth2/auth?client_id=x&redirect_uri=http%3A%2F%2Flocalhost%3A8085%2F&state=s";

#[test]
fn a_sign_in_link_names_its_site_and_its_loopback_callback() {
    let link = Link::parse(GOOGLE).expect("a link");
    assert_eq!(link.url, GOOGLE);
    assert_eq!(link.site.as_str(), "google.com");
    assert_eq!(
        link.callback,
        Some(Callback {
            port: 8085,
            path: "/".into()
        })
    );
}

#[test]
fn only_one_loopback_redirect_with_a_port_is_a_callback() {
    for url in [
        // No redirect.
        "https://www.npmjs.com/login?next=/login/cli/abc",
        // A redirect that leaves the machine.
        "https://idp.example/auth?redirect_uri=https%3A%2F%2Fapp.example%2Fcb",
        // Two redirects: which one is meant is unclear.
        "https://idp.example/auth?redirect_uri=http%3A%2F%2Flocalhost%3A1%2F&redirect_uri=http%3A%2F%2Flocalhost%3A2%2F",
        // No port: the default port 80 is no CLI's.
        "https://idp.example/auth?redirect_uri=http%3A%2F%2Flocalhost%2Fcb",
        // A name that only starts like localhost.
        "https://idp.example/auth?redirect_uri=http%3A%2F%2Flocalhost.example%3A9000%2F",
    ] {
        assert_eq!(Link::parse(url).expect("a link").callback, None, "{url}");
    }
    let ipv6 = "https://idp.example/auth?redirect_uri=http%3A%2F%2F%5B%3A%3A1%5D%3A9005%2Fcallback";
    assert_eq!(
        Link::parse(ipv6).expect("a link").callback,
        Some(Callback {
            port: 9005,
            path: "/callback".into()
        })
    );
}

#[test]
fn nexus_opens_only_web_links_that_leave_the_machine() {
    for text in [
        "",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "/home/user/report.html",
        "https://user:pw@idp.example/",
        "http://localhost:3000/",
        "http://127.0.0.1:8888/?token=t",
        "https://idp.example/\nsecond",
    ] {
        assert!(Link::parse(text).is_err(), "{text:?}");
    }
    assert!(Link::parse(&format!("https://idp.example/?q={}", "x".repeat(MAX_LINK))).is_err());
}

#[test]
fn the_callback_is_its_port_and_its_path_on_a_loopback_host() {
    let callback = Callback {
        port: 9005,
        path: "/callback".into(),
    };
    let url = |text: &str| Url::parse(text).expect("a url");
    for hit in [
        "http://localhost:9005/callback?code=c",
        "http://127.0.0.1:9005/callback/",
        "http://[::1]:9005/callback/done",
    ] {
        assert!(callback.matches(&url(hit)), "{hit}");
    }
    for miss in [
        "http://localhost:9006/callback",
        "http://localhost:9005/callbackx",
        "http://localhost:9005/other",
        "https://localhost:9005/callback",
        "http://example.com:9005/callback",
        "http://me:pw@localhost:9005/callback",
    ] {
        assert!(!callback.matches(&url(miss)), "{miss}");
    }
    let root = Callback {
        port: 8085,
        path: "/".into(),
    };
    assert!(root.matches(&url("http://localhost:8085/?code=c")));
    assert!(root.matches(&url("http://localhost:8085/anything")));
}
