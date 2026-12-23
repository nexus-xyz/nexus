use super::*;

fn claim(workbench: Value) -> Value {
    json!({
        "run": { "id": "brun_1", "attempt": 1 },
        "token": "tok",
        "bot": { "name": "Morning triage", "agent": "claude-code", "model": "opus", "pays": "plan" },
        "trigger": { "filter": { "workbench": workbench } },
        "prompt": "Triage the new issues",
    })
}

#[test]
fn a_claim_starts_the_session_its_schedule_would() {
    let new = new_thread(
        &claim(json!({
            "projectId": "p_1", "worktree": true, "permissionMode": "acceptEdits", "via": "subscription",
        })),
        false,
        &[],
    )
    .expect("a session");
    assert_eq!(new.project_id, "p_1");
    assert_eq!(new.agent, SessionAgent::Claude);
    assert_eq!(new.model.as_deref(), Some("opus"));
    assert_eq!(new.permission_mode, PermissionMode::AcceptEdits);
    assert_eq!(new.via, Via::Subscription);
    assert!(new.worktree.is_some());
    assert_eq!(new.text, "Triage the new issues");
}

#[test]
fn a_claim_without_a_project_or_with_an_unknown_agent_starts_nothing() {
    assert_eq!(
        new_thread(&claim(json!({})), false, &[]).err().as_deref(),
        Some(NO_PROJECT)
    );
    let mut odd = claim(json!({ "projectId": "p_1" }));
    odd["bot"]["agent"] = json!("someone-else");
    assert!(new_thread(&odd, false, &[]).is_err());
    // No payment named: the bot's own.
    let plain = new_thread(&claim(json!({ "projectId": "p_1" })), false, &[]).expect("a session");
    assert_eq!(plain.via, Via::Subscription);
    assert_eq!(plain.permission_mode, PermissionMode::Default);
    assert!(plain.worktree.is_none());
}

fn link(project: &str, local: &str, manual: bool) -> ProjectLink {
    ProjectLink {
        gateway_project_id: project.into(),
        repo_key: "github.com/acme/web".into(),
        local_project_id: local.into(),
        manual,
        linked_at: 0,
        rev: 0,
    }
}

#[test]
fn a_run_with_no_trigger_works_in_the_bots_one_folder_here() {
    // A person's message or Run now: no trigger, so no project in it.
    let mut message = claim(json!(null));
    message["trigger"] = json!(null);
    message["bot"]["projects"] = json!(["prj_web", "prj_api"]);
    let started = |links: &[ProjectLink]| new_thread(&message, false, links).map(|new| new.project_id);
    // The one folder linked to one of its projects.
    assert_eq!(started(&[link("prj_web", "l_web", false)]), Ok("l_web".into()));
    // A folder the person put in a project wins over one that only shares its repository.
    let both = [link("prj_web", "l_clone", false), link("prj_api", "l_api", true)];
    assert_eq!(started(&both), Ok("l_api".into()));
    // Two folders of one kind: no guess, and the chat says what to do.
    let two = [link("prj_web", "l_web", false), link("prj_api", "l_api", false)];
    assert_eq!(started(&two), Err(PROJECT_UNCLEAR.into()));
    // The same folder through two projects is one folder.
    let same = [link("prj_web", "l_mono", false), link("prj_api", "l_mono", false)];
    assert_eq!(started(&same), Ok("l_mono".into()));
    // A link to a project the bot does not work in, or none: not here.
    assert_eq!(started(&[link("prj_other", "l_o", true)]), Err(PROJECT_NOT_HERE.into()));
    assert_eq!(started(&[]), Err(PROJECT_NOT_HERE.into()));
    // The trigger's project still wins.
    let mut moved = message.clone();
    moved["trigger"] = json!({ "filter": { "workbench": { "projectId": "p_1" } } });
    let new = new_thread(&moved, false, &[link("prj_web", "l_web", true)]).expect("a session");
    assert_eq!(new.project_id, "p_1");
}

#[test]
fn a_bot_named_by_the_sessions_claude_id_runs_claude_code() {
    let mut made_in_the_app = claim(json!({ "projectId": "p_1" }));
    made_in_the_app["bot"]["agent"] = json!("claude");
    let new = new_thread(&made_in_the_app, false, &[]).expect("a session");
    assert_eq!(new.agent, SessionAgent::Claude);
}

#[test]
fn agents_round_trip_through_gateway_names() {
    for agent in [
        SessionAgent::Claude,
        SessionAgent::Codex,
        SessionAgent::Nexus,
        SessionAgent::Antigravity,
    ] {
        assert_eq!(agent_of(agent_id(agent).expect("built-in agent")), Some(agent));
    }
    assert_eq!(agent_of("nope"), None);
}

fn text(text: &str) -> WbEvent {
    WbEvent::Text {
        id: "t".into(),
        text: text.into(),
        parent: None,
    }
}

fn end(status: TurnStatus, error: Option<&str>) -> WbEvent {
    WbEvent::TurnEnd {
        turn_id: "1".into(),
        status,
        cost_usd: None,
        duration_ms: 1,
        error: error.map(str::to_string),
        cursor: None,
    }
}

#[test]
fn the_first_turn_end_says_done_and_the_last_message() {
    assert_eq!(first_turn(&[text("working")]), None);
    assert_eq!(
        first_turn(&[
            text("a"),
            text("done\nOUTCOME: all green"),
            end(TurnStatus::Completed, None),
            text("later")
        ]),
        Some(TurnEnded {
            done: true,
            last: Some("done\nOUTCOME: all green".into()),
            failure: None,
        })
    );
}

/// How a run that began finishes once its session's first turn is `events`.
fn finished(events: &[WbEvent]) -> Step {
    next_step(&held(true, Some("t_1")), first_turn(events), false, 500)
}

fn failed(outcome: &str) -> Step {
    Step::Finish {
        done: false,
        outcome: Some(outcome.into()),
        reply: None,
    }
}

#[test]
fn a_failed_turn_says_why_in_a_fixed_line_and_never_in_the_agents_words() {
    // Claude Code says an expired sign-in in its answer; the turn's error may say it instead.
    let said = "Failed to authenticate. API Error: 401 {\"type\":\"error\",\"error\":{\"type\":\"authentication_error\",\
                \"message\":\"OAuth token has expired.\"}}";
    assert_eq!(
        finished(&[text(said), end(TurnStatus::Error, None)]),
        failed(run_failure::SIGNED_OUT)
    );
    let error = "Failed to authenticate: OAuth session expired";
    assert_eq!(
        finished(&[end(TurnStatus::Error, Some(error))]),
        failed(run_failure::SIGNED_OUT)
    );
    // An error event says a limit; the provider was busy; anything else.
    let limit = WbEvent::Error {
        text: "API Error: 402".into(),
        detail: Some("billing_error".into()),
    };
    assert_eq!(
        finished(&[limit, end(TurnStatus::Error, None)]),
        failed(run_failure::AT_LIMIT)
    );
    let busy = "API Error: 529 Overloaded";
    assert_eq!(
        finished(&[end(TurnStatus::Error, Some(busy))]),
        failed(run_failure::BUSY)
    );
    let other = "half done, then: /home/me/acme/.env not found";
    assert_eq!(
        finished(&[text(other), end(TurnStatus::Error, None)]),
        failed(run_failure::FAILED)
    );
    // The agent's own outcome line still wins.
    let own = "OUTCOME: stopped: the tests need a database";
    assert_eq!(
        finished(&[text(own), end(TurnStatus::Error, None)]),
        failed("stopped: the tests need a database")
    );
}

#[test]
fn the_outcome_is_the_last_outcome_line_else_the_last_line() {
    assert_eq!(outcome_of("did it\nOUTCOME: e2e green\n").as_deref(), Some("e2e green"));
    assert_eq!(outcome_of("first\nlast line").as_deref(), Some("last line"));
    assert_eq!(outcome_of("  \n "), None);
}

fn held(began: bool, thread_id: Option<&str>) -> HeldRun {
    HeldRun {
        run_id: "brun_1".into(),
        token: "tok".into(),
        lease_until_ms: 1_000,
        claimed_at: 0,
        began,
        thread_id: thread_id.map(str::to_string),
        claim: claim(json!({ "projectId": "p_1" })),
    }
}

#[test]
fn a_held_run_picks_up_where_it_stood() {
    // Its session's first turn ended: finished, done as the turn says, with the outcome line.
    assert_eq!(
        finished(&[text("did it\nOUTCOME: all green"), end(TurnStatus::Completed, None)]),
        Step::Finish {
            done: true,
            outcome: Some("all green".into()),
            reply: Some("did it\nOUTCOME: all green".into()),
        }
    );
    // Its agent still runs: renewed.
    assert_eq!(next_step(&held(true, Some("t_1")), None, true, 500), Step::Renew);
    // Its agent is gone with the app it ran in: failed, saying why.
    assert_eq!(
        next_step(&held(true, Some("t_1")), None, false, 500),
        Step::Finish {
            done: false,
            outcome: Some(AGENT_GONE.into()),
            reply: None,
        }
    );
    // The turn began but no session was saved: failed, never started twice.
    assert_eq!(
        next_step(&held(true, None), None, false, 500),
        Step::Finish {
            done: false,
            outcome: Some(NEVER_STARTED.into()),
            reply: None,
        }
    );
    // Claimed, never begun: started now while the lease holds, else released to the queue.
    assert_eq!(next_step(&held(false, None), None, false, 500), Step::Start);
    assert_eq!(next_step(&held(false, None), None, false, 1_000), Step::Release);
}

#[test]
fn the_store_keeps_held_runs_across_a_restart() {
    let store = crate::store::Store::in_memory().expect("store");
    let mut first = held(false, None);
    first.claimed_at = 2;
    let mut second = held(true, Some("t_2"));
    second.run_id = "brun_2".into();
    second.claimed_at = 1;
    store.save_held_bot_run("org", &first).expect("saves");
    store.save_held_bot_run("org", &second).expect("saves");
    let mut elsewhere = held(false, None);
    elsewhere.run_id = "brun_3".into();
    store.save_held_bot_run("other", &elsewhere).expect("saves");
    // Oldest claim first, this scope only.
    let runs = store.held_bot_runs("org").expect("reads");
    assert_eq!(runs, [second.clone(), first.clone()]);
    // A save replaces the run's row: a restart reads how far it got.
    first.began = true;
    first.thread_id = Some("t_1".into());
    store.save_held_bot_run("org", &first).expect("saves");
    assert_eq!(store.held_bot_runs("org").expect("reads"), [second, first.clone()]);
    store.forget_held_bot_run("brun_2").expect("forgets");
    assert_eq!(store.held_bot_runs("org").expect("reads"), [first]);
}

#[test]
fn only_a_missing_or_null_claim_mode_gets_an_implicit_mode() {
    for mode in [json!("future"), json!(12)] {
        let claim = claim(json!({"projectId": "p_1", "permissionMode": mode}));
        assert_eq!(
            new_thread(&claim, false, &[]).err().as_deref(),
            Some("the run's trigger names an unreadable permission mode")
        );
    }
    let claim = claim(json!({"projectId": "p_1", "permissionMode": null}));
    assert_eq!(
        new_thread(&claim, false, &[]).expect("null mode").permission_mode,
        PermissionMode::Default
    );
}

#[cfg(feature = "muse")]
#[tokio::test]
async fn a_muse_claim_finishes_without_beginning_or_creating_a_session() {
    use std::convert::Infallible;
    use std::sync::Arc;
    use std::time::Duration;

    use futures::future::BoxFuture;
    use http_body_util::{BodyExt, Full};
    use hyper::{
        Request, Response,
        body::{Bytes, Incoming},
        server::conn::http1,
        service::service_fn,
    };
    use hyper_util::rt::TokioIo;

    struct NoLaunch;

    impl crate::Host for NoLaunch {
        fn launch(&self, _: crate::LaunchRequest) -> BoxFuture<'static, crate::Result<crate::Launch>> {
            panic!("a refused bot must not launch");
        }
        fn ended(&self, _: String, _: crate::ProcessEnd) -> BoxFuture<'static, bool> {
            Box::pin(async { true })
        }
        fn price(&self, _: &str, _: &crate::event::Usage) -> Option<f64> {
            None
        }
        fn emit(&self, _: crate::Emit) {}
    }

    nexus_client::install_tls();
    let wb = Workbench::new(
        crate::Store::in_memory().expect("store"),
        Arc::new(NoLaunch),
        crate::Config::default(),
    )
    .expect("workbench");
    let folder = tempfile::tempdir().expect("project folder");
    let project = wb.add_project(folder.path()).expect("project");
    let mut claim = claim(json!({"projectId": project.id, "permissionMode": "plan"}));
    claim["bot"]["agent"] = json!("muse");
    assert_eq!(agent_of("muse"), None);
    let run = HeldRun {
        run_id: "brun_1".into(),
        token: "tok".into(),
        lease_until_ms: 100,
        claimed_at: 1,
        began: false,
        thread_id: None,
        claim,
    };
    wb.hold_bot_run(&run);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let gateway = nexus_client::Client::new(nexus_client::ClientOptions::new(&format!(
        "http://{}",
        listener.local_addr().expect("address")
    )));
    let serve = async {
        let (stream, _) = listener.accept().await.expect("request");
        drop(listener);
        let service = service_fn(|request: Request<Incoming>| async move {
            assert_eq!(request.method(), "POST");
            assert_eq!(request.uri().path(), "/v1/bots/local/runs/brun_1/finish");
            let bytes = request.into_body().collect().await.expect("body").to_bytes();
            let body: Value = serde_json::from_slice(&bytes).expect("finish body");
            assert_eq!(
                body,
                json!({
                    "token": "tok", "done": false, "outcome": "Muse Code cannot run bots in this version of Nexus.",
                })
            );
            Ok::<_, Infallible>(Response::new(Full::new(Bytes::from_static(b"{}"))))
        });
        http1::Builder::new()
            .keep_alive(false)
            .serve_connection(TokioIo::new(stream), service)
            .await
            .expect("finish response");
    };
    tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(serve, wb.start_local_run(&gateway, run));
    })
    .await
    .expect("the claim finishes");
    assert!(
        wb.store()
            .held_bot_runs(&wb.config().scope)
            .expect("held runs")
            .is_empty()
    );
    assert!(wb.threads().expect("sessions").is_empty());
}
