//! A bot's machine (`managedBy`) is never connected in the ordinary way: no relay starts for it, no SSH setup runs,
//! and no `host_provision` reaches its host through Gateway, whether the app finds it in a list, starts with it saved,
//! wakes it, or puts an account on it. The person's own machine still connects.

use std::collections::HashMap;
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
use crate::fake_gateway::{FakeGateway, GatewayConfig};
use crate::link::Provision;

const TOKEN: &str = "nxd_test";
const CLAUDE: &str = "sk-ant-oat01-fixture-for-a-bot-machine";

struct TestEnv {
    settings: Arc<Mutex<Settings>>,
    vault: Vault,
    client: Client,
    data: PathBuf,
    /// The SSH setups ([`CloudEnv::provision`]) and host installs this app ran.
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

    fn open_host(&self, _installer: Installer) -> BoxFuture<'static, Result<Opened, String>> {
        self.installs.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Err("no host in these tests".into()) })
    }
}

struct Rig {
    gateway: Arc<FakeGateway>,
    env: Arc<TestEnv>,
    cloud: Cloud,
    /// A machine Gateway made for a session, its host online.
    id: String,
    _boat: FakeBoat,
}

impl Rig {
    async fn new() -> Rig {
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
        let client = Client::new(options);
        let env = Arc::new(TestEnv {
            settings: Arc::new(Mutex::new(Settings::default())),
            vault: Vault::Memory(Default::default()),
            client: client.clone(),
            data: std::env::temp_dir().join(format!("nexus-managed-{}", uuid::Uuid::new_v4().simple())),
            setups: AtomicUsize::new(0),
            installs: AtomicUsize::new(0),
        });
        let cloud = Cloud::new(env.clone(), Options::default());
        cloud.claude_set(CLAUDE).expect("the Claude token");
        let body = json!({ "repo": "acme/web", "agent": "claude", "prompt": "Fix the login" });
        let session = client.post("/v1/sessions", body).await.expect("a session");
        let id = session["machine"]["id"].as_str().expect("its machine").to_string();
        gateway.host_online(&id);
        let owner = cloud.inner.owner().expect("signed in");
        let provider = cloud.inner.provider(owner).expect("Gateway");
        wait_ready(&*provider, &id, WAKE_DEADLINE, |_| {}).await.expect("ready");
        Rig {
            gateway,
            env,
            cloud,
            id,
            _boat: boat,
        }
    }

    fn relay_started(&self, cloud: &Cloud) -> bool {
        cloud.inner.live_get(&self.id).and_then(|live| live.remote()).is_some()
    }

    /// Nothing of the person's reached the machine: no `host_provision` through Gateway, no SSH setup, no install.
    fn assert_untouched(&self) {
        assert_eq!(
            self.gateway.host_calls(&self.id),
            Vec::new(),
            "nothing went through Gateway"
        );
        assert_eq!(self.env.setups.load(Ordering::SeqCst), 0, "no SSH setup ran");
        assert_eq!(self.env.installs.load(Ordering::SeqCst), 0, "no host was installed");
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.env.data);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bots_machine_found_in_a_list_or_saved_at_start_gets_no_relay() {
    let rig = Rig::new().await;
    rig.gateway.manage(&rig.id, "bot_conversation");
    rig.cloud.sync().await.expect("the machine list");
    assert!(!rig.relay_started(&rig.cloud), "the list left the bot's machine alone");
    let saved = rig.cloud.inner.cloud_setting(&rig.id).expect("it is saved");
    assert_eq!(saved.managed_by.as_deref(), Some("bot_conversation"));

    // The next start of the app finds it saved, before any list.
    let again = Cloud::new(rig.env.clone(), Options::default());
    again.start();
    assert!(!rig.relay_started(&again), "the start left it alone");
    let owner = again.inner.owner().expect("signed in");
    let refused = again.inner.reach(owner, &rig.id).await.err().expect("no connect");
    assert!(!refused.heals, "a refusal no retry fixes");
    rig.assert_untouched();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bots_machine_is_not_woken_and_takes_no_account_through_gateway() {
    let rig = Rig::new().await;
    rig.gateway.manage(&rig.id, "bot_worker");
    rig.cloud.sync().await.expect("the machine list");
    assert_eq!(rig.cloud.wake(&rig.id), Err(managed::MANAGED.to_string()));
    assert!(!rig.relay_started(&rig.cloud));
    let switched = rig.cloud.use_claude_account(&rig.id, "c_1").await;
    assert_eq!(switched, Err(managed::MANAGED.to_string()));
    rig.assert_untouched();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_machine_that_turns_out_to_be_a_bots_closes_its_relay_and_stays_marked() {
    let rig = Rig::new().await;
    rig.cloud.sync().await.expect("the machine list");
    assert!(rig.relay_started(&rig.cloud), "the person's own machine connects");
    rig.gateway.manage(&rig.id, "bot_conversation");
    rig.cloud.sync().await.expect("the machine list");
    assert!(!rig.relay_started(&rig.cloud), "its relay closed");
    assert!(rig.cloud.inner.managed(&rig.id));
}

/// G42: a connect that starts before any list marked the machine reads Gateway's own view of it first. A bot's
/// machine stops there: no SSH access is asked for and nothing is installed. Its host is never replaced either.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_connect_reads_gateways_mark_before_it_asks_for_ssh_access() {
    let rig = Rig::new().await;
    rig.cloud.sync().await.expect("the machine list");
    rig.gateway.manage(&rig.id, "bot_conversation");
    let access = || {
        let calls = rig.gateway.calls();
        calls
            .iter()
            .filter(|call| call.method == "POST" && call.path.ends_with("/access"))
            .count()
    };
    let (asked, installs) = (access(), rig.env.installs.load(Ordering::SeqCst));
    let owner = rig.cloud.inner.owner().expect("signed in");
    let refused = rig.cloud.inner.open(owner, &rig.id).await.err().expect("no connect");
    assert_eq!(refused.message, managed::MANAGED);
    assert!(!refused.heals, "a refusal no retry fixes");
    assert_eq!(access(), asked, "no SSH access was asked for");
    assert_eq!(
        rig.env.installs.load(Ordering::SeqCst),
        installs,
        "no host was installed"
    );
    assert!(rig.cloud.inner.managed(&rig.id), "it is saved as a bot's");
    let updated = rig.cloud.inner.update(owner, &rig.id).await;
    assert_eq!(updated, Err(managed::MANAGED.to_string()));
    assert_eq!(access(), asked, "the update asked for no SSH access either");
}

#[test]
fn managed_by_marks_anything_but_absent_null_false_or_empty() {
    let machine = |by: Value| gateway::GatewayMachine::from_json(&json!({ "id": "cm_5", "managedBy": by }));
    let read = |by: Value| machine(by).expect("a machine").managed_by;
    assert_eq!(
        gateway::GatewayMachine::from_json(&json!({ "id": "cm_5" }))
            .expect("a machine")
            .managed_by,
        None
    );
    assert_eq!(read(json!(null)), None);
    assert_eq!(read(json!(false)), None);
    assert_eq!(read(json!(" ")), None);
    assert_eq!(read(json!("bot_worker")).as_deref(), Some("bot_worker"));
    assert!(
        read(json!(true)).is_some(),
        "a value this app does not know still marks it"
    );
}
