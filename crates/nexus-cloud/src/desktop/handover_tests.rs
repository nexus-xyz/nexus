//! A connect over SSH while the machine sets its repository up: the person's setup reaches the machine through its host
//! before this build installs another one, because the SSH script holds it back until that setup ends.

use std::collections::HashMap;
use std::path::PathBuf;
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
const CLAUDE: &str = "sk-ant-oat01-fixture-for-the-handover";

struct TestEnv {
    settings: Arc<Mutex<Settings>>,
    vault: Vault,
    client: Client,
    data: PathBuf,
    gateway: Arc<FakeGateway>,
    /// What the SSH script answers: `wait` while the machine's setup runs, else `yes`.
    provisioned: &'static str,
    /// The machine's host comes online only once the SSH script ran.
    late_host: bool,
    /// While the SSH script runs, a sync finds the machine is a bot's.
    marked_in_setup: bool,
    /// The machine, and how many `host_provision` calls its host had when this build's host was installed.
    machine: Mutex<String>,
    installed_after: Mutex<Option<usize>>,
}

impl TestEnv {
    fn machine(&self) -> String {
        self.machine.lock().expect("machine").clone()
    }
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
        if self.late_host {
            self.gateway.host_online(&self.machine());
        }
        if self.marked_in_setup {
            // Gateway says the host is not online yet, so the hand-over asks for the machine and waits. Once it has
            // asked, a sync marks the machine as a bot's and its host comes online: the hand-over passed its first
            // check, so only one made again before it sends stops it. The order is fixed, not timed.
            let id = self.machine();
            self.gateway.host_offline(&id);
            // How many times Gateway was asked for the machine.
            let path = format!("/{id}");
            let asked = move |gateway: &FakeGateway| {
                gateway
                    .calls()
                    .iter()
                    .filter(|call| call.method == "GET" && call.path == path)
                    .count()
            };
            let before = asked(&self.gateway);
            let (settings, gateway) = (self.settings.clone(), self.gateway.clone());
            std::thread::spawn(move || {
                let started = std::time::Instant::now();
                while asked(&gateway) == before && started.elapsed() < Duration::from_secs(10) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                for machine in settings.lock().expect("settings").machines.iter_mut() {
                    if let Some(cloud) = machine.cloud.as_mut().filter(|_| machine.id == id) {
                        cloud.managed_by = Some("bot_worker".into());
                    }
                }
                gateway.host_online(&id);
            });
        }
        Box::pin(async { Ok(HashMap::from([("provisioned".into(), self.provisioned.into())])) })
    }

    fn open_host(&self, _installer: Installer) -> BoxFuture<'static, Result<Opened, String>> {
        let calls = self.gateway.host_calls(&self.machine()).len();
        self.installed_after.lock().expect("install").get_or_insert(calls);
        Box::pin(async { Err("no host in these tests".into()) })
    }
}

/// Connects a build with its own host to a new machine; the environment says what happened.
async fn connect(provisioned: &'static str, online: bool, late_host: bool) -> Arc<TestEnv> {
    connect_as(provisioned, online, late_host, false).await
}

async fn connect_as(provisioned: &'static str, online: bool, late_host: bool, marked_in_setup: bool) -> Arc<TestEnv> {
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
    let data = std::env::temp_dir().join(format!("nexus-handover-{}", uuid::Uuid::new_v4().simple()));
    let env = Arc::new(TestEnv {
        settings: Arc::new(Mutex::new(Settings::default())),
        vault: Vault::Memory(Default::default()),
        client: client.clone(),
        data: data.clone(),
        gateway: gateway.clone(),
        provisioned,
        late_host,
        marked_in_setup,
        machine: Mutex::default(),
        installed_after: Mutex::new(None),
    });
    let cloud = Cloud::new(env.clone(), Options::default());
    cloud.set_host_online_wait(Duration::from_millis(1500));
    cloud.claude_set(CLAUDE).expect("the Claude token");
    let body = json!({ "repo": "acme/web", "agent": "claude", "prompt": "Fix the login" });
    let session = client.post("/v1/sessions", body).await.expect("a session");
    let id = session["machine"]["id"].as_str().expect("its machine").to_string();
    *env.machine.lock().expect("machine") = id.clone();
    if online {
        gateway.host_online(&id);
    }
    let owner = cloud.inner.owner().expect("signed in");
    let provider = cloud.inner.provider(owner).expect("Gateway");
    wait_ready(&*provider, &id, WAKE_DEADLINE, |_| {}).await.expect("ready");
    cloud.sync().await.expect("the machine list");
    let link = MachineLink {
        inner: Arc::downgrade(&cloud.inner),
        id: id.clone(),
        owner,
    };
    assert!(
        link.own_host(),
        "the relay does not know this build brings its own host"
    );
    let Err(refused) = cloud.inner.reach(owner, &id).await else {
        panic!("no host to open");
    };
    if marked_in_setup {
        // What the fix is for: the person's setup never went through Gateway.
        assert!(
            env.gateway.host_calls(&id).is_empty(),
            "the hand-over sent the setup to a bot's machine"
        );
        // Nor does the open install and start an ordinary host on it.
        assert_eq!(refused.message, managed::MANAGED);
        assert!(
            env.installed_after.lock().expect("install").is_none(),
            "an ordinary host was installed on a bot's machine"
        );
    } else {
        assert!(
            refused.message.contains("no host in these tests"),
            "{}",
            refused.message
        );
    }
    let _ = std::fs::remove_dir_all(data);
    env
}

fn assert_delivered_first(env: &TestEnv) {
    let calls = env.gateway.host_calls(&env.machine());
    let (call, args) = calls.first().expect("the host took the person's setup");
    assert_eq!(call, nexus_workbench::provision::CALL);
    assert_eq!(args["agentEnv"], format!("CLAUDE_CODE_OAUTH_TOKEN={CLAUDE}\n"));
    let before = env.installed_after.lock().expect("install").expect("an install");
    assert!(before >= 1, "the host was replaced before it had the sign-in");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_running_host_gets_the_sign_in_before_another_one_is_installed() {
    assert_delivered_first(&*connect("wait", true, false).await);
}

/// The host came online after the connect began, while the machine's setup holds the SSH script back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_host_that_comes_online_during_the_setup_gets_the_sign_in_too() {
    assert_delivered_first(&*connect("wait", false, true).await);
}

/// A sync finds the machine is a bot's while the hand-over waits for its setup: the person's setup never goes through
/// Gateway, though its host is online and waiting.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_machine_found_to_be_a_bots_mid_connect_gets_no_setup_through_gateway() {
    let env = connect_as("wait", false, false, true).await;
    assert!(env.gateway.host_calls(&env.machine()).is_empty());
}

/// No relay, or a host that is not online: the connect goes on over SSH as before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_an_online_host_the_connect_goes_on() {
    for provisioned in ["yes", "wait"] {
        let env = connect(provisioned, false, false).await;
        assert!(env.gateway.host_calls(&env.machine()).is_empty());
        assert_eq!(*env.installed_after.lock().expect("install"), Some(0));
    }
}
