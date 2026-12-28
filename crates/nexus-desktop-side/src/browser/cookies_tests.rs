use core::prelude::v1::test;

use super::*;

fn cookie(domain: &str, secure: bool) -> Cookie {
    Cookie {
        domain: domain.into(),
        name: "session".into(),
        value: "v".into(),
        path: "/".into(),
        expires: Some(4_000_000_000),
        secure,
        http_only: true,
        same_site: Some(SameSite::Lax),
    }
}

fn site(name: &str, hosts: &[&str]) -> Site {
    Site {
        name: name.into(),
        hosts: hosts.iter().map(|host| host.to_string()).collect(),
        cookies: 1,
        last_used: None,
    }
}

#[test]
fn the_suggested_site_is_the_pages_host_without_www() {
    assert_eq!(site_of("https://www.github.com/nexus"), "github.com");
    assert_eq!(site_of("https://app.example.com/"), "app.example.com");
    assert_eq!(site_of("http://localhost:3000/"), "");
    assert_eq!(site_of("http://127.0.0.1:8080/"), "");
    assert_eq!(site_of(""), "");
}

#[test]
fn an_empty_discovery_says_so_only_without_failures() {
    let mut found = Sources {
        supported: true,
        ..Sources::default()
    };
    assert!(source_notice(&found).is_some_and(|notice| notice.starts_with("No Chrome")));
    found.warnings.push("Nexus cannot access Chrome profiles.".into());
    assert_eq!(source_notice(&found), None);
    found.supported = false;
    assert_eq!(
        source_notice(&found),
        Some("Importing sign-ins is available on macOS and Linux.")
    );
}

#[test]
fn the_page_site_comes_first_and_a_query_filters_by_name_or_host() {
    let sites = vec![
        site("github.com", &["api.github.com"]),
        site("youtube.com", &["studio.youtube.com"]),
        site("linear.app", &[]),
    ];
    // studio.youtube.com is imported through youtube.com.
    let page = page_site(&sites, "studio.youtube.com");
    assert_eq!(page, Some(1));
    assert_eq!(page_site(&sites, "gitlab.com"), None);
    assert_eq!(page_site(&sites, ""), None);
    assert_eq!(shown(&sites, page, ""), [1, 0, 2]);
    assert_eq!(shown(&sites, None, ""), [0, 1, 2]);
    assert_eq!(shown(&sites, page, " API "), [0]);
    assert_eq!(shown(&sites, page, "studio"), [1]);
    assert_eq!(
        host_hint(&site("youtube.com", &["studio.youtube.com", "www.youtube.com"])),
        "studio, www"
    );
}

#[test]
fn the_all_check_and_the_button_follow_the_picks() {
    assert_eq!(all_mark(0, 3), Mark::Off);
    assert_eq!(all_mark(2, 3), Mark::Part);
    assert_eq!(all_mark(3, 3), Mark::On);
    assert_eq!(import_label(0), "Import");
    assert_eq!(import_label(1), "Import 1 site");
    assert_eq!(import_label(41), "Import 41 sites");
}

#[test]
fn cookies_and_failures_go_to_the_first_picked_site_they_reach() {
    let read = nexus_browser::cookies::Read {
        cookies: vec![cookie(".youtube.com", true), cookie("api.github.com", true)],
        skipped: 2,
        undecrypted: vec!["linear.app".into(), "elsewhere.com".into()],
        warning: Some("The keyring is locked.".into()),
    };
    let sites = vec![
        "studio.youtube.com".to_string(),
        "github.com".into(),
        "linear.app".into(),
    ];
    let read = attribute(read, sites);
    let owners: Vec<usize> = read.cookies.iter().map(|(site, _)| *site).collect();
    assert_eq!(owners, [0, 1]);
    assert_eq!(read.undecrypted, HashSet::from([2]));
    let outcomes = outcomes(&read, &[3, 1]);
    assert_eq!(outcomes, [Outcome::Copied(3), Outcome::Copied(1), Outcome::Failed]);
    assert_eq!(headline(&outcomes), "Signed in to 2 of 3 sites");
    assert_eq!(
        failure_note(&read, &outcomes).as_deref(),
        Some("The keyring is locked.")
    );
}

#[test]
fn the_headline_and_labels_name_what_happened() {
    assert_eq!(headline(&[Outcome::Copied(2)]), "Signed in to 1 site");
    assert_eq!(
        headline(&[Outcome::Copied(2), Outcome::Copied(1)]),
        "Signed in to 2 sites"
    );
    assert_eq!(headline(&[Outcome::Nothing, Outcome::Failed]), "No sign-ins imported");
    assert_eq!(outcome_label(&Outcome::Copied(1)), "1 cookie");
    assert_eq!(outcome_label(&Outcome::Copied(9)), "9 cookies");
    let read = Read {
        cookies: Vec::new(),
        sites: vec!["a.com".into()],
        undecrypted: HashSet::new(),
        warning: None,
    };
    assert_eq!(failure_note(&read, &[Outcome::Nothing]), None);
    assert!(failure_note(&read, &[Outcome::Failed]).is_some());
}

#[test]
fn a_domain_cookie_keeps_its_domain_and_a_host_cookie_its_address() {
    let domain: Value = serde_json::from_str(&set_cookie(7, &cookie(".example.com", true))).unwrap();
    assert_eq!(domain["id"], 7);
    assert_eq!(domain["method"], "Network.setCookie");
    assert_eq!(domain["params"]["domain"], ".example.com");
    assert!(domain["params"].get("url").is_none());
    assert_eq!(domain["params"]["sameSite"], "Lax");
    assert_eq!(domain["params"]["expires"], 4_000_000_000_i64);
    assert_eq!(domain["params"]["httpOnly"], true);
    let host: Value = serde_json::from_str(&set_cookie(8, &cookie("app.example.com", false))).unwrap();
    assert_eq!(host["params"]["url"], "http://app.example.com/");
    assert!(host["params"].get("domain").is_none());
}

#[test]
fn an_answer_says_whether_the_cookie_was_set() {
    assert_eq!(set_answer(r#"{"id":7,"result":{"success":true}}"#), Some((7, true)));
    assert_eq!(set_answer(r#"{"id":7,"result":{}}"#), Some((7, true)));
    assert_eq!(set_answer(r#"{"id":7,"result":{"success":false}}"#), Some((7, false)));
    assert_eq!(
        set_answer(r#"{"id":8,"error":{"message":"Invalid"}}"#),
        Some((8, false))
    );
    assert_eq!(set_answer(r#"{"method":"Page.loadEventFired"}"#), None);
}
