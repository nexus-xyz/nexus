use futures::StreamExt;
use futures::channel::oneshot;

use super::*;

#[test]
fn prepares_own_login_then_extra_accounts_in_creation_order() {
    let root = tempfile::tempdir().expect("temporary accounts root");
    let agent = SessionAgent::Claude;
    let oldest = root.path().join(agent.as_str()).join("a_2");
    let newest = root.path().join(agent.as_str()).join("a_10");
    std::fs::create_dir_all(&newest).expect("create the newer account");
    std::fs::create_dir_all(&oldest).expect("create the older account");

    let program = PathBuf::from("fake-claude");
    let env = HashMap::from([("TEST_ENV".into(), "plan".into())]);
    let mut probes = vec![];
    let reads = prepare_with(
        [agent],
        |_| Some(program.clone()),
        |_| env.clone(),
        Some(root.path()),
        false,
        |agent, probe, depth| {
            assert_eq!(probe.program, program);
            assert_eq!(probe.env, env);
            assert_eq!(probe.cwd, None);
            assert!(matches!(depth, PlanDepth::Limits));
            let plan = PlanUsage::signed_out(agent, probe.account.clone());
            probes.push((probe.account, probe.dir));
            Some(Box::pin(async move { plan }))
        },
    );

    assert_eq!(
        probes,
        [
            (None, None),
            (Some("a_2".to_owned()), Some(oldest)),
            (Some("a_10".to_owned()), Some(newest))
        ]
    );
    assert_eq!(
        reads.logins(),
        &[
            (agent, None),
            (agent, Some("a_2".to_owned())),
            (agent, Some("a_10".to_owned()))
        ]
    );
}

#[test]
#[cfg(feature = "grok")]
fn on_demand_reads_use_cached_depth_until_live_reads_are_allowed() {
    for allow_live in [false, true] {
        let reads = prepare_with(
            [SessionAgent::Grok],
            |_| Some("fake-grok".into()),
            |_| HashMap::new(),
            None,
            allow_live,
            |agent, probe, depth| {
                assert!(matches!(
                    (allow_live, depth),
                    (false, PlanDepth::CachedOnly) | (true, PlanDepth::Limits)
                ));
                Some(Box::pin(async move { PlanUsage::signed_out(agent, probe.account) }))
            },
        );
        assert_eq!(reads.logins(), &[(SessionAgent::Grok, None)]);
    }
}

#[test]
fn skips_an_agent_without_a_program() {
    let reads = prepare_with(
        [SessionAgent::Claude, SessionAgent::Codex],
        |agent| (agent == SessionAgent::Codex).then(|| "fake-codex".into()),
        |agent| {
            assert_eq!(agent, SessionAgent::Codex);
            HashMap::new()
        },
        None,
        false,
        |agent, probe, _| {
            assert_eq!(agent, SessionAgent::Codex);
            Some(Box::pin(async move { PlanUsage::signed_out(agent, probe.account) }))
        },
    );
    assert_eq!(reads.logins(), &[(SessionAgent::Codex, None)]);
}

#[tokio::test]
async fn yields_fast_login_while_an_earlier_login_is_pending() {
    let (finish, wait) = oneshot::channel();
    let mut wait = Some(wait);
    let reads = prepare_with(
        [SessionAgent::Claude, SessionAgent::Codex],
        |_| Some("fake-agent".into()),
        |_| HashMap::new(),
        None,
        false,
        |agent, probe, _| {
            let wait = wait.take();
            Some(Box::pin(async move {
                if let Some(wait) = wait {
                    wait.await.expect("release the first probe");
                }
                PlanUsage::signed_out(agent, probe.account)
            }))
        },
    );

    let mut results = reads.into_stream();
    let (index, plan) = tokio::time::timeout(std::time::Duration::from_secs(1), results.next())
        .await
        .expect("second probe answers while the first waits")
        .expect("second probe result");
    assert_eq!((index, plan.agent), (1, SessionAgent::Codex));

    finish.send(()).expect("first probe still waits");
    let (index, plan) = results.next().await.expect("first probe result");
    assert_eq!((index, plan.agent), (0, SessionAgent::Claude));
    assert!(results.next().await.is_none());
}
