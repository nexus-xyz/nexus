//! The agents of this computer on version 2: when the host reads them, and what an app sees of a read. A stand-in
//! answers each read, so nothing starts here. `tests/agents.rs` reads real processes.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::channel::{
    mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
    oneshot,
};
use futures::future::BoxFuture;
use nexus_client::local_agents::install::Failure;
use nexus_client::local_agents::{self, LocalAgent};
use nexus_desktop_core::settings::Settings;
use nexus_desktop_core::settings_file::SettingsFile;
use nexus_protocol::agent_installs::InstallKind;
use nexus_protocol::conformance::{AsyncTarget, Received};
use nexus_workbench::agent_login::{Command, Event, Runner};
use nexus_workbench::event::SessionAgent;
use nexus_workbench::plans::{Limit, NoReading, PlanUsage, ResetOutcome, Resets};
use serde_json::{Value, json};

use super::agents::{Agents, Ask, Login, Programs, Reading, Update};
use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame, made};
use crate::server::{Peer, Server};

fn local(agent: SessionAgent, login: Option<local_agents::Login>) -> LocalAgent {
    LocalAgent {
        agent: agent.as_str().into(),
        installed: login.is_some(),
        path: None,
        version: login.is_some().then(|| "2.1.0".into()),
        installation: None,
        login,
        plan: None,
        problem: None,
    }
}

fn missing(agent: SessionAgent) -> Reading {
    Reading {
        local: local(agent, None),
        plans: Vec::new(),
        update: None,
    }
}

/// A computer that has none of the agents.
pub(super) fn none_installed() -> Agents {
    let none = Codex::default();
    none.0.lock().expect("the stand-in").missing = true;
    Agents::of(Arc::new(none))
}

pub(super) fn plan(account: Option<&str>, email: &str, used: &[f64]) -> PlanUsage {
    let limits = used.iter().map(|used| Limit {
        models: Vec::new(),
        label: "Weekly".into(),
        used_percent: *used,
        resets_at: Some(1_766_000_000_000),
    });
    let read = json!({"agent": "codex", "account": account, "email": email, "plan": "plus", "signedIn": true,
        "active": false, "limits": limits.collect::<Vec<_>>(), "error": null});
    serde_json::from_value(read).expect("a reading")
}

/// A login that this host started.
pub(super) struct Started {
    pub(super) login: Login,
    pub(super) says: UnboundedSender<Event>,
    pub(super) told: UnboundedReceiver<Command>,
}

/// An installer that this host started.
pub(super) struct Installs {
    pub(super) agent: SessionAgent,
    pub(super) kind: InstallKind,
    pub(super) said: Arc<dyn Fn(&str) + Send + Sync>,
    pub(super) ends: oneshot::Sender<Result<(), Failure>>,
}

#[derive(Default)]
pub(super) struct Played {
    pub(super) missing: bool,
    /// The version that is here, when it is not 2.1.0.
    pub(super) version: Option<String>,
    /// How the agents that are here are updated, and their newest version.
    pub(super) update: Option<Update>,
    pub(super) latest: Option<String>,
    pub(super) installers: Vec<Installs>,
    /// Claude Code is here too, on its plan.
    pub(super) claude: bool,
    plans: Vec<PlanUsage>,
    asked: Vec<Ask>,
    pub(super) folder: Option<PathBuf>,
    pub(super) browser: bool,
    /// Goes away when this host looks for a browser, so between two looks at an account.
    pub(super) loses: Option<PathBuf>,
    pub(super) settings: Option<Arc<Kept>>,
    pub(super) logins: Vec<Started>,
    pub(super) signed_out: Vec<Option<String>>,
    pub(super) resets: Vec<String>,
    pub(super) reset: Option<Result<ResetOutcome, String>>,
}

/// The person's settings, in a file of this test.
pub(super) struct Kept {
    file: SettingsFile,
    _folder: tempfile::TempDir,
}

impl Default for Kept {
    fn default() -> Kept {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("settings.json");
        Kept {
            file: SettingsFile { path },
            _folder: folder,
        }
    }
}

impl Kept {
    /// The settings as another app reads them now.
    pub(super) fn load(&self) -> Settings {
        self.file.load()
    }
}

/// What Codex answers next, and what it was asked. No other agent is here, unless `claude` says so.
#[derive(Clone, Default)]
pub(super) struct Codex(pub(super) Arc<Mutex<Played>>);

impl Programs for Codex {
    fn read(&self, _: &Server, agent: SessionAgent, ask: Ask) -> Reading {
        let mut played = self.0.lock().expect("the stand-in");
        if agent == SessionAgent::Claude && played.claude {
            return Reading {
                local: local(agent, Some(local_agents::Login::Plan)),
                plans: Vec::new(),
                update: played.update.clone(),
            };
        }
        if agent != SessionAgent::Codex || played.missing {
            return missing(agent);
        }
        played.asked.push(ask);
        let mut local = local(agent, Some(local_agents::Login::Plan));
        local.version = played.version.clone().or(local.version);
        Reading {
            local,
            plans: played.plans.clone(),
            update: played.update.clone(),
        }
    }

    fn own_folder(&self, _: &Server, _: SessionAgent) -> Option<PathBuf> {
        self.0.lock().expect("the stand-in").folder.clone()
    }

    fn sign_in(&self, _: &Arc<Server>, login: Login) -> (Runner, UnboundedReceiver<Event>) {
        let (runner, told) = Runner::fake();
        let (says, events) = unbounded();
        let started = Started { login, says, told };
        self.0.lock().expect("the stand-in").logins.push(started);
        (runner, events)
    }

    fn read_login(&self, _: &Server, login: &Login) -> Option<PlanUsage> {
        let played = self.0.lock().expect("the stand-in");
        played.plans.iter().find(|plan| plan.account == login.account).cloned()
    }

    fn sign_out(&self, _: &Server, _: SessionAgent, account: Option<&str>) -> Result<(), String> {
        let mut played = self.0.lock().expect("the stand-in");
        played.signed_out.push(account.map(str::to_owned));
        Ok(())
    }

    fn use_reset(&self, _: &Server, _: SessionAgent, _: Option<&str>, attempt: &str) -> Result<ResetOutcome, String> {
        let mut played = self.0.lock().expect("the stand-in");
        played.resets.push(attempt.to_owned());
        played.reset.take().unwrap_or(Ok(ResetOutcome::Reset))
    }

    fn latest(&self, _: &Server, _: SessionAgent, _: Ask) -> BoxFuture<'static, Option<String>> {
        let latest = self.0.lock().expect("the stand-in").latest.clone();
        Box::pin(async move { latest })
    }

    fn install(
        &self,
        _: &Arc<Server>,
        agent: SessionAgent,
        kind: InstallKind,
        said: Arc<dyn Fn(&str) + Send + Sync>,
    ) -> BoxFuture<'static, Result<(), Failure>> {
        let (ends, ended) = oneshot::channel();
        let installs = Installs {
            agent,
            kind,
            said,
            ends,
        };
        self.0.lock().expect("the stand-in").installers.push(installs);
        Box::pin(async move { ended.await.expect("the test ends it") })
    }

    fn settings(&self) -> Option<SettingsFile> {
        let kept = self.0.lock().expect("the stand-in").settings.clone();
        kept.map(|kept| kept.file.clone())
    }

    fn has_browser(&self, _: &Server) -> bool {
        let mut played = self.0.lock().expect("the stand-in");
        if let Some(folder) = played.loses.take() {
            std::fs::remove_dir_all(folder).expect("the folder goes");
        }
        played.browser
    }
}

impl Codex {
    pub(super) fn says(&self, plans: Vec<PlanUsage>) {
        self.0.lock().expect("the stand-in").plans = plans;
    }

    fn asked(&self) -> Vec<Ask> {
        std::mem::take(&mut self.0.lock().expect("the stand-in").asked)
    }

    /// A host with this Codex and no other agent, and an app that said hello.
    async fn host(&self) -> Host {
        let mut host = made(&[], json!({})).await;
        self.moves_in(&mut host);
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
        let features = frame(&mut host).await["hello"]["features"].take();
        assert!(features.as_array().expect("features").contains(&json!("agents")));
        host
    }

    pub(super) fn moves_in(&self, host: &mut Host) {
        let server = Arc::get_mut(&mut host.server).expect("no client yet");
        server.hub.agents = Agents::of(Arc::new(self.clone()));
    }
}

/// The last list that the app got, once no other comes.
pub(super) async fn agents(host: &mut Host) -> Vec<Value> {
    let mut last = None;
    while let Received::Frame(mut push) = host.receive().await {
        if push["event"] == "agentsChanged" {
            last = Some(push["payload"]["agents"].take());
        }
    }
    let last = last.expect("a list of agents");
    last.as_array().expect("a list").clone()
}

pub(super) fn named<'a>(agents: &'a [Value], name: &str) -> &'a Value {
    let found = agents.iter().find(|agent| agent["agent"] == name);
    found.unwrap_or_else(|| panic!("no {name} in {agents:?}"))
}

async fn quiet(host: &mut Host) {
    let next = host.receive().await;
    assert!(matches!(next, Received::Quiet), "{next:?}");
}

#[test]
fn an_app_sees_what_is_installed_who_is_signed_in_and_what_is_left() {
    on_a_still_clock(async {
        let codex = Codex::default();
        let mut own = plan(None, "ana@example.com", &[99.7]);
        own.resets = Some(Resets {
            available: 2,
            expires_at: None,
        });
        let mut extra = plan(Some("a_1"), "", &[]);
        (extra.email, extra.plan, extra.signed_in) = (None, None, false);
        extra.no_reading = Some(NoReading::SignedOut);
        codex.says(vec![own, extra]);
        let mut host = codex.host().await;
        assert_eq!(call(&mut host, "watchAgents", json!({})).await["ok"], json!({"sub": 1}));

        let agents = agents(&mut host).await;
        let codex = named(&agents, "codex");
        assert_eq!(codex["plan"], "ChatGPT");
        assert_eq!(codex["install"], json!({"state": "installed", "version": "2.1.0"}));
        assert!(codex["checkedAt"].is_string() && codex["checking"].is_null(), "{codex}");
        let own = &codex["accounts"][0];
        assert_eq!(
            (&own["id"], &own["state"], &own["starts"]),
            (&json!(""), &json!("signedIn"), &json!(true))
        );
        assert_eq!(
            (&own["email"], &own["plan"]),
            (&json!("ana@example.com"), &json!("ChatGPT Plus"))
        );
        // Something is left, so it is not 100.
        let limit = json!([{"label": "Weekly", "usedPercent": 99, "resetsAt": "2025-12-17T19:33:20.000Z"}]);
        assert_eq!((&own["limits"], &own["resets"]), (&limit, &json!({"available": 2})));
        let extra = json!({"id": "a_1", "state": "signedOut"});
        assert_eq!(codex["accounts"][1], extra);

        let claude = named(&agents, "claude");
        assert_eq!(claude["install"]["state"], "missing");
        assert!(
            claude["install"]["command"]
                .as_str()
                .is_some_and(|command| !command.is_empty())
        );
        assert_eq!(claude["accounts"], Value::Null);
    });
}

/// Claude Code says nothing of its limits during a turn, and a check can fail. That is no plan with room.
#[test]
fn a_read_that_brings_no_limits_keeps_the_last_ones() {
    on_a_still_clock(async {
        let codex = Codex::default();
        codex.says(vec![plan(None, "ana@example.com", &[80.0])]);
        let mut host = codex.host().await;
        call(&mut host, "watchAgents", json!({})).await;
        let before = named(&agents(&mut host).await, "codex").clone();

        let mut silent = plan(None, "ana@example.com", &[]);
        silent.unavailable = true;
        codex.says(vec![silent.clone()]);
        call(&mut host, "checkAgents", json!({"agent": "codex"})).await;
        let after = named(&agents(&mut host).await, "codex").clone();
        assert_eq!(after["accounts"][0]["limits"], before["accounts"][0]["limits"]);
        assert_eq!(
            after["accounts"][0]["limitsAt"], before["checkedAt"],
            "it says how old they are"
        );

        // Another person's limits are not these.
        silent.email = Some("ben@example.com".into());
        codex.says(vec![silent]);
        call(&mut host, "checkAgents", json!({"agent": "codex"})).await;
        let other = named(&agents(&mut host).await, "codex").clone();
        assert_eq!(other["accounts"][0]["limits"], Value::Null, "{other}");
    });
}

#[test]
fn the_host_reads_them_while_an_app_watches_and_when_the_person_asks() {
    on_a_still_clock(async {
        let codex = Codex::default();
        codex.says(vec![plan(None, "ana@example.com", &[1.0])]);
        let mut host = codex.host().await;
        host.settle().await;
        assert_eq!(codex.asked(), [], "nobody watches");

        call(&mut host, "watchAgents", json!({})).await;
        agents(&mut host).await;
        assert_eq!(codex.asked(), [Ask::Watch]);
        // A second app soon after gets the same read.
        call(&mut host, "watchAgents", json!({})).await;
        agents(&mut host).await;
        assert_eq!(codex.asked(), []);

        call(&mut host, "checkAgents", json!({})).await;
        agents(&mut host).await;
        assert_eq!(codex.asked(), [Ask::Check]);

        host.advance(Duration::from_secs(301).as_millis() as u64).await;
        host.settle().await;
        assert_eq!(codex.asked(), [Ask::Watch], "one read for both");
        agents(&mut host).await;

        for sub in [1, 2] {
            call(&mut host, "unwatch", json!({"sub": sub})).await;
        }
        host.advance(Duration::from_secs(900).as_millis() as u64).await;
        host.settle().await;
        assert_eq!(codex.asked(), [], "nobody watches");
        quiet(&mut host).await;
    });
}

#[test]
fn a_host_has_the_agents_of_its_own_computer_only() {
    on_a_still_clock(async {
        let mut host = Codex::default().host().await;
        for (name, args, param) in [
            ("watchAgents", json!({"machine": "cm_1"}), "machine"),
            ("checkAgents", json!({"machine": "cm_1"}), "machine"),
            ("checkAgents", json!({"agent": "never"}), "agent"),
        ] {
            let error = call(&mut host, name, args).await["error"].take();
            assert_eq!(
                (&error["code"], &error["param"]),
                (&json!("invalid_request"), &json!(param))
            );
        }
        quiet(&mut host).await;
    });
}

#[test]
fn an_app_through_gateway_sees_none_of_a_signed_out_service() {
    on_a_still_clock(async {
        let codex = Codex::default();
        let mut host = made(&[], json!({})).await;
        codex.moves_in(&mut host);
        host.signs_out();
        host.peer = Peer::Relayed;
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
        frame(&mut host).await;
        for name in ["watchAgents", "checkAgents"] {
            let answer = call(&mut host, name, json!({})).await;
            assert_eq!(answer["error"]["code"], "engine_signed_out", "{answer}");
        }
        assert_eq!(codex.asked(), []);
    });
}
