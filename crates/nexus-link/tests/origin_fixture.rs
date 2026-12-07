//! The shared Gateway origin cases (`packages/kit/src/link/origin-v1.fixture.json`, LINK.md, Review decisions): the
//! prologue and the relay proof bind the browser's origin of Gateway's base URL. This test checks the committed file
//! (`NEXUS_LINK_WRITE_FIXTURE=1` writes it) and that `auth::origin` gives each case's origin.

use nexus_link::auth::origin;
use serde_json::{Value, json};

const CASES: [(&str, &str); 12] = [
    ("https://GW.example:443/api", "https://gw.example"),
    ("https://gw.example", "https://gw.example"),
    ("https://gw.example/", "https://gw.example"),
    ("http://gw.example:80/v1", "http://gw.example"),
    ("https://gw.example:8443", "https://gw.example:8443"),
    ("https://me:secret@gw.example/x", "https://gw.example"),
    ("HTTPS://Gateway.Nexus.Example", "https://gateway.nexus.example"),
    ("https://gw.example/v1/x?y=1#z", "https://gw.example"),
    ("http://[::1]:8080/", "http://[::1]:8080"),
    ("https://[2001:DB8::1]:443", "https://[2001:db8::1]"),
    ("http://127.0.0.1:8080", "http://127.0.0.1:8080"),
    ("http://localhost:80", "http://localhost"),
];

fn fixture() -> Value {
    Value::Array(
        CASES
            .iter()
            .map(|(input, origin)| json!({"input": input, "origin": origin}))
            .collect(),
    )
}

#[test]
fn the_shared_origin_fixture_is_this_codes() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/kit/src/link/origin-v1.fixture.json");
    let made = format!("{}\n", serde_json::to_string_pretty(&fixture()).expect("json"));
    if std::env::var_os("NEXUS_LINK_WRITE_FIXTURE").is_some_and(|value| value == "1") {
        std::fs::write(&path, &made).expect("write");
    }
    let committed = std::fs::read_to_string(&path).expect("the committed fixture");
    assert_eq!(committed, made, "run with NEXUS_LINK_WRITE_FIXTURE=1 to write it again");
    let cases: Vec<Value> = serde_json::from_str(&committed).expect("cases");
    for case in cases {
        let (input, want) = (
            case["input"].as_str().expect("input"),
            case["origin"].as_str().expect("origin"),
        );
        assert_eq!(origin(input), want, "{input}");
    }
}
