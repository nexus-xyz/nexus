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

#[test]
fn a_kept_sign_in_goes_once_no_run_holds_it() {
    let host = switched();
    let held = [(ORG_A.to_owned(), identity("nxc_a"))];
    host.runs_hold(&held);
    assert_eq!(host.background_signed_in(), held);
    host.runs_hold(&[]);
    assert!(host.background_signed_in().is_empty());
}
