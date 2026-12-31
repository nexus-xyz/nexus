//! A cloud machine's new session whose agent nobody signed in (docs/protocol, "Turns and prompts"), as Gateway sees it: the
//! call that creates the session answers while the start waits, and the heartbeat lets the machine sleep.

use std::time::{Duration, Instant};

use nexus_workbench::api::{Answer, Api, Request};
use nexus_workbench::event::ThreadStatus;
use nexus_workbench::lease::Work;
use nexus_workbench::process;
use serde_json::{Value, json};

mod common;

use common::{Running, root, start_signed_out};

/// How long a step may take on a busy machine.
const COMES: Duration = Duration::from_secs(30);
/// How long a wait holds the machine here.
const HOLDS: Duration = Duration::from_secs(4);
const REQUEST: &str = "3f0c7c52-6a0e-4f43-9a52-0c2f7a7c1d11";

async fn call(api: &Api, call: &str, args: Value) -> Value {
    let request = Request {
        id: 1,
        call: call.into(),
        args,
    };
    match api.answer(request).await.answer {
        Answer::Ok(value) => value,
        Answer::Error(error) => panic!("{call}: {error}"),
    }
}

async fn until(what: &str, holds: impl Fn() -> bool) {
    let deadline = Instant::now() + COMES;
    while !holds() {
        assert!(Instant::now() < deadline, "{what} did not come");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The arguments that start a session in the host's repository.
async fn new_session(host: &Running, agent: &str) -> Value {
    for args in [
        &["init", "--quiet", "--initial-branch", "main"][..],
        &["commit", "--quiet", "--allow-empty", "-m", "one"],
    ] {
        let mut git = process::command("git");
        git.arg("-C").arg(&host.repo);
        git.args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args);
        assert!(git.status().is_ok_and(|status| status.success()), "git {args:?}");
    }
    let project = call(&host.api, "wb_project_add", json!({ "path": host.repo })).await;
    json!({
        "requestId": REQUEST, "projectId": project["id"], "agent": agent, "permissionMode": "acceptEdits",
        "via": "nexus", "text": "hello there", "images": [],
    })
}

fn waits(host: &Running) -> bool {
    let id = format!("t_{REQUEST}");
    let workbench = host.api.workbench();
    let threads = workbench.threads().expect("threads");
    let starting = threads
        .iter()
        .any(|thread| thread.id == id && thread.status == ThreadStatus::Starting);
    starting && workbench.open_prompts(&id).is_ok_and(|prompts| prompts.len() == 1)
}

fn busy(host: &Running) -> bool {
    host.server.heartbeat().expect("a heartbeat").busy
}

/// The person has a while to come. Then the machine may sleep, though the session still waits.
async fn lets_the_machine_sleep(host: &Running, when: &str) {
    until("the prompt", || waits(host)).await;
    assert!(busy(host), "{when}: the person has just been asked");
    until(&format!("{when}: an idle heartbeat"), || !busy(host)).await;
    assert!(waits(host), "{when}");
    let heartbeat = host.server.heartbeat().expect("a heartbeat");
    assert!(heartbeat.agent_idle_since.is_some(), "{when}: {heartbeat:?}");
    let lease = host.api.workbench().lease();
    assert!(!lease.held(), "{when}: {lease:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_session_answers_its_creation_while_it_waits() {
    for agent in ["codex", "claude"] {
        let host = start_signed_out(root(&format!("sw-{agent}")), HOLDS);
        let new = new_session(&host, agent).await;
        // Gateway asks again with the same id when an answer got lost.
        for _ in 0..2 {
            let created = tokio::time::timeout(COMES, call(&host.api, "wb_thread_create_once", new.clone()))
                .await
                .expect("the creation answers while its session waits");
            assert_eq!(
                (&created["id"], &created["status"]),
                (&json!(format!("t_{REQUEST}")), &json!("starting")),
                "{agent}"
            );
        }
        assert!(waits(&host), "{agent}");
        let lease = host.api.workbench().lease();
        assert!(
            lease.claims().iter().all(|claim| claim.work != Work::Starting),
            "{agent}: {lease:?}"
        );
        host.api.workbench().shutdown().await;
        let _ = host.stop.send(true);
        let _ = std::fs::remove_dir_all(&host.root);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_machine_whose_session_waits_for_its_person_becomes_idle_on_a_first_start_and_after_a_wake() {
    let host = start_signed_out(root("sw-idle"), HOLDS);
    let new = new_session(&host, "codex").await;
    let api = host.api.clone();
    nexus_task::spawn(async move { call(&api, "wb_thread_create_once", new).await });
    lets_the_machine_sleep(&host, "first start").await;

    host.api.workbench().shutdown_machine().await;
    let _ = host.stop.send(true);
    let awake = start_signed_out(host.root.clone(), HOLDS);
    lets_the_machine_sleep(&awake, "after a wake").await;
    awake.api.workbench().shutdown().await;
    let _ = awake.stop.send(true);
    let _ = std::fs::remove_dir_all(&awake.root);
}
