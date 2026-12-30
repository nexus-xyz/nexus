//! The host plays the protocol's shared scenarios: its real socket code, workbench and store, with an agent the test
//! plays ([`nexus_workbench::core_test`]).

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures::stream::{SplitSink, SplitStream};
use futures::{FutureExt, SinkExt, StreamExt};
use nexus_desktop_core::settings_file::SettingsFile;
use nexus_protocol::conformance::{AsyncTarget, Received, Scenario, Setup, Step, Vars, bundled, play};
use nexus_protocol::hello::Limits;
use nexus_workbench::api::Api;
use nexus_workbench::core_test::{Facts, PlayedSession};
use nexus_workbench::event::{SessionAgent, WbEvent};
use nexus_workbench::process::Shell;
use nexus_workbench::provider::LocalProvidersOptIn;
use nexus_workbench::shell_pty::{self, Shells};
use nexus_workbench::store::Store;
use nexus_workbench::{Config, Workbench};
use serde_json::{Map, Value, json};
use tokio::io::DuplexStream;
use tokio::sync::watch;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;

use super::bare_machine::BareMachine;
use crate::engine_settings::EngineSettings;
use crate::gateway::{HeadlessHost, HeadlessMachine};
use crate::provision::Places;
use crate::server::{HostInfo, Hub, PROTOCOL, Peer, Server, serve_socket};

/// The scenarios this host does not play, by name, and why.
const SKIPPED: &[(&str, &str)] = &[
    #[cfg(not(unix))]
    (
        "terminal-idle",
        "nothing says here whether a shell runs something, so `idle` is missing (`terminals_tests.rs`)",
    ),
    (
        "lagged",
        "a slow app's events wait in the store, so no subscription ends",
    ),
    ("token-expiry", "the host's token does not end"),
    (
        "start-request",
        "an agent asks to start a session from a project; the workbench's tests play that",
    ),
    ("workspace-shared-repository", GUEST),
    ("workspace-shared-no-repository", GUEST),
    ("workspace-owner-only", GUEST),
    ("workspace-shared-extras", GUEST),
    ("workspace-extras-owner-only", GUEST),
    ("delete-file-owner-only", GUEST),
    ("agent-work-owner-only", GUEST),
    ("rewind-with-files-owner-only", GUEST),
    (
        "agents",
        "the host reads the agents of its own computer (agents_tests.rs plays them)",
    ),
    ("agent-accounts", "agent_accounts_tests.rs plays the sign-ins"),
    ("agent-installs", "agent_installs_tests.rs plays the installers"),
    (
        "cloud-projects",
        "Gateway says which projects the person is in (cloud_projects_tests.rs has a stand-in)",
    ),
    ("cloud-clone", "the same"),
    (
        "custom-agents",
        "a real agent proposes them (custom_agents_tests.rs plays them)",
    ),
    (
        "pull-request",
        "the code host is behind this computer's `gh` (`pull_requests_tests.rs` has a stand-in)",
    ),
    (
        "pull-request-watch",
        "the watch asks this computer's `gh` (`pull_request_watch_tests.rs` tells it what it read)",
    ),
    (
        "git-identity",
        "it asks a model for the drafts (`git_setup_tests.rs` plays the name)",
    ),
    ("pull-request-owner-only", GUEST),
    ("pull-request-third-party", GUEST),
    ("pull-request-watch-owner-only", GUEST),
    ("pull-request-watch-third-party", GUEST),
    (
        "account",
        "this host has no list of the person's organizations and projects",
    ),
    ("ui-who-answers", GUEST),
    (
        "sign-in-engine",
        "a cloud machine signs itself in, and `sign_in_tests.rs` plays the service of a computer",
    ),
    ("keep-sign-in", "as `sign-in-engine`"),
    (
        "terminal-lagged",
        "a slow app's output waits with the terminal, so no subscription ends",
    ),
    ("queue", LOGS_AT_ONCE),
    (
        "interrupt",
        "send now adds the message to the running turn, and does not stop it",
    ),
    ("queue-words", LOGS_AT_ONCE),
    ("stop-holds-queue", LOGS_AT_ONCE),
    (
        "session-list",
        "this test's sessions start with none archived, and list pushes wait a second on a clock that stands still",
    ),
    (
        "chat-settings",
        "this host runs coding sessions, so it has no chat to set a team or web search on",
    ),
    ("acted-at", CLOCK),
    ("attention-at", CLOCK),
    ("continue-after-limit", CLOCK),
    (
        "listing",
        "a settle ends the session's agent, and the next message starts a real one",
    ),
    (
        "subsession",
        "a subsession starts a real agent (`commands_tests.rs` has its refusals)",
    ),
    (
        "fork",
        "a fork needs a git project and an agent that ran (`session_rows_tests.rs` has its row)",
    ),
    ("rest-facts", "a played agent leaves no work in the background"),
    (
        "nested-sessions",
        "the engine's list has every session already, so it takes no `within`",
    ),
    (
        "merge-back",
        "this test's sessions have no project on disk (the workbench's `linked_merge.rs` merges real ones)",
    ),
    ("merge-back-owner-only", GUEST),
    (
        "project-files",
        "this host's projects are folders that it adds itself (`project_files_tests.rs` searches one)",
    ),
    ("project-files-owner-only", GUEST),
    ("merge-back-third-party", GUEST),
    (
        "machines",
        "Gateway has the person's cloud machines, and an engine knows none",
    ),
];

const GUEST: &str = "a client with the host's token is the owner, and Gateway keeps anyone else out";

// `commands_tests.rs` has the queue's tests.
const LOGS_AT_ONCE: &str =
    "this host stores a message when it is sent, also one that waits, so the events have other places";
// `row_facts_tests.rs` has these rules' tests.
const CLOCK: &str = "the host stores its machine's time, which no test moves";

/// A session of a server that does not send every optional fact. Each row of this host has them.
const OLDER: &str = "cs_old";

/// The folders of scenarios this host does not play. It offers no operation of theirs, except of `start`: those
/// scenarios name agents, models and places of their own, and this host answers what the computer has
/// (`start_resolver`'s shared cases cover its rules).
const NOT_PLAYED: &[&str] = &["computer", "start"];

pub(super) const SCOPE: &str = "gw|org_1";

fn ms(row: &Value, field: &str) -> i64 {
    let text = row[field].as_str().unwrap_or_default();
    chrono::DateTime::parse_from_rfc3339(text)
        .expect("a scenario's time")
        .timestamp_millis()
}

/// This host's own limits, with a scenario's over them.
fn limits(server: &Server, changed: &Map<String, Value>) -> Limits {
    let mut limits = serde_json::to_value(super::limits(server)).expect("limits");
    for (name, value) in changed {
        limits[name] = value.clone();
    }
    serde_json::from_value(limits).expect("a scenario's limits")
}

/// What a scenario's row says of its agent and its listing, as a session's summary has it.
fn summary(row: &Value) -> Map<String, Value> {
    let mut summary = Map::new();
    for (field, own) in [
        ("model", "model"),
        ("mode", "permissionMode"),
        ("effort", "effort"),
        ("fast", "fast"),
    ] {
        if let Some(value) = row.get(field).filter(|value| !value.is_null()) {
            summary.insert(own.to_owned(), value.clone());
        }
    }
    for (field, own) in [("actedAt", "actedAt"), ("attentionAt", "listedAt")] {
        if row.get(field).is_some() {
            summary.insert(own.to_owned(), ms(row, field).into());
        }
    }
    if let Some(limited) = row.get("limited") {
        let resets_at = limited.get("resetsAt").map(|_| ms(limited, "resetsAt"));
        let stop = json!({"resetsAt": resets_at, "scheduled": limited["scheduled"]});
        summary.insert("limited".to_owned(), stop);
    }
    if let Some(from) = row.get("handoffFrom") {
        let from = json!({"threadId": from["session"], "title": from["title"], "agent": from["agent"]});
        summary.insert("handoffFrom".to_owned(), from);
    }
    if let Some(details) = row.get("details") {
        summary.extend(stored(details));
    }
    // A scenario's agent that no host knows stands for one with no fast mode.
    let known = row["agent"].as_str().and_then(SessionAgent::parse);
    let agent = known.unwrap_or(SessionAgent::Nexus);
    summary.insert("agent".to_owned(), agent.as_str().into());
    summary
}

/// What the store holds of a row's `details`.
fn stored(details: &Value) -> Map<String, Value> {
    let mut summary = Map::new();
    for (field, own) in [
        ("costUsd", "costUsd"),
        ("contextTokens", "contextTokens"),
        ("contextWindow", "contextWindow"),
        ("account", "account"),
        ("source", "sourceThreadId"),
        ("group", "groupId"),
        ("startedBy", "spawnedBy"),
        ("orchestration", "orchestration"),
        ("crossProject", "crossProject"),
    ] {
        if let Some(value) = details.get(field) {
            summary.insert(own.to_owned(), value.clone());
        }
    }
    if details["provider"]
        .as_str()
        .is_some_and(|id| id.starts_with("subscription:"))
    {
        summary.insert("via".to_owned(), "subscription".into());
    }
    let pulls = json!({"pullRequest": details["pullRequest"], "pullRequests": details["pullRequests"]});
    if let Some(worktree) = details.get("worktree") {
        let mut worktree = worktree.clone();
        worktree["path"] = "/a/worktree".into();
        worktree["pullRequest"] = pulls["pullRequest"].clone();
        worktree["pullRequests"] = pulls["pullRequests"].clone();
        worktree["review"] = details["review"].clone();
        if let Some(changes) = worktree.get_mut("changes") {
            changes["fileCount"] = changes["files"].take();
            changes["files"] = json!([]);
            changes["seq"] = 1.into();
        }
        summary.insert("worktree".to_owned(), worktree);
    } else if let Some(urls) = details.get("pullRequests") {
        summary.insert("pullRequests".to_owned(), urls.clone());
    }
    summary
}

/// The steps without those of the [`OLDER`] server's session: a call, and its answer.
fn without_older(steps: Vec<Step>) -> Vec<Step> {
    let mut calls = Vec::new();
    let mut kept = Vec::new();
    for step in steps {
        match &step {
            Step::Send(frame) if frame["args"]["session"] == OLDER => calls.push(frame["id"].clone()),
            Step::Expect(frame) if frame.get("id").is_some_and(|id| calls.contains(id)) => {}
            _ => kept.push(step),
        }
    }
    kept
}

fn event(value: &Value) -> WbEvent {
    serde_json::from_value(value.clone()).expect("a scenario's event")
}

pub(super) struct App {
    sink: SplitSink<WebSocketStream<DuplexStream>, Message>,
    source: SplitStream<WebSocketStream<DuplexStream>>,
    /// What it read while the clock ran, for the test to see.
    read: VecDeque<Received>,
}

impl App {
    /// What came, if anything did. Reading answers the host's pings.
    fn next(&mut self) -> Option<Received> {
        self.read.pop_front().or_else(|| self.comes())
    }

    fn comes(&mut self) -> Option<Received> {
        loop {
            return match self.source.next().now_or_never()? {
                Some(Ok(Message::Text(text))) => {
                    Some(Received::Frame(serde_json::from_str(&text).expect("a JSON frame")))
                }
                Some(Ok(Message::Close(frame))) => {
                    Some(Received::Closed(frame.map_or(1005, |frame| frame.code.into())))
                }
                Some(Ok(_)) => continue,
                Some(Err(_)) | None => Some(Received::Closed(1006)),
            };
        }
    }
}

/// A host on a cloud machine, with sessions a test plays the agents of, and one client.
pub(super) struct Host {
    pub(super) server: Arc<Server>,
    pub(super) sessions: BTreeMap<String, PlayedSession>,
    /// The text each message streamed so far, by session and message.
    texts: BTreeMap<(String, String), String>,
    limits: Limits,
    app: Option<App>,
    /// Who the next client is.
    pub(super) peer: Peer,
    paused: bool,
    /// How often a watch looks by itself, for a scenario whose steps say nothing of it. The clock moves this far when
    /// nothing came. Zero: it stands still.
    looks: std::time::Duration,
    stop: watch::Sender<bool>,
    root: tempfile::TempDir,
    folder: std::path::PathBuf,
    claude: Arc<AtomicBool>,
}

/// The folder that a scenario adds as a project. No session works there: the sessions here have no project.
const NEW_PROJECT: &str = "website";
/// The person's git settings here, so that no test reads or writes those of who runs it.
const GIT_SETTINGS: &str = "gitconfig";

impl Host {
    /// Sends `frame`, and does not touch the clock, so a test on real time can send any call.
    pub(super) async fn writes(&mut self, frame: &Value) {
        let app = self.app.as_mut().expect("a connection");
        // A refused client can still write: what it reads next is the close.
        let _ = app.sink.send(Message::text(frame.to_string())).await;
    }

    /// Where every session's agent works.
    pub(super) fn folder(&self) -> &std::path::Path {
        &self.folder
    }

    /// The person's git settings, as far as a test wrote them.
    pub(super) fn git_settings(&self) -> String {
        std::fs::read_to_string(self.root.path().join(GIT_SETTINGS)).unwrap_or_default()
    }

    /// The computer has Claude Code from here on. A schedule needs an agent that is installed.
    pub(super) fn install_claude(&self) {
        self.claude.store(true, Ordering::Relaxed);
    }

    fn shells(&self) -> &Shells {
        self.server.shells.as_ref().expect("shells")
    }

    pub(super) fn new(token: &str) -> Host {
        let root = tempfile::tempdir().expect("a folder");
        std::fs::write(root.path().join(crate::files::CLOUD), "{}").expect("cloud.json");
        // No test starts the agents of the computer it runs on.
        let mut hub = Hub::new();
        hub.agents = super::agents_tests::none_installed();
        let host = Arc::new(HeadlessHost::new(
            None,
            root.path().to_path_buf(),
            hub.clone(),
            Shell::sh(),
            false,
            LocalProvidersOptIn::Disabled,
        ));
        let config = Config {
            scope: SCOPE.into(),
            terminal: true,
            git_settings: Some(root.path().join(GIT_SETTINGS)),
            // A free port, so a schedule can have a webhook.
            trigger_port: Some(0),
            accounts: Some(root.path().join("accounts")),
            // Never the notes of the person who runs the tests.
            memory: Some(nexus_agent_memory::Store::new(root.path().join("memory"))),
            ..Config::default()
        };
        let workbench = Workbench::new(Store::in_memory().expect("store"), host.clone(), config).expect("workbench");
        workbench.play_commands();
        let home = root.path().to_path_buf();
        let folder = home.join("folder");
        std::fs::create_dir(&folder).expect("a folder");
        std::fs::create_dir(home.join(NEW_PROJECT)).expect("a folder");
        let machine = BareMachine::new(HeadlessMachine {
            home: home.clone(),
            host: host.clone(),
        });
        let claude = machine.claude();
        let shells = Shells::played(shell_pty::Limits::default());
        shells.claim_in(&workbench);
        let server = Server {
            api: Api::new(workbench, Arc::new(machine)),
            hub,
            token: token.into(),
            info: HostInfo {
                version: "test".into(),
                protocol: PROTOCOL,
                machine: "cm_1".into(),
                org: None,
                features: Vec::new(),
            },
            local: None,
            provision: Some(Places::new(home.clone(), home)),
            shells: Some(shells),
            runners: None,
            tools_host: Some(host),
        };
        Host {
            limits: super::limits(&server),
            server: Arc::new(server),
            sessions: BTreeMap::new(),
            texts: BTreeMap::new(),
            app: None,
            peer: Peer::Local,
            paused: false,
            looks: std::time::Duration::ZERO,
            stop: watch::channel(false).0,
            folder,
            root,
            claude,
        }
    }

    /// The settings that the person's apps share.
    pub(super) fn settings_file(&self) -> SettingsFile {
        SettingsFile {
            path: self.root.path().join("settings.json"),
        }
    }

    /// Gives the service the settings that the person's apps share. Answers their file.
    pub(super) fn keeps_settings(&self, policy: fn() -> nexus_desktop_core::policy::Policy) -> SettingsFile {
        let file = self.settings_file();
        let settings = EngineSettings::new(file.clone(), self.root.path().to_path_buf()).with_policy(policy);
        self.server.local.as_ref().expect("the service").set_settings(settings);
        file
    }

    /// Gives the service the list of MCP servers in the shared settings. Answers their file, and the store of the
    /// values.
    pub(super) fn keeps_servers(&self) -> (SettingsFile, nexus_desktop_core::secrets::Vault) {
        let file = self.settings_file();
        let vault = nexus_desktop_core::secrets::Vault::Memory(Default::default());
        let own = crate::own_mcp::OwnServers::new(file.clone(), vault.clone());
        self.server.local.as_ref().expect("the service").set_own_servers(own);
        (file, vault)
    }

    /// Makes it the service on a person's computer that nobody signed in.
    pub(super) fn signs_out(&mut self) {
        let server = Arc::get_mut(&mut self.server).expect("no client yet");
        server.local = server.tools_host.clone();
    }

    /// Lets everything that can go on now go on. The clock stands still: the runtime has one thread for blocking work,
    /// so an empty job ends after every job before it, and what those wake runs before the next round.
    pub(super) async fn settle(&self) {
        for _ in 0..20 {
            self.round().await;
        }
    }

    async fn round(&self) {
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        nexus_task::spawn_blocking(|| ()).await.expect("the blocking thread");
    }

    async fn next(&mut self) -> Option<Received> {
        for _ in 0..20 {
            if let Some(read) = self.app.as_mut().expect("a connection").next() {
                return Some(read);
            }
            self.round().await;
        }
        None
    }

    /// Sends a message that can be no JSON at all.
    pub(super) async fn send_raw(&mut self, message: Message) {
        let app = self.app.as_mut().expect("a connection");
        // A refused client can still write: what it reads next is the close.
        let _ = app.sink.send(message).await;
    }
}

impl AsyncTarget for Host {
    fn vars(&self) -> Vars {
        let new_project = self.root.path().join(NEW_PROJECT);
        Vars::from([
            ("token".to_owned(), self.server.token.clone().into()),
            ("folder".to_owned(), new_project.to_string_lossy().into()),
        ])
    }

    async fn setup(&mut self, setup: &Setup) {
        self.limits = limits(&self.server, &setup.limits);
        if let Some(kept) = setup.limits.get("terminalKeptBytes") {
            let server = Arc::get_mut(&mut self.server).expect("no client yet");
            server.shells = Some(Shells::played(shell_pty::Limits {
                buffer: kept.as_u64().expect("a number") as usize,
                ..shell_pty::Limits::default()
            }));
        }
        if let Some(notes) = &setup.notes {
            // A cloud machine keeps no notes that an app can change.
            self.signs_out();
            super::shared_memory_tests::saves(self, notes);
        }
        for session in &setup.sessions {
            let row = &session.row;
            let text = |field: &str| row[field].as_str().map(str::to_owned);
            let facts = Facts {
                id: text("id").expect("an id"),
                title: text("title").expect("a title"),
                scope: SCOPE.into(),
                parent: text("parent"),
                created_at: ms(row, "createdAt"),
                updated_at: ms(row, "updatedAt"),
                summary: summary(row),
                folder: self.folder().to_path_buf(),
            };
            if let Some(workspace) = &session.workspace {
                super::played_folder::make(self.folder(), workspace);
            }
            if !session.tools.is_empty() {
                let tools = session.tools.iter().map(|tool| super::tools::Listed {
                    tool: nexus_workbench::session_tools::Tool {
                        name: tool.name.clone(),
                        description: None,
                    },
                    server: tool.server.clone(),
                    requires: tool.requires.iter().map(|feature| feature.as_str().into()).collect(),
                });
                self.server.hub.v2.play_tools(&facts.id, tools.collect());
            }
            let events: Vec<WbEvent> = session.events.iter().map(event).collect();
            let workbench = self.server.api.workbench();
            let played = workbench.play_session(&facts, &events).expect("a session");
            for terminal in &session.terminals {
                let (id, output) = (terminal.id.as_str(), terminal.output.as_str());
                if terminal.kind == "command" {
                    let (command, waits) = (
                        terminal.command.as_deref(),
                        terminal.state.as_deref() == Some("awaitingUser"),
                    );
                    workbench.play_command(&facts.id, id, command, waits, output);
                    for text in &terminal.agent_inputs {
                        workbench.agent_types(id, text);
                    }
                } else {
                    self.shells().play(&facts.id, id, output);
                }
            }
            self.sessions.insert(facts.id, played);
        }
    }

    async fn connect(&mut self) {
        self.app = None;
        let (ours, theirs) = tokio::io::duplex(1 << 20);
        let theirs = WebSocketStream::from_raw_socket(theirs, Role::Server, None).await;
        let (server, stop) = (self.server.clone(), self.stop.subscribe());
        if self.limits == super::limits(&self.server) {
            nexus_task::spawn(serve_socket(theirs, server, stop, self.peer));
        } else {
            let (sink, source) = theirs.split();
            nexus_task::spawn(super::serve(sink, source, server, stop, self.peer, self.limits));
        }
        let ours = WebSocketStream::from_raw_socket(ours, Role::Client, None).await;
        let (sink, source) = ours.split();
        self.app = Some(App {
            sink,
            source,
            read: VecDeque::new(),
        });
        self.paused = false;
        self.settle().await;
    }

    async fn send(&mut self, frame: Value) {
        self.writes(&frame).await;
        if frame["call"] == "writeTerminal" {
            // The output of two writes can come in one push. A scenario expects one for each.
            self.settle().await;
        }
        if frame["call"] == "deleteSession" || frame["call"] == "configureSession" {
            // The host looks again after a moment: whether the agent ended, or took the change.
            self.settle().await;
            tokio::time::advance(std::time::Duration::from_millis(20)).await;
        }
    }

    async fn receive(&mut self) -> Received {
        if self.paused {
            return Received::Quiet;
        }
        if let Some(read) = self.next().await {
            return read;
        }
        // The first look can end the pause after a push, and the second one is the watch's own.
        for _ in 0..2 {
            if self.looks.is_zero() {
                break;
            }
            tokio::time::advance(self.looks).await;
            if let Some(read) = self.next().await {
                return read;
            }
        }
        Received::Quiet
    }

    async fn advance(&mut self, mut ms: u64) {
        // The app reads all the while, so the host hears its answers to the pings.
        const STEP: u64 = 10_000;
        self.settle().await;
        while ms > STEP {
            ms -= STEP;
            tokio::time::advance(std::time::Duration::from_millis(STEP)).await;
            self.settle().await;
            if let Some(app) = self.app.as_mut().filter(|_| !self.paused) {
                while let Some(read) = app.comes() {
                    let ends = matches!(read, Received::Closed(_));
                    app.read.push_back(read);
                    if ends {
                        break;
                    }
                }
            }
            self.settle().await;
        }
        tokio::time::advance(std::time::Duration::from_millis(ms)).await;
    }

    async fn emit(&mut self, emit: &Value) {
        self.settle().await;
        if let Some(file) = emit.get("file") {
            let path = file["path"].as_str().expect("a path");
            match file["text"].as_str() {
                Some(text) => super::played_folder::write(&self.folder, path, text),
                None => std::fs::remove_file(self.folder.join(path)).expect("removed"),
            }
            // A watch finds it when it looks.
            tokio::time::advance(super::workspace::LOOK_EVERY).await;
            return;
        }
        if let Some(note) = emit.get("note") {
            super::shared_memory_tests::agent_writes(self, note);
            // A watch finds it when it looks.
            tokio::time::advance(super::shared_memory::LOOK_EVERY).await;
            return;
        }
        if let Some(print) = emit.get("print") {
            let bytes = match print["base64"].as_str() {
                Some(data) => STANDARD.decode(data).expect("base64"),
                None => print["text"].as_str().expect("a text").as_bytes().to_vec(),
            };
            let id = print["terminal"].as_str().expect("a terminal");
            match self.shells().has(id) {
                true => self.shells().prints(id, &bytes),
                false => self.server.api.workbench().command_prints(id, &bytes),
            }
            return;
        }
        if let Some(exit) = emit.get("exit") {
            let code = exit["exitCode"].as_u64().expect("a code") as u32;
            let id = exit["terminal"].as_str().expect("a terminal");
            match self.shells().has(id) {
                true => self.shells().exits(id, code),
                false => self.server.api.workbench().command_exits(id, code),
            }
            return;
        }
        if let Some(ui) = emit.get("ui") {
            let session = emit["session"].as_str().expect("a session");
            super::ui_tests::asks(self, session, ui);
            // The tool's wait starts before the clock moves again.
            self.settle().await;
            return;
        }
        let session = &self.sessions[emit["session"].as_str().expect("a session")];
        if let Some(run) = emit.get("runs") {
            let said = session
                .runs_action(run["action"].as_str().expect("an action"), &run["args"])
                .await;
            assert_ne!(said["isError"], true, "{said}");
            return;
        }
        session.does(event(&emit["event"])).expect("stored");
    }

    async fn emit_delta(&mut self, emit: &Value) {
        self.settle().await;
        let text = |value: &Value| value.as_str().expect("a text").to_owned();
        let (session, delta) = (text(&emit["session"]), &emit["delta"]);
        let whole = self.texts.entry((session.clone(), text(&delta["id"]))).or_default();
        let kept = delta["offset"].as_u64().unwrap_or(0) as usize;
        let units: Vec<u16> = whole.encode_utf16().take(kept).collect();
        *whole = String::from_utf16(&units).expect("whole characters") + &text(&delta["text"]);
        let streamed = self.sessions[&session].streams(&text(&delta["id"]), delta["parent"].as_str(), whole);
        streamed.expect("streamed");
        // Text goes at a pace.
        self.settle().await;
        tokio::time::advance(std::time::Duration::from_millis(50)).await;
    }

    async fn pause(&mut self) {
        self.paused = true;
    }

    async fn resume(&mut self) {
        self.paused = false;
    }
}

/// Runs a test on a clock that moves only when the test moves it ([`Host::settle`]).
pub(super) fn on_a_still_clock(test: impl Future<Output = ()>) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .max_blocking_threads(1)
        .build()
        .expect("a runtime")
        .block_on(test);
}

/// Every scenario, with the folder it is in: a file at the top has none.
fn scenarios() -> Vec<(String, Scenario)> {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../nexus-protocol/conformance");
    let in_a_folder: BTreeMap<String, String> = NOT_PLAYED
        .iter()
        .flat_map(|name| {
            let scenarios = nexus_protocol::conformance::load_dir(&folder.join(name)).expect("the scenarios");
            scenarios
                .into_iter()
                .map(|scenario| (scenario.name, (*name).to_owned()))
        })
        .collect();
    let all = bundled().expect("the scenarios").into_iter();
    all.map(|scenario| (in_a_folder.get(&scenario.name).cloned().unwrap_or_default(), scenario))
        .collect()
}

// Each scenario has its own host, store and clock. Alternate them between two nextest processes
// so neither process gets all the scenarios from a slow folder. Both check the full skip list.
#[test]
fn the_host_plays_even_scenarios() {
    play_scenarios(0);
}

#[test]
fn the_host_plays_odd_scenarios() {
    play_scenarios(1);
}

fn play_scenarios(parity: usize) {
    let mut skipped: Vec<&str> = SKIPPED.iter().map(|(name, _)| *name).collect();
    let mut failures = Vec::new();
    let mut played = 0;
    for (index, (folder, mut scenario)) in scenarios().into_iter().enumerate() {
        if NOT_PLAYED.contains(&folder.as_str()) {
            continue;
        }
        if let Some(at) = skipped.iter().position(|name| *name == scenario.name) {
            skipped.remove(at);
            continue;
        }
        if index % 2 != parity {
            continue;
        }
        played += 1;
        scenario.steps = without_older(scenario.steps);
        on_a_still_clock(async {
            let mut host = Host::new(scenario.setup.token.as_deref().unwrap_or("the-token"));
            if scenario.name == "engine-settings" {
                // A cloud machine has none of these settings.
                host.signs_out();
                host.keeps_settings(nexus_desktop_core::policy::Policy::default);
            }
            if scenario.name == "engine-update" {
                host.signs_out();
                host.looks = super::engine_update::EVERY;
            }
            if scenario.name == "mcp-servers" {
                host.signs_out();
                host.keeps_servers();
            }
            if scenario.name == "video-request" {
                host.signs_out();
                Arc::get_mut(&mut host.server).expect("no client yet").provision = None;
            }
            if scenario.name == "own-worktrees" {
                host.signs_out();
            }
            if scenario.name == "schedules" {
                host.install_claude();
            }
            if let Err(error) = play(&scenario, &mut host).await {
                failures.push(error);
            }
        });
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(skipped.is_empty(), "no such scenarios: {skipped:?}");
    assert!(played > 0);
}
