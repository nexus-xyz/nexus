//! The Grok 1.0.92 ACP handshake, exercised through the same Workbench used by Desktop.
#![cfg(feature = "grok")]
mod support;

use nexus_workbench::event::{Decision, PermissionMode, SessionAgent, TurnStatus, Via, WbEvent};
use nexus_workbench::{NewThread, ThreadPatch};
use support::*;

fn grok(s: &Setup, mode: PermissionMode, text: &str) -> NewThread {
    NewThread {
        agent: SessionAgent::Grok,
        via: Via::Subscription,
        provider: None,
        permission_mode: mode,
        orchestration: false,
        ..new_root(&s.project, text)
    }
}

fn prompts(s: &Setup) -> Vec<String> {
    let log = match std::fs::read_to_string(s.host.memory.join("prompts")) {
        Ok(log) => log,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => panic!("{error}"),
    };
    log.lines()
        .map(|line| {
            let blocks: Vec<serde_json::Value> = serde_json::from_str(line).expect("recorded ACP prompt blocks");
            blocks
                .last()
                .and_then(|block| block["text"].as_str())
                .and_then(|text| text.lines().next())
                .expect("the recorded ACP prompt ends with the user message")
                .to_owned()
        })
        .collect()
}

#[tokio::test]
async fn grok_forwards_approvals_cancels_and_loads_local_history() {
    let s = setup("grok-session", Default::default());
    s.host
        .extra
        .lock()
        .expect("fake process environment")
        .insert("FAKE_GROK_CACHED_LOGIN".into(), "1".into());
    s.host
        .extra
        .lock()
        .expect("fake process environment")
        .insert("XAI_API_KEY".into(), "fake".into());
    std::fs::write(
        s.host.memory.join("config.toml"),
        "[mcp_servers.example.env]\napi_key='fixture'\nmodel='helper'",
    )
    .expect("write the test Grok configuration");
    let thread = s
        .workbench
        .create_thread(grok(&s, PermissionMode::Default, "run ls"))
        .await
        .expect("create the Grok thread");
    let id = &thread.id;
    let ask = approval(&s.workbench, id).await;
    assert_eq!(
        std::fs::read_to_string(s.host.memory.join("modes"))
            .expect("read the fake Grok modes log")
            .trim(),
        "ask"
    );
    s.workbench
        .approve(id, &ask, Decision::Allow, None, None, None)
        .expect("answer the permission request");
    wait_for(&s.workbench, id, |events| turn_ends(events).len() == 1).await;
    assert_eq!(prompts(&s), ["run ls"]);
    assert!(
        std::fs::read_to_string(s.host.memory.join("decisions"))
            .expect("read the fake Grok decisions log")
            .contains("allow-once")
    );
    s.workbench.shutdown().await;
    let reopened = reopen(&s, Default::default());
    reopened.send(id, "run again").await.expect("resume the Grok thread");
    wait_for(&reopened, id, |events| {
        events
            .iter()
            .filter(|event| matches!(event.event, WbEvent::Approval { .. }))
            .count()
            == 2
    })
    .await;
    assert_eq!(prompts(&s), ["run ls", "run again"]);
    assert_eq!(
        std::fs::read_to_string(s.host.memory.join("loads"))
            .expect("read the fake Grok loads log")
            .trim(),
        "fake-agy-session"
    );
    reopened.interrupt(id).expect("cancel the resumed turn");
    let events = wait_for(&reopened, id, |events| turn_ends(events).len() == 2).await;
    assert_eq!(turn_ends(&events).last(), Some(&TurnStatus::Interrupted));
    assert_eq!(
        std::fs::read_to_string(s.host.memory.join("cancels"))
            .expect("read the fake Grok cancels log")
            .trim(),
        "session/cancel"
    );
    reopened.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn grok_rejects_the_offered_permission_and_interrupts_the_turn() {
    let s = setup("grok-reject", Default::default());
    let thread = s
        .workbench
        .create_thread(grok(&s, PermissionMode::Plan, "run ls"))
        .await
        .expect("create the Grok thread");
    let ask = approval(&s.workbench, &thread.id).await;
    s.workbench
        .approve(&thread.id, &ask, Decision::Deny, None, None, None)
        .expect("answer the permission request");
    let events = wait_for(&s.workbench, &thread.id, |events| !turn_ends(events).is_empty()).await;
    assert_eq!(turn_ends(&events), [TurnStatus::Interrupted]);
    let decision: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(s.host.memory.join("decisions")).expect("read the fake Grok decisions log"),
    )
    .expect("parse the recorded permission response");
    assert_eq!(
        decision,
        serde_json::json!({"jsonrpc":"2.0","id":0,"result":{"outcome":{"outcome":"selected","optionId":"reject-once"}}})
    );
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn grok_refuses_competing_auth_signed_out_and_rejected_plan_before_prompt() {
    for (setting, expected) in [
        ("GROK_OIDC_ISSUER", "personal Grok sign-in"),
        ("GROK_AUTH_PATH", "personal Grok sign-in"),
        ("oidc-config", "credential"),
        ("FAKE_GROK_KEY", "subscription-only"),
        ("FAKE_AGY_SIGNED_OUT", "grok login"),
        ("FAKE_CURSOR_REFUSE_PLAN", "Plan refused"),
    ] {
        let s = setup(setting, Default::default());
        if setting == "oidc-config" {
            std::fs::write(
                s.host.memory.join("config.toml"),
                "[auth.oidc]\nissuer='fixture'\nclient_id='test'",
            )
            .expect("write the test Grok configuration");
        } else {
            s.host
                .extra
                .lock()
                .expect("fake process environment")
                .insert(setting.into(), "1".into());
        }
        let thread = s
            .workbench
            .create_thread(grok(&s, PermissionMode::Plan, "pending"))
            .await
            .expect("create the Grok thread");
        wait_for(&s.workbench, &thread.id, |events| {
            events
                .iter()
                .any(|row| matches!(&row.event, WbEvent::Error { text, .. } if text.contains(expected)))
        })
        .await;
        assert!(prompts(&s).is_empty());
        s.workbench.shutdown().await;
        let _ = std::fs::remove_dir_all(&s.root);
    }
}

#[tokio::test]
async fn grok_takes_a_picked_model_and_can_return_to_default_with_or_without_options() {
    for no_options in [false, true] {
        let s = setup("grok-default-model", Default::default());
        if no_options {
            s.host
                .extra
                .lock()
                .expect("fake process environment")
                .insert("FAKE_GROK_NO_MODEL_OPTIONS".into(), "1".into());
        }
        let mut request = grok(&s, PermissionMode::Default, "hello");
        request.model = Some("grok-alt".into());
        let opened = s
            .workbench
            .create_thread(request)
            .await
            .expect("create the Grok thread");
        let id = &opened.id;
        let events = wait_for(&s.workbench, id, |events| !turn_ends(events).is_empty()).await;
        assert_eq!(turn_ends(&events), [TurnStatus::Completed]);
        assert!(!events.iter().any(|row| matches!(
            &row.event,
            WbEvent::Notice { text } if text.contains("did not take this session's model")
        )));
        let models = s.host.memory.join("models");
        assert_eq!(
            std::fs::read_to_string(&models).expect("recorded model").trim(),
            "grok-alt"
        );

        s.workbench
            .update(
                id,
                ThreadPatch {
                    model: Some(None),
                    ..Default::default()
                },
            )
            .expect("pick Default");
        wait_for(&s.workbench, id, |_| thread(&s.workbench, id).model.is_none()).await;
        let picks = std::fs::read_to_string(models).expect("recorded model picks");
        assert_eq!(picks.lines().collect::<Vec<_>>(), ["grok-alt", "grok-build"]);
        s.workbench.shutdown().await;
        let _ = std::fs::remove_dir_all(&s.root);
    }
}

#[tokio::test]
async fn grok_shows_a_notice_when_it_rejects_the_picked_model() {
    let s = setup("grok-model-refused", Default::default());
    let mut request = grok(&s, PermissionMode::Default, "hello");
    request.model = Some("grok-unavailable".into());
    let thread = s
        .workbench
        .create_thread(request)
        .await
        .expect("create the Grok thread");
    let events = wait_for(&s.workbench, &thread.id, |events| !turn_ends(events).is_empty()).await;
    assert!(events.iter().any(|row| matches!(
        &row.event,
        WbEvent::Notice { text }
            if text == "Grok did not take this session's model: Model refused by stand-in"
    )));
    assert_eq!(prompts(&s), ["hello"]);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

fn billing_fixture(s: &Setup) -> nexus_workbench::harness::PlanProbe {
    let profile = s.host.memory.join("grok-profile");
    std::fs::create_dir_all(profile.join("logs")).unwrap();
    std::fs::write(
        profile.join("auth.json"),
        r#"{"fixture":{"auth_mode":"oidc","refresh_token":"offline-fixture"}}"#,
    )
    .unwrap();
    std::fs::write(
        profile.join("logs/unified.jsonl"),
        r#"{"msg":"billing: fetched credits config","ts":"2026-12-01T15:43:21.818Z","ctx":{"config":{"creditUsagePercent":3.0,"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","end":"2099-12-03T20:05:30.101+00:00"}},"subscriptionTier":"Free"}}"#,
    ).unwrap();
    let mut env = s.host.extra.lock().unwrap();
    env.insert("GROK_HOME".into(), profile.to_string_lossy().into_owned());
    let mut env = env.clone();
    env.insert("FAKE_GROK_DIR".into(), s.host.memory.to_string_lossy().into_owned());
    nexus_workbench::harness::PlanProbe {
        program: env!("CARGO_BIN_EXE_fake-agy").into(),
        env,
        account: None,
        dir: None,
        cwd: Some(s.root.clone()),
    }
}

async fn read_billing(probe: &nexus_workbench::harness::PlanProbe) -> nexus_workbench::plans::PlanUsage {
    use nexus_workbench::harness::{PlanDepth, PlanProbe, harness};
    harness(SessionAgent::Grok)
        .read_plan(
            PlanProbe {
                program: probe.program.clone(),
                env: probe.env.clone(),
                account: None,
                dir: None,
                cwd: probe.cwd.clone(),
            },
            PlanDepth::Limits,
        )
        .expect("Grok billing reader")
        .await
}

fn billing_requests(s: &Setup) -> usize {
    std::fs::read_to_string(s.host.memory.join("billing"))
        .unwrap_or_default()
        .lines()
        .count()
}

async fn advance_billing_time(seconds: u64) {
    tokio::time::pause();
    tokio::time::advance(std::time::Duration::from_secs(seconds)).await;
    tokio::time::resume();
}

#[tokio::test]
async fn billing_is_live_and_independent_of_turns_and_falls_back_when_unavailable() {
    use std::sync::atomic::Ordering;

    let s = setup("grok-billing", Default::default());
    let probe = billing_fixture(&s);
    s.host.grok_billing.store(true, Ordering::SeqCst);
    let thread = s
        .workbench
        .create_thread(grok(&s, PermissionMode::Default, "hello"))
        .await
        .unwrap();
    answered(&s.workbench, &thread.id, "hello").await;
    until("Grok publishes a live billing report", || {
        !s.host.grok_reports.lock().unwrap().is_empty()
    })
    .await;
    let live = read_billing(&probe).await;
    assert_eq!(live.limits[0].used_percent, 9.);
    assert!(live.log_checked_at.is_none());
    assert_eq!(live.plan.as_deref(), Some("Free"));
    assert!(live.fetched_at.is_some());
    assert_eq!(
        std::fs::read_to_string(s.host.memory.join("args"))
            .unwrap()
            .lines()
            .count(),
        1,
        "the plan probe reused the session, without a second process"
    );

    trigger_with(&s, "billing-mode", "failed");
    let prior = billing_requests(&s);
    s.workbench.send(&thread.id, "billing can fail").await.unwrap();
    answered(&s.workbench, &thread.id, "billing can fail").await;
    until("a request after the turn", || billing_requests(&s) > prior).await;
    assert_eq!(read_billing(&probe).await, live);

    trigger_with(&s, "billing-mode", "hang");
    let prior = billing_requests(&s);
    s.workbench.send(&thread.id, "start the hanging bill").await.unwrap();
    answered(&s.workbench, &thread.id, "start the hanging bill").await;
    until("the agent leaves a billing request unanswered", || {
        billing_requests(&s) > prior
    })
    .await;
    s.workbench
        .send(&thread.id, "another turn still finishes")
        .await
        .unwrap();
    let turns = answered(&s.workbench, &thread.id, "another turn still finishes").await;
    assert_eq!(
        turns.iter().rev().find_map(|event| match event.event {
            WbEvent::TurnEnd { status, .. } => Some(status),
            _ => None,
        }),
        Some(TurnStatus::Completed)
    );
    assert_eq!(read_billing(&probe).await, live);

    // The hanging request times out. The next requested bill says that this build lacks the method.
    trigger_with(&s, "billing-mode", "missing");
    advance_billing_time(10).await;
    until("the log fallback is published", || {
        s.host.grok_reports.lock().unwrap().iter().any(|report| {
            report
                .snapshot
                .as_ref()
                .is_some_and(|plan| plan.log_checked_at.is_some() && plan.limits[0].used_percent == 3.)
        })
    })
    .await;
    let count = billing_requests(&s);
    s.workbench.send(&thread.id, "no more polling").await.unwrap();
    answered(&s.workbench, &thread.id, "no more polling").await;
    assert_eq!(billing_requests(&s), count);
    s.workbench.stop(&thread.id).unwrap();
    until_stopped(&s.workbench, &thread.id).await;
    assert!(read_billing(&probe).await.log_checked_at.is_some());
    assert_eq!(
        std::fs::read_to_string(s.host.memory.join("args"))
            .unwrap()
            .lines()
            .count(),
        1,
        "the missing method is remembered for that executable"
    );

    // A different path may support billing. Between probes it reuses the live reading.
    let other = setup("grok-background-billing", Default::default());
    let mut probe = billing_fixture(&other);
    let program = other.host.memory.join(if cfg!(windows) { "grok.exe" } else { "grok" });
    std::fs::copy(&probe.program, &program).unwrap();
    probe.program = program;
    let live = read_billing(&probe).await;
    assert_eq!(live.limits[0].used_percent, 9.);
    assert!(live.log_checked_at.is_none());
    assert!(!other.host.memory.join("prompts").exists());
    trigger_with(&other, "billing-mode", "hang");
    assert_eq!(read_billing(&probe).await, live);
    assert_eq!(billing_requests(&other), 1);

    advance_billing_time(300).await;
    let pending = read_billing(&probe);
    tokio::pin!(pending);
    tokio::select! {
        _ = &mut pending => panic!("the probe answered without a billing reply"),
        () = until("the background probe requests billing", || billing_requests(&other) == 2) => {}
    }
    advance_billing_time(10).await;
    let fallback = tokio::time::timeout(std::time::Duration::from_secs(2), pending)
        .await
        .expect("the Grok probe has a ten-second deadline");
    assert!(fallback.log_checked_at.is_some());
    assert_eq!(fallback.limits[0].used_percent, 3.);

    trigger_with(&other, "billing-mode", "missing");
    advance_billing_time(300).await;
    assert_eq!(read_billing(&probe).await.limits[0].used_percent, 3.);
    assert_eq!(billing_requests(&other), 3);
    advance_billing_time(300).await;
    assert_eq!(read_billing(&probe).await.limits[0].used_percent, 3.);
    assert_eq!(billing_requests(&other), 3, "background remembers a missing method too");
}
