//! The same person's sign-ins kept in the background while runs started on them go on.

use super::*;

const GATEWAY: &str = "https://gateway.invalid";
const ORG_A: &str = "https://gateway.invalid|org_a";
const ORG_B: &str = "https://gateway.invalid|org_b";

fn identity(token: &str) -> String {
    nexus_workbench::session_choice::sign_in_identity(token)
}

/// The app's service, signed in to `org_a`, then switched by the same person to `org_b`.
fn switched() -> HeadlessHost {
    let host = HeadlessHost::new(
        None,
        std::env::temp_dir(),
        Hub::new(),
        Shell::sh(),
        false,
        LocalProvidersOptIn::Disabled,
    );
    host.sign_in(GATEWAY, "nxc_a", ORG_A);
    host.sign_in_keeping(GATEWAY, "nxc_b", ORG_B, true);
    host
}

#[test]
fn a_switch_by_the_same_person_keeps_the_sign_in_it_left() {
    let host = switched();
    assert_eq!(host.signed_in(), (ORG_B.to_owned(), identity("nxc_b")));
    assert_eq!(host.background_signed_in(), [(ORG_A.to_owned(), identity("nxc_a"))]);
    assert!(host.holds_sign_in(ORG_A, &identity("nxc_a")));
    // A session of the organization left starts on its own sign-in, never the one shown.
    assert_eq!(
        host.sign_in_for(&SessionScope::from(ORG_A)).token.as_deref(),
        Some("nxc_a")
    );
}

#[test]
fn a_switch_back_with_the_same_token_makes_the_kept_sign_in_current_again() {
    let host = switched();
    host.sign_in_keeping(GATEWAY, "nxc_a", ORG_A, true);
    assert_eq!(host.signed_in(), (ORG_A.to_owned(), identity("nxc_a")));
    assert_eq!(host.background_signed_in(), [(ORG_B.to_owned(), identity("nxc_b"))]);
}

#[test]
fn someone_elses_sign_in_drops_every_kept_sign_in() {
    let host = switched();
    host.sign_in_keeping(GATEWAY, "nxc_theirs", ORG_B, false);
    assert!(host.background_signed_in().is_empty());
    assert!(!host.holds_sign_in(ORG_A, &identity("nxc_a")));
}

#[test]
fn a_sign_out_drops_every_kept_sign_in() {
    let host = switched();
    host.sign_out();
    assert!(host.background_signed_in().is_empty());
    assert!(!host.holds_sign_in(ORG_A, &identity("nxc_a")));
}

/// A run's Gateway calls (its cloud children, its bot tools) go with its own organization's token: the current one
/// for the organization shown, the kept one for the organization left, and none for any other, never the shown one's.
#[test]
fn a_runs_gateway_calls_go_with_its_own_organizations_sign_in_only() {
    let host = switched();
    let token = |scope: &str| host.sign_in_of(scope).and_then(|sign_in| sign_in.token);
    assert_eq!(token(ORG_A).as_deref(), Some("nxc_a"));
    assert_eq!(token(ORG_B).as_deref(), Some("nxc_b"));
    let elsewhere = "https://gateway.invalid|org_c";
    assert_eq!(token(elsewhere), None);
    for scope in [ORG_A, ORG_B] {
        assert!(host.bots_gateway_for(scope, scope == ORG_B).is_some(), "{scope}");
        assert!(host.cloud_sessions_for(scope, scope == ORG_B).is_some(), "{scope}");
    }
    // Even when the workbench takes it for the organization shown, another organization gets no client.
    assert!(host.bots_gateway_for(elsewhere, true).is_none());
    assert!(host.cloud_sessions_for(elsewhere, true).is_none());
}

/// A sign-out leaves the organization left no client: its runs' Gateway calls stop with it.
#[test]
fn a_sign_out_leaves_the_organization_left_no_gateway_client() {
    let host = switched();
    host.sign_out();
    assert!(host.sign_in_of(ORG_A).is_none());
    assert!(host.bots_gateway_for(ORG_A, false).is_none());
    assert!(host.cloud_sessions_for(ORG_A, false).is_none());
}

#[test]
fn a_kept_sign_in_goes_once_no_run_holds_it() {
    let host = switched();
    let held = [(ORG_A.to_owned(), identity("nxc_a"))];
    host.runs_hold(&held);
    assert_eq!(host.background_signed_in(), held);
    host.runs_hold(&[]);
    assert!(host.background_signed_in().is_empty());
}
