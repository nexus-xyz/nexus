use super::*;

fn site(url: &str) -> Option<String> {
    site_of(url).map(|site| site.as_str().to_owned())
}

#[test]
fn subdomains_share_a_site_and_hosting_names_do_not() {
    for url in [
        "https://example.com/",
        "https://www.example.com/a",
        "http://mail.example.com:8443/?q=1",
        "HTTPS://EXAMPLE.COM./",
    ] {
        assert_eq!(site(url).as_deref(), Some("example.com"), "{url}");
    }
    assert_eq!(site("https://shop.example.co.uk/").as_deref(), Some("example.co.uk"));
    assert_eq!(site("https://alice.github.io/").as_deref(), Some("alice.github.io"));
    assert_ne!(site("https://alice.github.io/"), site("https://bob.github.io/"));
    // A name that is a public suffix itself covers only itself.
    assert_eq!(site("https://github.io/").as_deref(), Some("github.io"));
    assert_eq!(site("http://intranet:8080/").as_deref(), Some("intranet"));
}

#[test]
fn every_server_on_this_computer_is_one_site() {
    for url in [
        "http://localhost:3000/",
        "http://localhost:5173/",
        "http://127.0.0.1:8080/",
        "http://127.0.0.2/",
        "http://[::1]:9000/",
        "http://0.0.0.0:3000/",
        "http://app.localhost/",
    ] {
        assert_eq!(site(url).as_deref(), Some(THIS_COMPUTER), "{url}");
    }
}

#[test]
fn other_ip_addresses_are_sites_of_their_own() {
    assert_eq!(site("http://192.168.1.10:8000/").as_deref(), Some("192.168.1.10"));
    assert_eq!(site("http://192.168.1.10/"), site("http://192.168.1.10:9/"));
    assert_ne!(site("http://192.168.1.10/"), site("http://192.168.1.11/"));
    assert_eq!(site("http://[2001:db8::1]/").as_deref(), Some("[2001:db8::1]"));
}

#[test]
fn an_address_that_is_no_website_has_no_site() {
    for url in [
        "about:blank",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "data:text/html,hi",
        "chrome://settings",
        "not a url",
        "",
    ] {
        assert_eq!(site(url), None, "{url}");
    }
}

#[test]
fn a_host_is_what_the_browser_says_of_its_tab() {
    assert_eq!(host_of("https://Example.com:443/a").as_deref(), Some("example.com"));
    assert_eq!(host_of("http://localhost:3000/").as_deref(), Some("localhost:3000"));
    assert_eq!(host_of("http://[::1]:9000/").as_deref(), Some("[::1]:9000"));
    assert_eq!(
        host_of("https://bücher.example/").as_deref(),
        Some("xn--bcher-kva.example")
    );
    assert_eq!(host_of("about:blank"), None);
    assert_eq!(
        site_of_host("mail.example.com:8443").as_ref().map(Site::as_str),
        Some("example.com")
    );
}
