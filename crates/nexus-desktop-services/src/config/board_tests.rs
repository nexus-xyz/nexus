//! The release chooses one workspace. Its server still authorizes every request.
use super::BoardTarget;
use nexus_client::{base::sha256_hex, config::GATEWAY_URL};

const BETA: &str = "0.16.1-beta.2";
const ORIGIN: &str = "https://board-example.prod.factory.nexus.xyz";
const TENANT: &str = "ten_example";

fn target(version: &str, origin: &str, tenant: &str) -> BoardTarget {
    BoardTarget::for_build(
        Some(version),
        Some("https://override.example/w/ten_example"),
        Some(origin),
        Some(&sha256_hex(&[tenant.as_bytes()])),
    )
}

#[test]
fn beta_follows_the_immutable_organization_on_the_official_gateway() {
    let board = target(BETA, ORIGIN, TENANT);
    let expected = format!("{ORIGIN}/w/{TENANT}");
    assert_eq!(board.workspace(GATEWAY_URL, TENANT).as_deref(), Some(expected.as_str()));
    assert_eq!(board.workspace(&format!("{GATEWAY_URL}/"), TENANT), Some(expected));
    for other in ["", "ten_example2", "ten_Example", "nexus", "ten_example/extra"] {
        assert!(board.workspace(GATEWAY_URL, other).is_none());
    }
    for other in [
        "https://gateway.example",
        "https://api.nexus.inc.example",
        "http://api.nexus.inc",
        "https://api.nexus.inc/proxy",
    ] {
        assert!(board.workspace(other, TENANT).is_none());
    }
}

#[test]
fn releases_ignore_the_local_board_switch_and_never_fall_back_to_it() {
    for version in ["0.16.1", "0.0.0-test.1", "0.16.1-dev", "0.16.1-beta", ""] {
        let blocked = target(version, ORIGIN, TENANT);
        assert!(blocked.workspace(GATEWAY_URL, TENANT).is_none(), "{version}");
    }
    let digest = sha256_hex(&[TENANT.as_bytes()]);
    for (origin, id) in [
        (None, Some(digest.as_str())),
        (Some(ORIGIN), None),
        (Some(ORIGIN), Some("")),
        (Some(""), Some("")),
    ] {
        assert!(
            BoardTarget::for_build(Some(BETA), Some("https://override.example/w/ten_example"), origin, id)
                .workspace(GATEWAY_URL, TENANT)
                .is_none()
        );
    }
}

#[test]
fn beta_never_routes_credentials_to_a_different_service_or_path() {
    for url in [
        "http://board-example.prod.factory.nexus.xyz",
        "https://board-example.prod.factory.nexus.xyz.example",
        "https://unauthorized.example",
        "https://test@board-example.prod.factory.nexus.xyz",
        "https://board-example.prod.factory.nexus.xyz:444",
        "https://board-example.prod.factory.nexus.xyz/w/ten_example",
        "https://board-example.prod.factory.nexus.xyz/?query",
        "https://board-example.prod.factory.nexus.xyz/#fragment",
        "http://localhost:8080",
    ] {
        assert!(
            target(BETA, url, TENANT).workspace(GATEWAY_URL, TENANT).is_none(),
            "{url}"
        );
    }
}

#[test]
fn source_builds_need_an_explicit_development_url() {
    let local = "http://localhost:8080/w/ten_example";
    let digest = sha256_hex(&[TENANT.as_bytes()]);
    let build = |url: Option<&str>| BoardTarget::for_build(None, url, Some(ORIGIN), Some(&digest));
    assert!(build(None).workspace(GATEWAY_URL, TENANT).is_none());
    assert_eq!(
        build(Some(local)).workspace("http://localhost:8081", TENANT).as_deref(),
        Some(local)
    );
}
