//! "Enable Remote control on this computer?": only the person's answer here sets it.
use super::*;

#[tokio::test]
async fn only_the_persons_answer_here_sets_the_consent() {
    let f = Fixture::new();
    f.backend.controls.store(true, Ordering::SeqCst);
    f.backend.gateway_trust.store(true, Ordering::SeqCst);
    let identity = f.backend.identity.clone();
    let backend = f.backend.clone() as Arc<dyn Backend>;
    assert_eq!(f.wb.code_control().expect("settings").consent, None, "not asked yet");

    // Remote control turned on by the switch, by a pairing's grant, and a mailbox pass that read Gateway: no answer.
    f.wb.set_code_control(true).expect("on");
    crate::session_sync::control_loop::set_granted_control(&f.wb.store(), &identity, DeviceTrust::Gateway, true)
        .expect("grant");
    f.wb.control_sessions_once().await;
    assert_eq!(f.wb.code_control().expect("settings").consent, None);
    assert!(!f.wb.serves_sessions(backend.as_ref()), "no serve socket without a yes");

    // A no keeps the switch as it is; a yes turns Remote control on.
    f.wb.set_code_control(false).expect("off");
    let no = f.wb.answer_remote_control(false).expect("no");
    assert_eq!((no.consent, no.enabled), (Some(false), false));
    let yes = f.wb.answer_remote_control(true).expect("yes");
    assert_eq!((yes.consent, yes.enabled), (Some(true), true));
    assert!(f.wb.serves_sessions(backend.as_ref()));

    // Turning Remote control off takes the yes back, here and in Gateway.
    f.wb.set_code_control(false).expect("off");
    assert!(!f.wb.serves_sessions(backend.as_ref()));
    assert_eq!(f.wb.code_control().expect("settings").consent, Some(false));
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        *f.backend.consents.lock().expect("consents"),
        [false, true, false],
        "Gateway hears each answer: the no, the yes, and the yes taken back"
    );
}

#[tokio::test]
async fn signing_out_withdraws_the_yes_and_the_next_sign_in_asks_again() {
    let f = Fixture::new();
    f.backend.controls.store(true, Ordering::SeqCst);
    f.backend.gateway_trust.store(true, Ordering::SeqCst);
    let backend = f.backend.clone() as Arc<dyn Backend>;
    f.wb.answer_remote_control(true).expect("yes");
    // Gateway hears the yes in the background.
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    f.wb.sign_out_remote_control().await;
    assert_eq!(
        *f.backend.consents.lock().expect("consents"),
        [true, false],
        "Gateway forgets the yes before the token goes"
    );
    assert_eq!(f.wb.code_control().expect("settings").consent, None, "asked again");
    assert!(!f.wb.serves_sessions(backend.as_ref()));
}

#[tokio::test]
async fn an_end_to_end_organization_is_not_asked_and_does_not_serve() {
    let f = Fixture::new();
    f.backend.controls.store(true, Ordering::SeqCst);
    f.backend.gateway_trust.store(true, Ordering::SeqCst);
    let backend = f.backend.clone() as Arc<dyn Backend>;
    let asks = |f: &Fixture| crate::device_link::consent::asks(&f.wb.code_control().expect("settings"));
    assert!(!asks(&f), "not before Gateway said");
    let identity = f.backend.identity.clone();
    f.wb.set_end_to_end_org(&identity, false);
    assert!(asks(&f));
    f.wb.answer_remote_control(true).expect("yes");
    assert!(f.wb.serves_sessions(backend.as_ref()));
    f.wb.set_end_to_end_org(&identity, true);
    assert!(!f.wb.serves_sessions(backend.as_ref()), "sealed even after a yes");
    f.wb.set_code_control(false).expect("off");
    assert!(!asks(&f), "never asked in an end-to-end organization");
}

/// A CLI's or a server's answer: kept in its own store, and Gateway hears it before the call returns.
#[tokio::test]
async fn a_process_without_the_app_keeps_the_answer_and_tells_gateway_before_it_returns() {
    use crate::device_link::consent_answer::{Answerer, Standing};
    let backend = FakeBackend::new("user_cli");
    let store = Store::in_memory().expect("store");
    let answerer = Answerer::new(&store, backend.as_ref());
    let identity = backend.identity.clone();

    assert!(
        answerer.standing().await.is_err(),
        "nobody is asked before Gateway said"
    );
    *backend.end_to_end.lock().expect("e2e") = Some(false);
    assert_eq!(answerer.standing().await, Ok(Standing::Unanswered));

    answerer.answer(true).await.expect("yes");
    assert_eq!(answerer.standing().await, Ok(Standing::Answered(true)));
    assert!(
        store.control_enabled(&identity).expect("switch"),
        "a yes turns Remote control on"
    );
    *backend.end_to_end.lock().expect("e2e") = None;
    assert_eq!(
        answerer.standing().await,
        Ok(Standing::Answered(true)),
        "Gateway down: the answer here stands"
    );

    assert_eq!(answerer.withdraw().await, Ok(true));
    assert_eq!(answerer.withdraw().await, Ok(false), "nothing left to take back");
    assert_eq!(answerer.kept(), Ok(Some(false)));
    answerer.answer(true).await.expect("yes again");
    answerer.sign_out().await.expect("signed out");
    assert_eq!(answerer.kept(), Ok(None), "the next sign-in asks again");
    assert_eq!(
        *backend.consents.lock().expect("consents"),
        [true, false, true, false],
        "Gateway hears each yes and each withdrawal"
    );

    *backend.end_to_end.lock().expect("e2e") = Some(true);
    answerer.answer(true).await.expect("yes");
    assert_eq!(
        answerer.standing().await,
        Ok(Standing::EndToEnd),
        "an end-to-end organization wins"
    );
}

#[test]
fn nexus_devices_serve_follows_the_answer_the_cli_keeps() {
    use crate::device_link::consent_answer::follow;
    let identity = FakeBackend::new("user_cli").identity.clone();
    let (log, served) = (Store::in_memory().expect("log"), Store::in_memory().expect("served"));
    log.set_remote_control_consent(&identity, true, 1).expect("yes");
    follow(&log, &served, &identity).expect("follow");
    assert_eq!(served.remote_control_consent(&identity), Ok(Some(true)));
    log.forget_remote_control_consent(&identity).expect("signed out");
    follow(&log, &served, &identity).expect("follow");
    assert_eq!(served.remote_control_consent(&identity), Ok(None));
}

#[tokio::test]
async fn another_accounts_end_to_end_answer_does_not_hold_this_one_back() {
    let f = Fixture::new();
    f.backend.controls.store(true, Ordering::SeqCst);
    f.backend.gateway_trust.store(true, Ordering::SeqCst);
    let backend = f.backend.clone() as Arc<dyn Backend>;
    let identity = f.backend.identity.clone();
    f.wb.set_end_to_end_org(&identity, false);
    f.wb.answer_remote_control(true).expect("yes");

    // The account signed in before a switch: its end-to-end organization and refused socket are its own.
    let before = Identity {
        user: format!("{}-before", identity.user),
        ..identity.clone()
    };
    f.wb.set_end_to_end_org(&before, true);
    let refused = crate::device_link::serve::tagged(&before, "refused:end_to_end_org");
    f.wb.store()
        .set_link_setting(crate::device_link::serve::STATE_KEY, &refused)
        .expect("refused");
    assert_eq!(f.wb.end_to_end_org(&identity), None, "Gateway is asked again");
    assert!(f.wb.serves_sessions(backend.as_ref()));
}

/// Older apps send their last sign-in with the answer: the engine takes the yes, however old that time is.
#[tokio::test]
async fn an_older_apps_answer_with_its_sign_in_time_is_still_taken() {
    let f = Fixture::new();
    f.backend.controls.store(true, Ordering::SeqCst);
    f.backend.gateway_trust.store(true, Ordering::SeqCst);
    let api = crate::api::Api::new(f.wb.clone(), Arc::new(NoMachine));
    let args = serde_json::json!({"accept": true, "signedInAt": 1});
    api.call("wb_remote_control_answer", args).await.expect("yes");
    assert_eq!(f.wb.code_control().expect("settings").consent, Some(true));
}

struct NoMachine;

impl crate::api::Machine for NoMachine {
    fn tool_path(&self) -> String {
        String::new()
    }
    fn home(&self) -> crate::Result<std::path::PathBuf> {
        Err("no home".into())
    }
    fn agent(&self, agent: crate::event::SessionAgent) -> crate::api::AgentInfo {
        crate::api::AgentInfo {
            agent,
            path: None,
            version: None,
            models: None,
            problem: None,
        }
    }
    fn subscriptions_allowed(&self) -> futures_util::future::BoxFuture<'static, bool> {
        Box::pin(async { false })
    }
}
