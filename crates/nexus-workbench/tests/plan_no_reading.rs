use std::collections::HashMap;

use nexus_workbench::plans::{NoReading, claude};

#[tokio::test]
async fn claude_process_failure_returns_a_failed_reason() {
    let dir = tempfile::tempdir().expect("create a Claude fixture");
    let home = dir.path().to_string_lossy().into_owned();
    let env = HashMap::from([
        ("HOME".into(), home.clone()),
        ("USERPROFILE".into(), home),
        ("FAKE_CLAUDE_FAIL_START".into(), "1".into()),
    ]);
    let plan = claude(
        env!("CARGO_BIN_EXE_fake-claude").into(),
        env,
        None,
        Some(dir.path().to_owned()),
    )
    .await;
    assert_eq!(plan.no_reading, Some(NoReading::Failed));
    assert!(!plan.signed_in && plan.limits.is_empty() && plan.error.is_some());
}

#[cfg(feature = "grok")]
#[tokio::test]
async fn grok_distinguishes_failed_reads_required_auth_and_unsupported_builds() {
    use nexus_workbench::event::SessionAgent;
    use nexus_workbench::harness::{PlanDepth, PlanProbe, harness};

    let dir = tempfile::tempdir().expect("create a Grok fixture");
    let home = dir.path().to_string_lossy().into_owned();
    let probe = || PlanProbe {
        program: env!("CARGO_BIN_EXE_fake-agy").into(),
        env: HashMap::from([
            ("GROK_HOME".into(), home.clone()),
            ("FAKE_GROK_DIR".into(), home.clone()),
        ]),
        account: None,
        dir: None,
        cwd: Some(dir.path().to_owned()),
    };
    for (mode, reason) in [
        ("failed", NoReading::Failed),
        ("malformed", NoReading::Failed),
        ("auth", NoReading::SignedOut),
        ("missing", NoReading::Unsupported),
    ] {
        std::fs::write(dir.path().join("billing-mode"), mode).expect("set the fake Grok reply");
        let plan = harness(SessionAgent::Grok)
            .read_plan(probe(), PlanDepth::Limits)
            .expect("Grok billing reader")
            .await;
        assert_eq!(plan.no_reading, Some(reason));
        assert!(!plan.signed_in && plan.limits.is_empty() && plan.error.is_none());
        tokio::time::pause();
        tokio::time::advance(std::time::Duration::from_secs(300)).await;
        tokio::time::resume();
    }
}
