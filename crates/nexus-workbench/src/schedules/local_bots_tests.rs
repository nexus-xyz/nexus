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

/// A session not on the person's plan, so with no limit stop.
const NO_PLAN: PlanLimit = PlanLimit {
    plan: false,
    stop: None,
};

/// A plan session the app stopped at its limit; `scheduled`: it continues by itself at the reset.
fn stopped(scheduled: bool) -> PlanLimit {
    PlanLimit {
        plan: true,
        stop: Some(LimitStop {
            resets_at: Some(1_792_605_600_000),
            scheduled,
            credits: false,
        }),
    }
}

#[test]
fn the_first_turn_end_says_done_and_the_last_message() {
    assert_eq!(first_turn(&[text("working")], NO_PLAN), None);
    assert_eq!(
        first_turn(
            &[
                text("a"),
                text("done\nOUTCOME: all green"),
                end(TurnStatus::Completed, None),
                text("later")
            ],
            NO_PLAN
        ),
        Some(TurnEnded {
            done: true,
            last: Some("done\nOUTCOME: all green".into()),
            failure: None,
        })
    );
}

#[test]
fn a_sub_agents_message_is_not_the_runs_last() {
    let sub_agent = WbEvent::Text {
        id: "s".into(),
        text: "OUTCOME: the sub-agent's".into(),
        parent: Some("tool_1".into()),
    };
    let ended = first_turn(&[text("mine"), sub_agent, end(TurnStatus::Completed, None)], NO_PLAN);
    assert_eq!(ended.and_then(|ended| ended.last).as_deref(), Some("mine"));
}

/// How a run that began finishes once its session's first turn is `events`, with `limit` as [`first_turn`] takes it.
fn finished_at(events: &[WbEvent], limit: PlanLimit) -> Step {
    next_step(&held(true, Some("t_1")), first_turn(events, limit), false, 500)
}

fn finished(events: &[WbEvent]) -> Step {
    finished_at(events, NO_PLAN)
}

fn failed(outcome: &str) -> Step {
    Step::Finish {
        done: false,
        outcome: Some(outcome.into()),
        reply: None,
    }
}

/// The error a busy turn's end holds after Nexus's `tries` retries (`provider_retry::next`).
fn busy_end(tries: usize) -> WbEvent {
    let said = crate::provider_retry::Busy::Overloaded.sentence("Claude");
    end(TurnStatus::Error, Some(&crate::provider_retry::next(&said, tries).1))
}

#[test]
fn a_failed_turn_finishes_with_a_fixed_line_and_no_reply() {
    let said = "half done, then: /home/me/acme/.env not found";
    assert_eq!(
        finished(&[text(said), end(TurnStatus::Error, Some(said))]),
        failed(run_failure::FAILED)
    );
}

#[test]
fn each_known_cause_has_its_line() {
    let expired = "Failed to authenticate. API Error: 401 {\"type\":\"error\",\"error\":{\"type\":\"authentication_error\",\
                   \"message\":\"OAuth token has expired.\"}}";
    let oauth_lost = "Failed to authenticate: OAuth session expired and could not be refreshed";
    let refused_payment = WbEvent::Error {
        text: "API Error: 402".into(),
        detail: Some("billing_error".into()),
        code: None,
    };
    let cases = [
        // Claude Code prints an expired sign-in as its answer, or the turn's error says it.
        (
            vec![text(expired), end(TurnStatus::Error, None)],
            NO_PLAN,
            run_failure::SIGNED_OUT,
        ),
        (
            vec![end(
                TurnStatus::Error,
                Some("Failed to authenticate: OAuth session expired"),
            )],
            NO_PLAN,
            run_failure::SIGNED_OUT,
        ),
        // Claude Code's synthetic answer when its OAuth session expired (`authentication_failed`), as the app records
        // it: the answer, and the turn's error with the same words.
        (
            vec![text(oauth_lost), end(TurnStatus::Error, Some(oauth_lost))],
            NO_PLAN,
            run_failure::SIGNED_OUT,
        ),
        (
            vec![
                text(oauth_lost),
                end(TurnStatus::Error, Some("Claude Code could not finish the turn.")),
            ],
            PlanLimit { plan: true, stop: None },
            run_failure::SIGNED_OUT,
        ),
        (
            vec![refused_payment, end(TurnStatus::Error, None)],
            NO_PLAN,
            run_failure::AT_LIMIT,
        ),
        // The plan's limit, as the app recorded it.
        (
            vec![text("You've hit your limit"), end(TurnStatus::Error, Some("x"))],
            stopped(false),
            run_failure::AT_LIMIT,
        ),
        // The same, set to continue by itself at the reset: the line says the session goes on.
        (
            vec![end(TurnStatus::Error, Some("You've hit your limit"))],
            stopped(true),
            run_failure::AT_LIMIT_LATER,
        ),
        // A limit the app does not record, in Claude Code's words.
        (
            vec![end(TurnStatus::Error, Some("Claude AI usage limit reached|1792605600"))],
            NO_PLAN,
            run_failure::AT_LIMIT,
        ),
        // Nexus's last retry of a busy provider failed too.
        (
            vec![busy_end(crate::provider_retry::WAITS.len())],
            NO_PLAN,
            run_failure::BUSY,
        ),
        // Stopped, by the person or as the app quit.
        (vec![end(TurnStatus::Interrupted, None)], NO_PLAN, run_failure::STOPPED),
    ];
    for (events, limit, line) in cases {
        assert_eq!(finished_at(&events, limit), failed(line), "{events:?}");
    }
}

#[test]
fn a_plan_refusal_nexus_moves_to_another_account_has_not_ended() {
    let refused = end(TurnStatus::Error, Some("Claude AI usage limit reached|1792605600"));
    let plan = PlanLimit { plan: true, stop: None };
    // Nexus moves the turn to an account with room, or has not yet recorded the stop: the run waits.
    assert_eq!(first_turn(&[text("working"), refused.clone()], plan), None);
    // The other account finishes the turn.
    let moved = [
        text("working"),
        refused.clone(),
        text("done"),
        end(TurnStatus::Completed, None),
    ];
    assert_eq!(
        first_turn(&moved, plan).map(|ended| (ended.done, ended.last)),
        Some((true, Some("done".into())))
    );
    // The move failed: the limit ended the run.
    let stuck = [
        refused,
        WbEvent::notice(format!("{}no account has room", crate::COULD_NOT_MOVE)),
    ];
    assert_eq!(finished_at(&stuck, plan), failed(run_failure::AT_LIMIT));
}

#[test]
fn the_agents_earlier_words_do_not_name_the_cause() {
    let prose = text("The login test fails with authentication_error, and the API Error: 401 path is untested.");
    let events = [
        prose,
        text("Working on it."),
        end(TurnStatus::Error, Some("tool crashed")),
    ];
    assert_eq!(finished(&events), failed(run_failure::FAILED));
    // Its last message counts only when the message is the API error itself.
    let quoted = text("Done. Note: the API returns API Error: 401 when the token is stale.");
    assert_eq!(
        finished(&[quoted, end(TurnStatus::Error, Some("tool crashed"))]),
        failed(run_failure::FAILED)
    );
}

#[test]
fn a_busy_turn_nexus_retries_has_not_ended() {
    assert_eq!(first_turn(&[text("working"), busy_end(0)], NO_PLAN), None);
    let retried = [
        text("working"),
        busy_end(0),
        text("done"),
        end(TurnStatus::Completed, None),
    ];
    assert_eq!(
        first_turn(&retried, NO_PLAN).map(|ended| (ended.done, ended.last)),
        Some((true, Some("done".into())))
    );
}

#[test]
fn the_agents_own_outcome_line_wins_on_a_failed_turn() {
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
    // An empty marker is no outcome: the last one with words is.
    assert_eq!(outcome_of("OUTCOME: shipped\nOUTCOME:").as_deref(), Some("shipped"));
    assert_eq!(outcome_of("OUTCOME:"), None);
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
        session_id: None,
    }
}

#[test]
fn a_session_names_only_the_run_that_began_it() {
    let runs = [
        held(false, Some("t_waiting")),
        held(true, Some("t_1")),
        held(true, None),
    ];
    assert_eq!(run_of_session(&runs, "t_1").map(|run| run.began), Some(true));
    assert!(run_of_session(&runs, "t_waiting").is_none(), "a run that never began");
    assert!(run_of_session(&runs, "t_other").is_none(), "another session");
    let mut tokenless = held(true, Some("t_1"));
    tokenless.token.clear();
    assert!(run_of_session(&[tokenless], "t_1").is_none(), "a run without its token");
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
        session_id: None,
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

#[test]
fn a_runs_calls_name_its_gateway_session_once_it_has_one() {
    let mut run = held(true, Some("t_1"));
    assert_eq!(run_body(&run), json!({ "token": "tok" }));
    run.session_id = Some("sess_1".into());
    assert_eq!(run_body(&run), json!({ "token": "tok", "sessionId": "sess_1" }));
    // The store keeps it, so a restart still sends it.
    let store = crate::store::Store::in_memory().expect("store");
    store.save_held_bot_run("org", &run).expect("saves");
    assert_eq!(store.held_bot_runs("org").expect("reads"), [run]);
}

#[test]
fn only_gateways_spend_cap_refusal_stops_the_run() {
    let refusal = |status: u16, code: &str| -> nexus_client::Error {
        let body = json!({ "error": { "code": code, "message": "x" } }).to_string();
        nexus_client::error::failed_answer(status, &body).into()
    };
    assert!(over_cap(&refusal(409, "spend_cap")));
    assert!(!over_cap(&refusal(409, "lease_lost")));
    assert!(!over_cap(&refusal(404, "no_session")));
}

/// A host that starts no agent: these tests drive held runs whose agent is not running here.
struct NoLaunch;

impl crate::Host for NoLaunch {
    fn launch(&self, _: crate::LaunchRequest) -> futures::future::BoxFuture<'static, crate::Result<crate::Launch>> {
        panic!("no agent starts here");
    }
    fn ended(&self, _: String, _: crate::ProcessEnd) -> futures::future::BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &crate::event::Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: crate::Emit) {}
}

/// A Workbench with session `t_1`, whose agent spent in Gateway session `sess_1`.
fn workbench_with_a_run_session() -> Workbench {
    let wb = Workbench::new(
        crate::Store::in_memory().expect("store"),
        std::sync::Arc::new(NoLaunch),
        crate::Config::default(),
    )
    .expect("workbench");
    let mut record = crate::store::test_record("t_1", &wb.config().scope);
    record.summary.nexus_sessions = vec!["sess_1".into()];
    wb.store().insert_thread(&record).expect("session");
    wb
}

/// What a fake Gateway was sent: each request's path and body, in order.
type Sent = std::sync::Arc<std::sync::Mutex<Vec<(String, Value)>>>;

/// A Gateway on this machine that answers each request in turn with `answers`, and records what it was sent.
async fn fake_gateway(answers: Vec<(u16, Value)>) -> (nexus_client::Client, Sent, tokio::task::JoinHandle<()>) {
    use http_body_util::{BodyExt, Full};
    use hyper::{Request, Response, body::Bytes, body::Incoming, server::conn::http1, service::service_fn};

    nexus_client::install_tls();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let gateway = nexus_client::Client::new(nexus_client::ClientOptions::new(&format!(
        "http://{}",
        listener.local_addr().expect("address")
    )));
    let sent = Sent::default();
    let record = sent.clone();
    let served = nexus_task::spawn(async move {
        for (status, answer) in answers {
            let (stream, _) = listener.accept().await.expect("request");
            let (got, request) = tokio::sync::oneshot::channel();
            let got = std::sync::Mutex::new(Some(got));
            let service = service_fn(|request: Request<Incoming>| {
                let got = got.lock().expect("lock").take();
                let answer = answer.to_string();
                async move {
                    let path = request.uri().path().to_string();
                    let bytes = request.into_body().collect().await.expect("body").to_bytes();
                    let body: Value = serde_json::from_slice(&bytes).expect("json body");
                    if let Some(got) = got {
                        let _ = got.send((path, body));
                    }
                    let response = Response::builder().status(status).body(Full::new(Bytes::from(answer)));
                    Ok::<_, std::convert::Infallible>(response.expect("response"))
                }
            });
            http1::Builder::new()
                .keep_alive(false)
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                .await
                .expect("answered");
            let request = request.await.expect("a request");
            record.lock().expect("lock").push(request);
        }
    });
    (gateway, sent, served)
}

/// The app stopped while run `brun_1`'s agent ran in session `t_1`: the next tick finishes it, as `answers` say.
async fn tick_after_a_restart(answers: Vec<(u16, Value)>) -> (Workbench, Vec<(String, Value)>) {
    let wb = workbench_with_a_run_session();
    wb.hold_bot_run(&held(true, Some("t_1")));
    let (gateway, sent, served) = fake_gateway(answers).await;
    tokio::time::timeout(std::time::Duration::from_secs(5), wb.tend_held_runs(&gateway))
        .await
        .expect("the tick ends");
    // The tick awaited each call, so every request it sent is recorded; answers it never asked for go unused.
    served.abort();
    let sent = sent.lock().expect("lock").clone();
    (wb, sent)
}

const FINISH: &str = "/v1/bots/local/runs/brun_1/finish";

#[tokio::test]
async fn a_finish_names_the_gateway_session_the_runs_agent_spent_in() {
    let (_, sent) = tick_after_a_restart(vec![(200, json!({}))]).await;
    let finish = json!({ "token": "tok", "done": false, "outcome": AGENT_GONE, "sessionId": "sess_1" });
    assert_eq!(sent, [(FINISH.to_string(), finish)]);
}

#[tokio::test]
async fn a_session_gateway_does_not_know_is_dropped_and_the_call_sent_again() {
    let no_session = json!({ "error": { "code": "no_session", "message": "unknown session" } });
    let (wb, sent) = tick_after_a_restart(vec![(404, no_session), (200, json!({}))]).await;
    let again = json!({ "token": "tok", "done": false, "outcome": AGENT_GONE });
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(sent[0].1["sessionId"], "sess_1");
    assert_eq!(sent[1], (FINISH.to_string(), again));
    assert!(wb.store().held_bot_runs(&wb.config().scope).expect("held").is_empty());
}

#[test]
fn only_an_unknown_session_sends_a_call_again_and_only_once() {
    let refusal = |status: u16, code: &str| -> nexus_client::Error {
        let body = json!({ "error": { "code": code, "message": "x" } }).to_string();
        nexus_client::error::failed_answer(status, &body).into()
    };
    let named = json!({ "token": "tok", "sessionId": "sess_1" });
    assert_eq!(
        without_unknown_session(&refusal(404, "no_session"), &named),
        Some(json!({ "token": "tok" }))
    );
    // Sent without one already: nothing left to drop, so the refusal stands.
    assert_eq!(
        without_unknown_session(&refusal(404, "no_session"), &json!({ "token": "tok" })),
        None
    );
    // A lost lease ends the run as before.
    assert_eq!(without_unknown_session(&refusal(409, "lease_lost"), &named), None);
    assert_eq!(without_unknown_session(&refusal(404, "not_found"), &named), None);
}

#[test]
fn a_claim_offers_every_agent_this_app_runs_and_only_those() {
    let body = claim_body();
    let offered: Vec<&str> = body["agents"]
        .as_array()
        .expect("agents")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for id in &offered {
        assert!(agent_of(id).is_some(), "{id} is offered but does not run here");
    }
    for agent in SessionAgent::ALL {
        if let Some(id) = agent_id(agent) {
            assert!(offered.contains(&id), "{id} runs here but is not offered");
        }
    }
    // Gateway's bots carry Claude Code under either name.
    assert!(
        offered.contains(&"claude") && offered.contains(&"claude-code"),
        "{offered:?}"
    );
}

#[tokio::test]
async fn a_run_whose_agent_does_not_run_here_is_let_go_unfinished() {
    let wb = workbench_with_a_run_session();
    let mut run = held(false, None);
    run.claim["bot"]["agent"] = json!("an-agent-from-a-newer-app");
    wb.hold_bot_run(&run);
    // Any call this app sends is answered and recorded: a finish would end the run for every app.
    let (gateway, sent, served) = fake_gateway(vec![(200, json!({})), (200, json!({}))]).await;
    tokio::time::timeout(std::time::Duration::from_secs(5), wb.start_local_run(&gateway, run))
        .await
        .expect("the start ends");
    served.abort();
    assert_eq!(*sent.lock().expect("lock"), []);
    assert!(wb.store().held_bot_runs(&wb.config().scope).expect("held").is_empty());
}

#[test]
fn a_run_stopped_at_the_spending_cap_says_so_in_its_session() {
    let wb = workbench_with_a_run_session();
    wb.stop_over_cap(&held(true, Some("t_1")));
    let events = wb.store().reader().events_after("t_1", 0).expect("events");
    let notice = format!("{:?}", WbEvent::notice(OVER_CAP.to_string()));
    assert!(
        events.iter().any(|stored| format!("{:?}", stored.event) == notice),
        "{events:?}"
    );
}
