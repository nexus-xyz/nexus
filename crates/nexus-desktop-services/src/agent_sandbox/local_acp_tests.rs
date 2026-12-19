use std::{
    collections::BTreeMap,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use futures::future::BoxFuture;
use nexus_workbench::{
    Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench,
    acp_profile::{LocalProfile, LocalScope, Profile, ProfileId, Profiles},
    local_acp::{LocalEvent, SessionIdentity, StartLocal, UNAVAILABLE},
    process,
};
use serde_json::{Value, json};
use uuid::Uuid;

const MANIFEST: &str = env!("CARGO_MANIFEST_DIR");
const SCOPE: &str = "offline|personal";
const SCENARIO: &str = "ACP_SANDBOX_FIXTURE";
const TEST: &str = "agent_sandbox::local_acp_tests::production_acp_sandbox_lifecycle";

struct DesktopFixture(LocalScope);

impl Host for DesktopFixture {
    fn with_local_acp_owner(&self, visit: &mut dyn FnMut(&str, LocalScope)) -> Result<(), String> {
        visit(SCOPE, self.0);
        Ok(())
    }

    fn with_local_acp_publication(&self, publish: &mut dyn FnMut(&str, LocalScope)) -> Result<(), String> {
        self.with_local_acp_owner(publish)
    }

    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch, String>> {
        panic!("fixture must use the local-only launcher")
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        panic!("fixture must not use Gateway")
    }

    fn price(&self, _: &str, _: &nexus_workbench::event::Usage) -> Option<f64> {
        panic!("fixture must not use pricing")
    }

    fn emit(&self, _: Emit) {
        panic!("fixture must not use shared session events")
    }
}

#[test]
fn production_acp_sandbox_lifecycle() {
    if let Ok(scenario) = std::env::var(SCENARIO) {
        let home = create_fixture_home();
        if scenario == "drain" && super::bwrap().is_none() {
            assert!(std::env::var_os("CI").is_none(), "CI requires a working bubblewrap");
            eprintln!("no working bwrap here: skipping the sandboxed launch");
            return;
        }
        assert_eq!(super::serve(), None, "install the Desktop launch hook");
        tokio::runtime::Runtime::new()
            .expect("fixture runtime")
            .block_on(exercise(&scenario, home));
        return;
    }
    for scenario in ["drain", "off", "fallback", "startup-exit"] {
        run_isolated(TEST, scenario);
    }
}

#[test]
fn inherited_local_acp_scenario_refuses_an_existing_home() {
    assert_existing_home_untouched(TEST, "off");
}

#[test]
fn managed_policy_refuses_an_approved_profile() {
    run_isolated(TEST, "managed");
}

fn assert_existing_home_untouched(test: &str, scenario: &str) {
    let home = tempfile::tempdir().expect("sentinel home");
    let cli = home.path().join("cli.json");
    let project = home.path().join("project.txt");
    std::fs::write(&cli, "sentinel CLI config").expect("seed sentinel CLI config");
    std::fs::write(&project, "sentinel project").expect("seed sentinel project");

    let output = fixture_child(test, scenario, home.path())
        .output()
        .expect("run with an inherited scenario and existing sentinel home");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success() && stderr.contains("create fresh fixture home"),
        "{scenario}: {stdout}\n{stderr}"
    );
    assert_eq!(
        std::fs::read_to_string(cli).expect("read sentinel CLI config"),
        "sentinel CLI config"
    );
    assert_eq!(
        std::fs::read_to_string(project).expect("read sentinel project"),
        "sentinel project"
    );
    assert_eq!(home.path().read_dir().expect("list sentinel home").count(), 2);
}

fn run_isolated(test: &str, scenario: &str) {
    let parent = tempfile::tempdir().expect("private fixture parent");
    let home = parent.path().join("home");
    let output = fixture_child(test, scenario, &home)
        .output()
        .expect("run with an isolated Desktop environment");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed;"),
        "{scenario}: {stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn fixture_child(test: &str, scenario: &str, home: &Path) -> std::process::Command {
    let mut command = process::command(std::env::current_exe().expect("test executable"));
    command
        .args(["--exact", test, "--nocapture"])
        .env_clear()
        .envs(std::env::var_os("CI").map(|value| ("CI", value)))
        .env(SCENARIO, scenario)
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("NEXUS_CONFIG", home.join("cli.json"))
        .env("NEXUS_API_KEY", "synthetic-parent-key")
        .env(nexus_desktop_core::agent_cli_config::FLAG, "1");
    if matches!(scenario, "drain" | "fallback") {
        command.env(super::policy::FLAG, "1");
    }
    if scenario == "fallback" {
        command.env("PATH", home.join("no-tools"));
    }
    if scenario == "managed" {
        command.env("NEXUS_MANAGED_CONFIG", home.join("managed.json"));
    }
    command
}

fn create_fixture_home() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").expect("fixture home"));
    let config = std::env::var_os("NEXUS_CONFIG").expect("fixture CLI config");
    assert_eq!(
        Path::new(&config),
        home.join("cli.json"),
        "fixture config belongs in fixture home"
    );
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&home)
        .expect("create fresh fixture home");
    home
}

async fn exercise(scenario: &str, root: PathBuf) {
    let cli = root.join("cli.json");
    let public = root.join("project.txt");
    let trace = root.join("trace.jsonl");
    std::fs::write(&cli, "synthetic CLI credential").expect("seed fixture CLI config");
    std::fs::write(&public, "project fixture").expect("seed readable project");
    let expected_config = crate::paths::agent_cli_config_dir()
        .expect("fixture CLI config directory")
        .join(nexus_desktop_core::agent_cli_config::FILE);
    let mut env: BTreeMap<String, String> = [
        ("ACP_EXPECTED_CONFIG", &expected_config),
        ("ACP_PUBLIC_FILE", &public),
        ("ACP_TRACE", &trace),
    ]
    .into_iter()
    .map(|(key, path)| (key.into(), path.to_str().expect("UTF-8 fixture path").into()))
    .collect();
    if scenario == "drain" {
        let private = root.join(".nexus/vault.json");
        std::fs::create_dir(root.join(".nexus")).expect("fixture CLI directory");
        std::fs::write(&private, "synthetic vault").expect("seed private fixture");
        env.insert(
            "ACP_PRIVATE_FILE".into(),
            private.to_str().expect("UTF-8 fixture path").into(),
        );
    }
    if scenario == "startup-exit" {
        env.insert("ACP_REFUSE_OPEN".into(), "1".into());
    }
    let program = Path::new(MANIFEST)
        .join("../nexus-workbench/tests/fixtures/acp/fresh")
        .canonicalize()
        .expect("locate offline peer");
    let owner = LocalScope {
        user: Uuid::new_v4(),
        installation: Uuid::new_v4(),
    };
    let mut profiles = Profiles::open(&root.join("approvals.db"), SCOPE, owner, |_, _| BTreeMap::new())
        .expect("open fixture registry");
    let id = ProfileId::generate();
    let profile = Profile::parse(
        &json!({
            "version": 1, "name": "Offline peer", "protocol": "acp",
            "command": program, "env": env.keys().collect::<Vec<_>>(),
        })
        .to_string(),
    )
    .expect("parse fixture profile");
    profiles
        .insert(id, owner, LocalProfile::new(profile, env).expect("fixture environment"))
        .expect("save profile");
    let review = profiles.review(id, owner).expect("review profile");
    profiles.approve(id, owner, review).expect("approve profile");
    let wb = Workbench::new(
        nexus_workbench::app_store::open(&root, true).expect("open fixture history"),
        Arc::new(DesktopFixture(owner)),
        Config {
            scope: SCOPE.into(),
            interrupt_grace: Duration::from_millis(100),
            ..Config::default()
        },
    )
    .expect("start fixture workbench");
    let history = wb.custom_acp_history();
    let selection = history
        .select(SessionIdentity::Acp(id), &mut profiles)
        .expect("select approval");
    if scenario == "managed" {
        std::fs::write(root.join("managed.json"), r#"{"org":"managed-fixture"}"#)
            .expect("install policy after selecting the approved profile");
    }
    let started = wb
        .start_local_acp(
            StartLocal::Fresh {
                selection,
                project_id: "offline",
                title: "Sandbox fixture",
            },
            &mut profiles,
            &root,
        )
        .await;
    if scenario == "managed" {
        assert_eq!(started.err().as_deref(), Some(UNAVAILABLE));
        assert!(history.threads().expect("fixture history").is_empty());
        assert!(!trace.exists(), "managed policy must block the peer before it starts");
        return;
    }
    let mut peer = started.expect("start the real local launcher");
    if scenario == "startup-exit" {
        let error = tokio::time::timeout(Duration::from_secs(5), peer.wait())
            .await
            .expect("startup failure deadline")
            .expect_err("the fixture exits during initialize");
        assert!(error.contains("before opening a session"), "{error}");
        assert!(!error.contains("synthetic private stderr"));
        return;
    }
    receive(&mut peer, |event| matches!(event, LocalEvent::Ready { .. })).await;
    let started = read_trace(&trace);
    assert_eq!(started[0]["env"]["NEXUS_API_KEY"], false);
    if scenario != "drain" {
        peer.prompt("exit".into()).expect("exit the fixture");
        tokio::time::timeout(Duration::from_secs(5), peer.wait())
            .await
            .expect("fixture exit deadline")
            .expect_err("peer exits mid-turn");
        return;
    }
    let secrets = super::owned_secrets_dir();
    assert!(secrets.is_dir(), "the shared sandbox can close the secrets base");
    let run_secrets = nexus_workbench::secret_files::session_dir(&secrets, peer.id());
    assert!(
        !run_secrets.exists(),
        "custom ACP must not open a per-run secrets folder"
    );
    peer.prompt("descendant".into()).expect("start the descendant fixture");
    receive(&mut peer, |event| matches!(event, LocalEvent::Delta { .. })).await;
    let child = read_trace(&trace)
        .into_iter()
        .find(|row| row["descendant"].is_number())
        .expect("traced child");
    let pid = host_pid(
        child["descendant"].as_u64().expect("namespace PID"),
        child["namespace"].as_str().expect("PID namespace"),
    );
    peer.interrupt().expect("interrupt the stuck fixture");
    tokio::time::timeout(Duration::from_secs(5), peer.wait())
        .await
        .expect("exit deadline")
        .expect_err("peer ignores cancellation and needs termination");
    tokio::time::timeout(Duration::from_secs(5), async {
        while pid.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the descendant PID must disappear");
    assert!(!read_trace(&trace).iter().any(|row| row["orphaned"] == true));
}

async fn receive(peer: &mut nexus_workbench::local_acp::LocalProcess, matches: impl Fn(&LocalEvent) -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let event = peer.events().recv().await.expect("peer must reach the expected event");
            if matches(&event) {
                break;
            }
        }
    })
    .await
    .expect("event deadline");
}

fn read_trace(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .expect("read fixture trace")
        .lines()
        .map(|line| serde_json::from_str(line).expect("decode fixture trace"))
        .collect()
}

fn host_pid(ns_pid: u64, namespace: &str) -> PathBuf {
    std::fs::read_dir("/proc")
        .expect("scan for the fixture child")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            std::fs::read_link(path.join("ns/pid")).is_ok_and(|link| link == Path::new(namespace))
                && std::fs::read_to_string(path.join("status")).is_ok_and(|status| {
                    status
                        .lines()
                        .filter_map(|line| line.strip_prefix("NSpid:"))
                        .any(|pids| {
                            pids.split_ascii_whitespace().last().and_then(|pid| pid.parse().ok()) == Some(ns_pid)
                        })
                })
        })
        .expect("find the descendant's host PID before interrupt")
}
