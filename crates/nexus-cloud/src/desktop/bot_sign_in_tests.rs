//! A plan bot's one-time sign-in through the real poll ([`Inner::poll_once`]) against the fake Gateway: its machine
//! gets the account's `agent.env` over SSH only and Gateway gets the acknowledgement, while no run is claimed or sent
//! and nothing of the person's goes through Gateway.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use nexus_client::{Client, ClientOptions};
use nexus_desktop_core::settings::Settings;
use nexus_remote::client::Pushed;
use nexus_remote::install::{Fetch, Installer, Source};
use nexus_remote::machine::{Opened, Sink};
use nexus_remote::ssh::Target;
use serde_json::{Value, json};

use super::*;
use crate::fake::{Config, FakeBoat};
use crate::fake_gateway::{FakeGateway, GatewayCall, GatewayConfig, WORKER_SESSION};
use crate::link::{BotEnv, Provision};

const TOKEN: &str = "nxd_test";
const CLAUDE: &str = "sk-ant-oat01-fixture-for-a-bot-sign-in";
const BOT: &str = "bot_a";

/// What the fake machine answers to a bot's sign-in, in order; then it keeps what it was sent.
#[derive(Debug, Clone, Copy)]
enum Answer {
    Wait,
    /// It read back another file.
    Other,
}

struct TestEnv {
    settings: Mutex<Settings>,
    vault: Vault,
    client: Client,
    data: PathBuf,
    answers: Mutex<VecDeque<Answer>>,
    /// Each `agent.env` a sign-in sent over SSH.
    written: Mutex<Vec<String>>,
    /// The ordinary SSH setups and host installs: none for a bot's machine.
    setups: AtomicUsize,
    installs: AtomicUsize,
}

struct NoSink;

impl Sink for NoSink {
    fn retire_draft(&self, _thread: &str, _target: nexus_workbench::draft_boundary::DraftTarget<'_>) {}
    fn push(&self, _push: &Pushed) {}
    fn status(&self, _status: &Status) {}
}

impl CloudEnv for TestEnv {
    fn settings(&self) -> Settings {
        self.settings.lock().expect("settings").clone()
    }

    fn update_settings(&self, change: &mut dyn FnMut(&mut Settings)) -> Result<(), String> {
        change(&mut self.settings.lock().expect("settings"));
        Ok(())
    }

    fn vault(&self) -> Vault {
        self.vault.clone()
    }

    fn gateway(&self) -> Option<Client> {
        Some(self.client.clone())
    }

    fn emit(&self, _event: &str, _payload: Value) {}

    fn sink(&self, _machine: &str) -> Arc<dyn Sink> {
        Arc::new(NoSink)
    }

    fn source(&self) -> Source {
        Source::Local {
            path: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
        }
    }

    fn fetch(&self) -> Option<Fetch> {
        None
    }

    fn data_dir(&self) -> PathBuf {
        self.data.clone()
    }

    fn provision<'a>(
        &'a self,
        _target: &'a Target,
        _setup: &'a Provision,
    ) -> BoxFuture<'a, Result<HashMap<String, String>, crate::Error>> {
        self.setups.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(HashMap::from([("provisioned".into(), "yes".into())])) })
    }

    fn write_bot_env<'a>(
        &'a self,
        _target: &'a Target,
        agent_env: &'a str,
    ) -> BoxFuture<'a, Result<BotEnv, crate::Error>> {
        self.written.lock().expect("written").push(agent_env.to_string());
        let answer = self.answers.lock().expect("answers").pop_front();
        let written = match answer {
            Some(Answer::Wait) => BotEnv::Wait,
            Some(Answer::Other) => BotEnv::Written { sha256: "0".repeat(64) },
            None => BotEnv::Written {
                sha256: super::sha256_hex(agent_env),
            },
        };
        Box::pin(async move { Ok(written) })
    }

    fn open_host(&self, _installer: Installer) -> BoxFuture<'static, Result<Opened, String>> {
        self.installs.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Err("no host in these tests".into()) })
    }
}

struct Rig {
    gateway: Arc<FakeGateway>,
    env: Arc<TestEnv>,
    cloud: Cloud,
    _boat: FakeBoat,
}

impl Rig {
    /// A signed-in app with the Claude token every machine gets saved, unless `token` is false.
    async fn new(token: bool, answers: &[Answer]) -> Rig {
        let boat = FakeBoat::start(Config::default()).await.expect("the fake boat");
        let gateway = Arc::new(
            FakeGateway::start(GatewayConfig {
                tokens: vec![TOKEN.into()],
                boat_url: boat.url(),
                boat_key: "boat_fake".into(),
                capacity: None,
            })
            .await
            .expect("the fake Gateway"),
        );
        let mut options = ClientOptions::new(&gateway.url());
        options.api_key = Some(TOKEN.into());
        let env = Arc::new(TestEnv {
            settings: Mutex::new(Settings::default()),
            vault: Vault::Memory(Default::default()),
            client: Client::new(options),
            data: std::env::temp_dir().join(format!("nexus-bot-sign-in-{}", uuid::Uuid::new_v4().simple())),
            answers: Mutex::new(answers.iter().copied().collect()),
            written: Mutex::new(Vec::new()),
            setups: AtomicUsize::new(0),
            installs: AtomicUsize::new(0),
        });
        let cloud = Cloud::new(env.clone(), Options::default());
        if token {
            cloud.claude_set(CLAUDE).expect("the Claude token");
        }
        Rig {
            gateway,
            env,
            cloud,
            _boat: boat,
        }
    }

    async fn poll(&self) {
        self.cloud.inner.poll_once().await;
    }

    /// Waits up to `limit` for the bot's acknowledgement.
    async fn signed_in(&self, limit: Duration) -> Option<Value> {
        let started = Instant::now();
        loop {
            if let Some(ack) = self.gateway.bot_signed_in(BOT) {
                return Some(ack);
            }
            if started.elapsed() > limit {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Lets the background sign-ins run their course (up to 10 s, as [`Rig::signed_in`] waits). Panics if one still runs.
    async fn settle(&self) {
        for _ in 0..200 {
            let idle = self
                .cloud
                .inner
                .bot_sign_ins
                .running
                .lock()
                .is_ok_and(|running| running.is_empty());
            if idle {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("a bot's sign-in still runs after 10 s");
    }

    fn calls(&self, path: &str) -> Vec<GatewayCall> {
        self.gateway
            .calls()
            .into_iter()
            .filter(|call| call.path == path)
            .collect()
    }

    fn written(&self) -> Vec<String> {
        self.env.written.lock().expect("written").clone()
    }

    /// Nothing ran a run or touched a machine the ordinary way: no claim, no session, no relay setup, no SSH setup.
    fn assert_no_run_and_nothing_relayed(&self, machine: Option<&str>) {
        assert!(self.calls("/bots/plan/claim").is_empty(), "no claim");
        let sessions: Vec<GatewayCall> = self
            .gateway
            .calls()
            .into_iter()
            .filter(|call| call.path.starts_with("/sessions"))
            .collect();
        assert!(sessions.is_empty(), "no session started or sent to: {sessions:?}");
        if let Some(machine) = machine {
            assert_eq!(
                self.gateway.host_calls(machine),
                Vec::new(),
                "nothing went through Gateway"
            );
        }
        assert_eq!(self.env.setups.load(Ordering::SeqCst), 0, "no ordinary SSH setup");
        assert_eq!(self.env.installs.load(Ordering::SeqCst), 0, "no host install");
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.env.data);
    }
}

fn agent_env_line() -> String {
    format!("CLAUDE_CODE_OAUTH_TOKEN={CLAUDE}\n")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_poll_signs_a_conversation_bot_in_over_ssh_and_claims_nothing() {
    let rig = Rig::new(true, &[]).await;
    rig.gateway.serve_bot_conversations(&[BOT], false);
    // A run of another bot waits for the plan, but Gateway says none from before conversations does: no claim.
    rig.gateway.wait_for_plan(&["bot_legacy"]);
    rig.poll().await;
    let ack = rig
        .signed_in(Duration::from_secs(10))
        .await
        .expect("the bot's sign-in was acknowledged");
    let machine = ack["machineId"].as_str().expect("its machine").to_string();
    assert_eq!(
        (ack["generation"].clone(), ack["accountId"].clone()),
        (json!(1), json!(plan_accounts::MAIN))
    );
    assert_eq!(
        rig.written(),
        vec![agent_env_line()],
        "the account's sign-in, written once over SSH"
    );
    assert!(rig.cloud.inner.managed(&machine), "saved as the bot's machine");
    rig.assert_no_run_and_nothing_relayed(Some(&machine));

    // The next poll finds nothing to do, and still claims nothing.
    rig.poll().await;
    rig.settle().await;
    assert_eq!(rig.written().len(), 1);
    assert!(rig.calls("/bots/plan/claim").is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_run_from_before_conversations_or_an_older_gateway_is_still_claimed() {
    let rig = Rig::new(true, &[]).await;
    rig.gateway.serve_bot_conversations(&[], true);
    rig.gateway.wait_for_plan(&["bot_legacy"]);
    rig.poll().await;
    assert!(!rig.calls("/bots/plan/claim").is_empty(), "claimed");

    let older = Rig::new(true, &[]).await;
    older.gateway.wait_for_plan(&["bot_legacy"]);
    older.poll().await;
    assert!(
        !older.calls("/bots/plan/claim").is_empty(),
        "a Gateway without sign-ins keeps today's claims"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_machine_still_setting_itself_up_is_asked_again_over_ssh_never_through_gateway() {
    let rig = Rig::new(true, &[Answer::Wait]).await;
    rig.gateway.serve_bot_conversations(&[BOT], false);
    rig.poll().await;
    // Its host is online: an ordinary connect would hand the sign-in over through Gateway now.
    let mut machine = None;
    for _ in 0..200 {
        machine = rig.cloud.inner.cloud_machines().first().map(|m| m.id.clone());
        if machine.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let machine = machine.expect("the bot's machine is saved");
    rig.gateway.host_online(&machine);
    let ack = rig
        .signed_in(Duration::from_secs(15))
        .await
        .expect("acknowledged once written");
    assert_eq!(ack["machineId"], json!(machine));
    assert_eq!(
        rig.written(),
        vec![agent_env_line(), agent_env_line()],
        "asked again over SSH"
    );
    rig.assert_no_run_and_nothing_relayed(Some(&machine));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_account_without_its_token_here_or_a_file_that_did_not_take_is_never_acknowledged() {
    // Gateway reserved the machine for an account this computer has no token for: nothing else is written instead.
    let rig = Rig::new(true, &[]).await;
    rig.gateway.serve_bot_conversations(&[BOT], false);
    let reserve = json!({ "accountId": "c_9" });
    rig.env
        .client
        .post(&nexus_client::bot_conversation::sign_in(BOT), reserve)
        .await
        .expect("reserved");
    rig.poll().await;
    rig.settle().await;
    assert!(rig.written().is_empty(), "no other account's sign-in");
    assert_eq!(rig.gateway.bot_signed_in(BOT), None);

    // The machine read back another file than the one sent: no acknowledgement.
    let other = Rig::new(true, &[Answer::Other]).await;
    other.gateway.serve_bot_conversations(&[BOT], false);
    other.poll().await;
    other.settle().await;
    assert_eq!(other.written().len(), 1);
    assert_eq!(other.gateway.bot_signed_in(BOT), None);
    other.assert_no_run_and_nothing_relayed(None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_chats_own_claim_follows_the_same_rule_as_the_poll() {
    let rig = Rig::new(true, &[]).await;
    rig.gateway.serve_bot_conversations(&[BOT], false);
    rig.gateway.wait_for_plan(&["bot_legacy"]);
    // A conversation bot's chat shows a waiting turn and asks: Gateway says no run from before conversations waits.
    assert_eq!(rig.cloud.claim_bot_runs().await, Ok(0));
    assert!(rig.calls("/bots/plan/claim").is_empty(), "no claim");

    let legacy = Rig::new(true, &[]).await;
    legacy.gateway.serve_bot_conversations(&[], true);
    legacy.gateway.wait_for_plan(&["bot_legacy"]);
    let _ = legacy.cloud.claim_bot_runs().await;
    assert!(
        !legacy.calls("/bots/plan/claim").is_empty(),
        "a legacy run still gets claimed"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reservation_gateway_no_longer_lists_as_the_same_is_never_acknowledged() {
    // Listed again with no reservation, then as a worker's entry only: the sign-in was written, but it is no longer
    // the reservation this computer made, so the conversation's is never acknowledged.
    for as_worker in [false, true] {
        let rig = Rig::new(true, &[]).await;
        rig.gateway.serve_bot_conversations(&[BOT], false);
        rig.gateway.relist_reserved(BOT, as_worker);
        rig.poll().await;
        rig.settle().await;
        assert!(!rig.written().is_empty(), "written (as_worker: {as_worker})");
        assert_eq!(rig.gateway.bot_signed_in(BOT), None, "as_worker: {as_worker}");
        rig.assert_no_run_and_nothing_relayed(None);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plan_workers_machine_is_a_bots_and_its_sign_in_goes_over_ssh_to_the_workers_route() {
    let rig = Rig::new(true, &[]).await;
    let body = json!({ "repo": "acme/web", "agent": "claude", "prompt": "Fix the login" });
    let session = rig.env.client.post("/v1/sessions", body).await.expect("a session");
    let machine = session["machine"]["id"].as_str().expect("its machine").to_string();
    rig.gateway.host_online(&machine);
    rig.gateway.serve_bot_conversations(&[], false);
    rig.gateway.manage(&machine, "bot_worker");
    rig.gateway.list_worker(BOT, &machine);
    rig.poll().await;
    rig.settle().await;
    let relay = rig.cloud.inner.live_get(&machine).and_then(|live| live.remote());
    assert!(relay.is_none(), "the sync left the worker's machine alone");
    let saved = rig.cloud.inner.cloud_setting(&machine).expect("it is saved");
    assert_eq!(
        saved.managed_by.as_deref(),
        Some("bot_worker"),
        "marked for the next start too"
    );
    assert_eq!(
        rig.gateway.host_calls(&machine),
        Vec::new(),
        "nothing went through Gateway"
    );
    assert_eq!(rig.env.setups.load(Ordering::SeqCst), 0, "no ordinary SSH setup");
    // Gateway reserved the worker on this computer's account: its sign-in is written over SSH and acknowledged on the
    // worker's own route.
    assert_eq!(rig.written(), vec![agent_env_line()], "the worker's sign-in, over SSH");
    assert_eq!(
        rig.gateway.worker_signed_in(BOT, WORKER_SESSION),
        Some(json!({ "machineId": machine, "accountId": plan_accounts::MAIN })),
        "acknowledged on the worker's route"
    );
    assert_eq!(rig.gateway.bot_signed_in(BOT), None, "not as the bot's conversation");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reservation_that_names_a_machine_gateway_does_not_mark_gets_nothing_written() {
    let rig = Rig::new(true, &[]).await;
    let body = json!({ "repo": "acme/web", "agent": "claude", "prompt": "Fix the login" });
    let session = rig.env.client.post("/v1/sessions", body).await.expect("a session");
    let machine = session["machine"]["id"].as_str().expect("its machine").to_string();
    rig.gateway.serve_bot_conversations(&[], false);
    // The sign-in list names the machine, but Gateway's machine read does not mark it as a bot's.
    rig.gateway.list_worker(BOT, &machine);
    rig.poll().await;
    rig.settle().await;
    assert!(rig.written().is_empty(), "nothing written over SSH");
    assert_eq!(
        rig.gateway.worker_signed_in(BOT, WORKER_SESSION),
        None,
        "not acknowledged"
    );
    assert_eq!(
        rig.gateway.host_calls(&machine),
        Vec::new(),
        "nothing went through Gateway"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_conversation_reservation_on_a_machine_gateway_does_not_mark_is_not_named_here() {
    let rig = Rig::new(true, &[]).await;
    rig.gateway.serve_bot_conversations(&[BOT], false);
    rig.gateway.reserve_unmarked();
    rig.poll().await;
    rig.settle().await;
    let list = rig.env.client.get("/v1/cloud/machines").await.expect("the machines");
    let items = list.as_array().or_else(|| list["machines"].as_array()).expect("a list");
    let machine = items[0]["id"].as_str().expect("the reserved machine").to_string();
    assert!(rig.written().is_empty(), "nothing written over SSH");
    assert_eq!(rig.gateway.bot_signed_in(BOT), None, "not acknowledged");
    assert!(
        !rig.cloud.inner.bot_sign_ins.named(&machine),
        "the refused reservation does not mark the machine as a bot's here"
    );
}

/// A sync from a focus or a sign-in change, before the 30 s poll ran: it reads the sign-ins first, so it never connects
/// to a machine they name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sync_before_the_first_poll_never_connects_to_a_machine_the_sign_ins_name() {
    let rig = Rig::new(true, &[]).await;
    let body = json!({ "repo": "acme/web", "agent": "claude", "prompt": "Fix the login" });
    let session = rig.env.client.post("/v1/sessions", body).await.expect("a session");
    let machine = session["machine"]["id"].as_str().expect("its machine").to_string();
    rig.gateway.host_online(&machine);
    rig.gateway.serve_bot_conversations(&[], false);
    rig.gateway.list_worker(BOT, &machine);
    for _ in 0..5 {
        let _ = rig.cloud.sync().await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let relay = rig.cloud.inner.live_get(&machine).and_then(|live| live.remote());
    assert!(relay.is_none(), "the first sync connected to the bot's machine");
    assert_eq!(
        rig.gateway.host_calls(&machine),
        Vec::new(),
        "nothing went through Gateway"
    );
    assert!(rig.calls("/bots/plan/claim").is_empty(), "a sync claims nothing");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hold_keeps_a_new_bots_first_sign_in_back_until_it_is_dropped() {
    let rig = Rig::new(true, &[]).await;
    rig.gateway.serve_bot_conversations(&[BOT], false);
    let hold = rig.cloud.hold_bot_sign_ins(None);
    rig.poll().await;
    rig.settle().await;
    let path = format!("/bots/{BOT}/conversation/sign-in");
    assert!(
        rig.calls(&path).is_empty(),
        "nothing reserved while the account pick is not saved"
    );
    drop(hold);
    rig.poll().await;
    assert!(rig.signed_in(Duration::from_secs(10)).await.is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_relay_opened_before_the_sign_ins_named_its_machine_closes() {
    let rig = Rig::new(true, &[]).await;
    let body = json!({ "repo": "acme/web", "agent": "claude", "prompt": "Fix the login" });
    let session = rig.env.client.post("/v1/sessions", body).await.expect("a session");
    let machine = session["machine"]["id"].as_str().expect("its machine").to_string();
    rig.gateway.host_online(&machine);
    let relay = |rig: &Rig| {
        rig.cloud
            .inner
            .live_get(&machine)
            .and_then(|live| live.remote())
            .is_some()
    };
    // A sync that ran before the poll took the machine for the person's own and connected.
    let started = Instant::now();
    while !relay(&rig) && started.elapsed() < Duration::from_secs(10) {
        let _ = rig.cloud.sync().await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(relay(&rig), "the unmarked machine connected first");

    rig.gateway.serve_bot_conversations(&[], false);
    rig.gateway.list_worker(BOT, &machine);
    rig.poll().await;
    rig.settle().await;
    assert!(!relay(&rig), "the poll that named it a bot's closed its relay");
}
