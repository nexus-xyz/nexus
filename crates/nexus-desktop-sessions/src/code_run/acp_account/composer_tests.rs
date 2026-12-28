//! Which message box counts as the person's own, for a proposal of a custom agent.

use std::sync::atomic::AtomicU64;

use super::*;

const SCOPE: &str = "https://gateway.invalid|a";

#[test]
fn composer_provenance_matches_the_sign_in() {
    const CHILD: &str = "ACP_PROPOSAL_COMPOSER_FIXTURE";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .args([
                "--exact",
                "code_run::acp_account::composer_tests::composer_provenance_matches_the_sign_in",
            ])
            .env(CHILD, "1")
            .output()
            .expect("run fixture in isolation from other settings tests");
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        return;
    }
    let (gateway, _) = nexus_desktop_gateway::Gateway::for_authenticated_view_test_at(
        crate::code_run::runtime(),
        "https://gateway.invalid",
        "test-auth-a",
    );
    let (first, _) = gateway.window();
    let (second, _) = gateway.window();
    let canonical: Arc<dyn crate::backend::Backend> = Arc::new(gateway);
    // Desktop uses the app backend for both handles, even for reads from different window sides.
    let account_for = |side: &nexus_desktop_gateway::Gateway| {
        AccountGateway::for_credential(canonical.clone(), side.account_credential().unwrap()).unwrap()
    };
    let slot = mcp_setup::Slot::default();
    let access = DesktopAccess {
        composer: slot.clone(),
        composer_account: account_for(&first),
        execution: ExecutionAuthority::from_read(Arc::new(AtomicU64::new(1)), 1),
    };
    let composer = || access.with_composer_authority(SCOPE, str::to_owned);
    assert!(access.current() && composer().is_none());
    let foreign = AccountGateway::fixture(Arc::new(second.clone()));
    assert!(foreign.current());
    assert_eq!(foreign.url(), access.composer_account.url());
    slot.set(SCOPE, Some((foreign, "Personal".into())));
    assert!(composer().is_none());
    slot.set(
        "https://gateway.invalid|other",
        Some((access.composer_account.clone(), "Personal".into())),
    );
    assert!(composer().is_none());
    slot.set(SCOPE, Some((account_for(&second), "Personal".into())));
    assert!(!crate::desktop_settings::writable());
    assert!(composer().is_some());
    assert_eq!(composer(), slot.authority());
    slot.clear();
    assert!(composer().is_none());
}
