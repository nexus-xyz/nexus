//! The shared `wb_*` commands (`nexus_workbench::api`) driven by name with JSON arguments, as a remote host will drive
//! them, against the stand-in `claude` (src/bin/fake-claude.rs). These tests pin the wire format: the argument names
//! the webview sends (contract.ts's `Commands`), the JSON it reads back, and the `wb:*` events' names and payloads.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_workbench::api::{AgentInfo, Answer, Api, COMMANDS, Machine, Push, Reply, Request};
use nexus_workbench::event::{
    AgentCapabilities, Delta, Project, SessionAgent, StoredEvent, TaskDetail, TaskStatus, Usage, WbEvent,
};
use nexus_workbench::process::Spawn;
use nexus_workbench::store::Store;
use nexus_workbench::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench};
use serde_json::{Value, json};

#[derive(Default)]
struct TestHost {
    emitted: Mutex<Vec<Emit>>,
    memory: PathBuf,
}

impl Host for TestHost {
    fn launch(&self, request: LaunchRequest) -> BoxFuture<'static, Result<Launch, String>> {
        let env: HashMap<String, String> = [("FAKE_CLAUDE_DIR".to_string(), self.memory.to_string_lossy().to_string())]
            .into_iter()
            .collect();
        Box::pin(async move {
            Ok(Launch {
                session_mcp: Default::default(),
                attribution: None,
                spawn: Spawn {
                    program: PathBuf::from(env!("CARGO_BIN_EXE_fake-claude")),
                    args: request.args,
                    env,
                    cwd: request.cwd,
                },
                nexus_session: Some("ns_1".into()),
                subscription_usage: None,
                local_run: None,
                local_provider: None,
                model: None,
            })
        })
    }

    fn ended(&self, _nexus_session: String, _end: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn price(&self, _model: &str, usage: &Usage) -> Option<f64> {
        Some(usage.output_tokens as f64 * 0.0001)
    }

    fn emit(&self, emit: Emit) {
        self.emitted.lock().unwrap_or_else(|p| p.into_inner()).push(emit);
    }
}

struct TestMachine {
    home: PathBuf,
    calls: std::sync::atomic::AtomicUsize,
    discoveries: std::sync::atomic::AtomicUsize,
    list_models: bool,
    /// The `PATH` of git, when a test stands in for GitHub.
    path: Mutex<Option<String>>,
}

impl Machine for TestMachine {
    fn tool_path(&self) -> String {
        let path = self.path.lock().unwrap_or_else(|p| p.into_inner()).clone();
        path.unwrap_or_else(|| std::env::var("PATH").unwrap_or_default())
    }

    fn home(&self) -> Result<PathBuf, String> {
        Ok(self.home.clone())
    }

    fn agent(&self, agent: SessionAgent) -> AgentInfo {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        AgentInfo {
            agent,
            path: (agent == SessionAgent::Claude).then(|| "/fake/nexus-claude".into()),
            version: (agent == SessionAgent::Claude).then(|| "2.1.287 (Claude Code)".into()),
            models: None,
            problem: None,
        }
    }

    fn subscriptions_allowed(&self) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn discover_models(
        &self,
        agent: &AgentInfo,
        _: &str,
    ) -> BoxFuture<'static, Result<Option<Vec<nexus_workbench::agent_models::Model>>, String>> {
        self.discoveries.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let models = self.list_models.then(|| one_model(agent.agent.as_str()));
        Box::pin(async move { Ok(models) })
    }
}

struct Setup {
    host: Arc<TestHost>,
    api: Api,
    machine: Arc<TestMachine>,
    repo: PathBuf,
    root: PathBuf,
}

pub(super) fn api_for(workbench: Workbench, home: PathBuf) -> Api {
    Api::new(
        workbench,
        Arc::new(TestMachine {
            home,
            calls: Default::default(),
            discoveries: Default::default(),
            list_models: false,
            path: Default::default(),
        }),
    )
}

fn setup(name: &str) -> Setup {
    setup_with_models(name, false)
}

fn setup_with_models(name: &str, list_models: bool) -> Setup {
    let root = std::env::temp_dir().join(format!("nexus-workbench-api-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let repo = root.join("repo");
    let memory = root.join("memory");
    let _ = std::fs::create_dir_all(&repo);
    let _ = std::fs::create_dir_all(&memory);
    let host = Arc::new(TestHost {
        memory,
        ..TestHost::default()
    });
    let store = Store::open(&root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let config = Config {
        scope: "gw|org".into(),
        shell: nexus_workbench::process::Shell::sh(),
        ..Config::default()
    };
    let workbench = Workbench::new(store, host.clone(), config).unwrap_or_else(|e| panic!("{e}"));
    let machine = Arc::new(TestMachine {
        home: root.join("home"),
        calls: Default::default(),
        discoveries: Default::default(),
        list_models,
        path: Default::default(),
    });
    Setup {
        host,
        api: Api::new(workbench, machine.clone()),
        machine,
        repo,
        root,
    }
}

#[tokio::test]
async fn concurrent_catalog_refreshes_share_discovery_and_leave_sessions_alone() {
    let s = setup_with_models("catalog-cache", true);
    let (a, b) = tokio::join!(s.api.agent_models(), s.api.agent_models());
    assert_eq!(a.expect("first catalog"), b.expect("shared catalog"));
    let overview = s.api.overview().await.expect("overview");
    assert!(overview.projects.is_empty() && overview.threads.is_empty());
    // All three reads refresh status for agents with discovery and share the successful model reads.
    let readable = SessionAgent::ALL
        .into_iter()
        .filter(|agent| nexus_workbench::harness::harness(*agent).reads_model_catalog())
        .collect::<Vec<_>>();
    assert_eq!(
        s.machine.calls.load(std::sync::atomic::Ordering::SeqCst),
        3 * readable.len()
    );
    assert_eq!(
        s.machine.discoveries.load(std::sync::atomic::Ordering::SeqCst),
        readable.into_iter().filter(|agent| agent.coding().is_some()).count()
    );
}

/// Codex's discovery ends at once; Antigravity's waits until `gate` opens, as a slow `agy models` does.
struct SlowDiscovery {
    gate: Arc<tokio::sync::Notify>,
}

fn one_model(id: &str) -> Vec<nexus_workbench::agent_models::Model> {
    vec![nexus_workbench::agent_models::Model {
        id: id.into(),
        name: id.into(),
        efforts: Vec::new(),
        synthetic_default: false,
        resolved_id: None,
        fast: false,
    }]
}

impl Machine for SlowDiscovery {
    fn tool_path(&self) -> String {
        String::new()
    }

    fn home(&self) -> Result<PathBuf, String> {
        Err("no home".into())
    }

    fn agent(&self, agent: SessionAgent) -> AgentInfo {
        AgentInfo {
            agent,
            path: None,
            version: None,
            models: None,
            problem: None,
        }
    }

    fn subscriptions_allowed(&self) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn discover_models(
        &self,
        agent: &AgentInfo,
        _path: &str,
    ) -> BoxFuture<'static, Result<Option<Vec<nexus_workbench::agent_models::Model>>, String>> {
        let (agent, gate) = (agent.agent, self.gate.clone());
        Box::pin(async move {
            Ok(match agent {
                SessionAgent::Codex => Some(one_model("gpt-9")),
                SessionAgent::Antigravity => {
                    gate.notified().await;
                    Some(one_model("gemini-9-pro"))
                }
                #[cfg(feature = "opencode")]
                SessionAgent::Opencode => Some(one_model("opencode-model")),
                #[cfg(feature = "grok")]
                SessionAgent::Grok => Some(one_model("grok-model")),
                #[cfg(feature = "copilot")]
                SessionAgent::Copilot => Some(one_model("copilot-model")),
                #[cfg(feature = "vibe")]
                SessionAgent::Vibe => Some(one_model("vibe-model")),
                #[cfg(feature = "muse")]
                SessionAgent::Muse => panic!("unavailable agent reached model discovery"),
                SessionAgent::Claude => Some(one_model("claude-model")),
                SessionAgent::Nexus | SessionAgent::Acp => None,
            })
        })
    }
}

fn models_of(agents: &[AgentInfo], agent: SessionAgent) -> Option<Vec<String>> {
    agents
        .iter()
        .find(|one| one.agent == agent)
        .and_then(|one| one.models.as_ref())
        .map(|models| models.iter().map(|model| model.id.clone()).collect())
}

#[tokio::test]
async fn slow_discovery_does_not_hold_back_fast_agents_models() {
    let s = setup("catalog-each");
    let gate = Arc::new(tokio::sync::Notify::new());
    let api = Api::new(
        s.api.workbench().clone(),
        Arc::new(SlowDiscovery { gate: gate.clone() }),
    );
    let mut lists: Vec<Vec<AgentInfo>> = Vec::new();
    // Antigravity's discovery ends only once Codex's models have been handed over: waiting for every agent first
    // would never end, and the timeout fails the test.
    let all = tokio::time::timeout(
        Duration::from_secs(10),
        api.agent_models_each(|agents| {
            if models_of(&agents, SessionAgent::Codex).is_some() {
                gate.notify_one();
            }
            lists.push(agents);
        }),
    )
    .await
    .expect("a slow discovery held back the others")
    .expect("catalog");
    let first = lists
        .iter()
        .find(|agents| models_of(agents, SessionAgent::Codex).is_some())
        .expect("Codex's models");
    assert_eq!(models_of(first, SessionAgent::Antigravity), None);
    // One list per agent's discovery, in the same order each time; the last is the whole catalog.
    assert_eq!(lists.len(), SessionAgent::ALL.len());
    assert_eq!(lists.last(), Some(&all));
    assert_eq!(
        models_of(&all, SessionAgent::Antigravity),
        Some(vec!["gemini-9-pro".to_string()])
    );
    assert_eq!(models_of(&all, SessionAgent::Codex), Some(vec!["gpt-9".to_string()]));
    #[cfg(feature = "copilot")]
    assert_eq!(
        models_of(&all, SessionAgent::Copilot),
        Some(vec!["copilot-model".to_string()])
    );
    for agent in SessionAgent::ALL.into_iter().filter(|agent| agent.as_str() == "muse") {
        let row = all
            .iter()
            .find(|info| info.agent == agent)
            .expect("unavailable agent row");
        assert!(
            row.path.is_none() && row.models.is_none() && row.problem.is_none(),
            "{row:?}"
        );
    }
    // The cache answers the next read with one list, and `agent_models` with the same catalog.
    let mut cached = 0;
    let again = api.agent_models_each(|_| cached += 1).await.expect("cached");
    assert_eq!((cached, &again), (1, &all));
    assert_eq!(api.agent_models().await.expect("cached"), all);
}

async fn call(api: &Api, name: &str, args: Value) -> Value {
    api.call(name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn keys(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .map(|o| o.keys().map(String::as_str).collect())
        .unwrap_or_default()
}

/// Waits (up to ten seconds) until the session's events, read through `wb_thread_events`, satisfy `done`.
async fn wait_for(api: &Api, thread_id: &str, done: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    for _ in 0..400 {
        let events = call(api, "wb_thread_events", json!({ "threadId": thread_id, "afterSeq": 0 })).await;
        let events = events.as_array().cloned().unwrap_or_default();
        if done(&events) {
            return events;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("timed out");
}

fn kinds(events: &[Value]) -> Vec<&str> {
    events.iter().filter_map(|e| e["event"]["kind"].as_str()).collect()
}

fn turn_ends(events: &[Value]) -> Vec<&str> {
    events
        .iter()
        .filter(|e| e["event"]["kind"] == "turnEnd")
        .filter_map(|e| e["event"]["status"].as_str())
        .collect()
}

#[tokio::test]
async fn file_attachments_reach_the_sessions_computer_through_both_commands() {
    let s = setup("files");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let created = call(
        &s.api,
        "wb_thread_create_files",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "Read this", "images": [], "worktree": null,
            "files": [{ "name": "notes.bin", "data": "AP8q" }]
        }),
    )
    .await;
    let id = created["id"].as_str().unwrap_or_default();
    wait_for(&s.api, id, |events| turn_ends(events).len() == 1).await;
    call(
        &s.api,
        "wb_send_files",
        json!({ "threadId": id, "text": "Read this too", "images": [],
        "files": [{ "name": "notes.txt", "data": "aGk=" }] }),
    )
    .await;
    let events = wait_for(&s.api, id, |events| turn_ends(events).len() == 2).await;
    let users: Vec<_> = events.iter().filter(|event| event["event"]["kind"] == "user").collect();
    assert_eq!(users.len(), 2);
    assert!(
        users[0]["event"]["text"]
            .as_str()
            .unwrap_or_default()
            .contains("notes.bin")
    );
    assert!(
        users[1]["event"]["text"]
            .as_str()
            .unwrap_or_default()
            .contains("notes.txt")
    );
    // Both messages' files sit in the session's own folder, one folder a message.
    let root = s.root.join("home/.nexus/attachments");
    let session = root.join(id);
    let mut contents = Vec::new();
    for folder in std::fs::read_dir(&session).unwrap_or_else(|e| panic!("{e}")).flatten() {
        for file in std::fs::read_dir(folder.path())
            .unwrap_or_else(|e| panic!("{e}"))
            .flatten()
        {
            contents.push(std::fs::read(file.path()).unwrap_or_default());
        }
    }
    contents.sort();
    assert_eq!(contents, [vec![0, 255, 42], b"hi".to_vec()]);
    assert_eq!(std::fs::read_dir(&root).map(Iterator::count).unwrap_or_default(), 1);
    // Deleting the session deletes its files.
    call(&s.api, "wb_thread_delete", json!({ "threadId": id })).await;
    assert!(!session.exists());
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// A file sent in pieces through the shared commands lands in the session's folder, whole, and a cancelled one leaves nothing.
#[tokio::test]
async fn a_file_sent_in_pieces_is_saved_whole_and_a_cancelled_one_leaves_nothing() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let s = setup("pieces");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let whole: Vec<u8> = (0..9_000u32).map(|n| (n % 253) as u8).collect();
    // The pieces are for the session the creation request makes, so only its first message takes them.
    let request = uuid::Uuid::new_v4().to_string();
    let thread = nexus_workbench::creation_thread_id(&request).unwrap_or_default();
    let piece = |id: &str, from: usize, to: usize| json!({ "uploadId": id, "size": whole.len(), "offset": from, "data": STANDARD.encode(&whole[from..to]), "threadId": thread });
    let first = call(&s.api, "wb_attachment_chunk", piece("u1", 0, 4_000)).await;
    assert_eq!(first, json!({ "received": 4_000, "done": false }));
    call(&s.api, "wb_attachment_chunk", piece("u1", 4_000, 8_000)).await;
    let last = call(&s.api, "wb_attachment_chunk", piece("u1", 8_000, 9_000)).await;
    assert_eq!(last, json!({ "received": 9_000, "done": true }));
    // Begun and cancelled: no file stays.
    call(&s.api, "wb_attachment_chunk", piece("u2", 0, 4_000)).await;
    call(
        &s.api,
        "wb_attachment_cancel",
        json!({ "uploadId": "u2", "threadId": thread }),
    )
    .await;
    let created = call(
        &s.api,
        "wb_thread_create_files",
        json!({
            "requestId": request, "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "Watch this", "images": [], "worktree": null,
            "files": [{ "name": "clip.bin", "upload": "u1" }]
        }),
    )
    .await;
    let id = created["id"].as_str().unwrap_or_default();
    wait_for(&s.api, id, |events| turn_ends(events).len() == 1).await;
    let root = s.root.join("home/.nexus/attachments");
    let saved: Vec<_> = std::fs::read_dir(root.join(id))
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|batch| std::fs::read_dir(batch.path()).into_iter().flatten().flatten())
        .collect();
    assert_eq!(saved.len(), 1);
    assert_eq!(std::fs::read(saved[0].path()).unwrap_or_default(), whole);
    let waiting: Vec<_> = std::fs::read_dir(root.join(".uploads"))
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    assert!(waiting.is_empty(), "{waiting:?}");
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// The file viewer and project search read the session's folder over the wire, and nothing outside it.
#[tokio::test]
async fn a_sessions_files_are_read_and_searched_inside_its_folder_only() {
    let s = setup("project-files");
    std::fs::create_dir_all(s.repo.join("src")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(s.repo.join("src/main.rs"), "fn main() {\n    println!(\"Hello\");\n}\n")
        .unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(s.root.join("outside.txt"), "hello from outside\n").unwrap_or_else(|e| panic!("{e}"));
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let created = call(
        &s.api,
        "wb_thread_create",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "hi", "images": [], "worktree": null,
        }),
    )
    .await;
    let id = created["id"].as_str().unwrap_or_default();
    wait_for(&s.api, id, |events| turn_ends(events).len() == 1).await;

    let file = call(&s.api, "wb_file_read", json!({ "threadId": id, "path": "src/main.rs" })).await;
    assert_eq!(
        file,
        json!({ "path": "src/main.rs", "text": "fn main() {\n    println!(\"Hello\");\n}\n", "binary": false,
                "truncated": false, "size": 37 })
    );
    let refused = s
        .api
        .call("wb_file_read", json!({ "threadId": id, "path": "../outside.txt" }))
        .await;
    assert!(refused.is_err());
    let preview = call(
        &s.api,
        "wb_file_preview",
        json!({ "threadId": id, "path": "../outside.txt" }),
    )
    .await;
    assert_eq!(preview["text"], "hello from outside\n");
    assert_eq!(preview["outsideProject"], true);
    assert_eq!(preview["status"], "ready");
    assert!(
        s.api
            .call(
                "wb_file_preview",
                json!({ "threadId": "missing", "path": "../outside.txt" })
            )
            .await
            .is_err()
    );

    std::fs::write(s.root.join("deck.pptx"), [0u8, 1, 2]).unwrap_or_else(|e| panic!("{e}"));
    let deck = json!({ "threadId": id, "path": "../deck.pptx", "offset": 0 });
    assert_eq!(
        call(&s.api, "wb_file_preview", deck.clone()).await["status"],
        "unsupported"
    );
    let mut copy = deck;
    copy["copy"] = json!(true);
    let copy = call(&s.api, "wb_file_preview", copy).await;
    assert_eq!(
        (&copy["status"], &copy["data"], &copy["offset"]),
        (&json!("ready"), &json!("AAEC"), &json!(0))
    );

    let found = call(&s.api, "wb_file_search", json!({ "threadId": id, "query": "hello" })).await;
    assert_eq!(
        found,
        json!({ "matches": [{ "path": "src/main.rs", "line": 2, "column": 15, "start": 1,
                              "text": "    println!(\"Hello\");" }], "truncated": false })
    );
    let exact = call(
        &s.api,
        "wb_file_search",
        json!({ "threadId": id, "query": "hello", "caseSensitive": true }),
    )
    .await;
    assert_eq!(exact["matches"], json!([]));
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

#[tokio::test]
async fn a_session_that_never_starts_leaves_no_attachments_folder() {
    let s = setup("files-failed");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let args = json!({
        "projectId": project["id"], "agent": "nope", "model": null, "permissionMode": "default",
        "effort": null, "via": "nexus", "text": "Read this", "images": [], "worktree": null,
        "files": [{ "name": "notes.txt", "data": "aGk=" }]
    });
    assert!(s.api.call("wb_thread_create_files", args.clone()).await.is_err());
    let mut custom = args.clone();
    custom["agent"] = json!("acp");
    let mut builtin_with_profile = args;
    builtin_with_profile["agent"] = json!("claude");
    builtin_with_profile["profileId"] = json!(nexus_workbench::acp_profile::ProfileId::generate().to_string());
    for request in [custom, builtin_with_profile] {
        let refused = s.api.call("wb_thread_create_files", request).await;
        assert_eq!(refused.err().as_deref(), Some(nexus_workbench::local_acp::LOCAL_ONLY));
    }
    let root = s.root.join("home/.nexus/attachments");
    assert_eq!(std::fs::read_dir(&root).map(Iterator::count).unwrap_or_default(), 0);
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// A mentioned session reaches the agent as a short block after the message (its title and last exchanges), on the
/// first message and on later ones, while the log and the title keep the message as typed.
#[tokio::test]
async fn mentioned_sessions_reach_the_agent_but_not_the_log() {
    let s = setup("mentions");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let create = |text: &str| {
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": text, "images": [], "worktree": null
        })
    };
    let first = call(&s.api, "wb_thread_create", create("Fix the login")).await;
    let first_id = first["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s.api, &first_id, |events| turn_ends(events).len() == 1).await;

    let typed = format!("recall Go on from [Fix the login](session:{first_id}) and [Gone](session:t_gone)");
    let second = call(&s.api, "wb_thread_create", create(&typed)).await;
    assert_eq!(second["title"], "recall Go on from Fix the login and Gone");
    let id = second["id"].as_str().unwrap_or_default().to_string();
    let events = wait_for(&s.api, &id, |events| turn_ends(events).len() == 1).await;
    let heard = |events: &[Value]| {
        events
            .iter()
            .filter(|e| e["event"]["kind"] == "text")
            .filter_map(|e| e["event"]["text"].as_str())
            .find(|text| text.contains("Heard:"))
            .unwrap_or_default()
            .to_string()
    };
    let users = |events: &[Value]| {
        events
            .iter()
            .filter(|e| e["event"]["kind"] == "user")
            .filter_map(|e| e["event"]["text"].as_str().map(String::from))
            .collect::<Vec<_>>()
    };
    let said = heard(&events);
    assert!(said.contains(&format!("{typed}\n\n<mentions>\n")), "{said}");
    assert!(
        said.contains(&format!(
            "<session id=\"{first_id}\" where=\"local\">\nTitle: Fix the login\n"
        )),
        "{said}"
    );
    assert!(said.contains("Person: Fix the login\nAgent: "), "{said}");
    assert!(
        said.contains(
            "<session id=\"t_gone\" unavailable=\"true\">\nTitle (as the message links it): Gone\n</session>"
        ),
        "{said}"
    );
    assert_eq!(users(&events), std::slice::from_ref(&typed));

    let again = format!("recall And [it](session:{first_id}) again");
    call(
        &s.api,
        "wb_send",
        json!({ "threadId": id, "text": again, "images": [] }),
    )
    .await;
    let events = wait_for(&s.api, &id, |events| turn_ends(events).len() == 2).await;
    assert_eq!(users(&events), [typed, again]);
    // A message to a session that exists says whether its agent can message the mentioned one.
    let reach = format!("<session id=\"{first_id}\" where=\"local\" reach=\"");
    assert!(
        events.iter().any(|e| e["event"]["text"]
            .as_str()
            .is_some_and(|t| t.contains("Heard: recall And") && t.contains(&reach))),
        "{events:?}"
    );
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// A start that asks for fast mode gets it where its agent and payer allow it (`driver::fast_allowed`): Claude Code on
/// any payer, Codex only on the person's plan. A start that does not ask starts without it.
#[tokio::test]
async fn a_start_asks_for_fast_mode_where_its_payer_allows_it() {
    let s = setup("start-fast");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let create = |agent: &str, fast: Value| {
        json!({
            "projectId": project["id"], "agent": agent, "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "Hello", "images": [], "worktree": null, "fast": fast
        })
    };
    for (agent, fast, started) in [
        ("claude", json!(true), true),
        ("claude", Value::Null, false),
        ("codex", json!(true), false),
    ] {
        let created = call(&s.api, "wb_thread_create", create(agent, fast.clone())).await;
        assert_eq!(created["fast"] == true, started, "{agent} {fast}");
    }
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// A send whose answer was lost comes again with the same `messageId`: the agent is told once, and both answers name
/// the id, so the sender knows this host keeps them.
#[tokio::test]
async fn a_message_sent_again_with_its_id_reaches_the_agent_once() {
    let s = setup("send-once");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let created = call(
        &s.api,
        "wb_thread_create",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "Hello", "images": [], "worktree": null
        }),
    )
    .await;
    let id = created["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s.api, &id, |events| turn_ends(events).len() == 1).await;

    let send = json!({ "threadId": id, "text": "Go on", "images": [], "messageId": "m_1" });
    let first = call(&s.api, "wb_send", send.clone()).await;
    let again = call(&s.api, "wb_send", send).await;
    assert_eq!(
        (&first["messageId"], &again["messageId"]),
        (&json!("m_1"), &json!("m_1"))
    );
    let events = wait_for(&s.api, &id, |events| turn_ends(events).len() == 2).await;
    let users: Vec<_> = events
        .iter()
        .filter(|e| e["event"]["kind"] == "user")
        .filter_map(|e| e["event"]["text"].as_str())
        .collect();
    assert_eq!(users, ["Hello", "Go on"]);
    // A send without an id answers as before.
    let plain = call(
        &s.api,
        "wb_send",
        json!({ "threadId": id, "text": "More", "images": [] }),
    )
    .await;
    assert!(plain.is_null(), "{plain}");
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// The first action of a new session is told with the time of each part of its start, and only once.
#[tokio::test]
async fn a_new_sessions_first_action_is_told_with_its_start_times() {
    let s = setup("start-times");
    let asked_after = std::time::Instant::now();
    let told = Arc::new(Mutex::new(Vec::new()));
    let heard = told.clone();
    s.api.workbench().set_first_action(Arc::new(move |thread: &str, times| {
        heard
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((thread.to_string(), times));
    }));
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let created = call(
        &s.api,
        "wb_thread_create",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "Hello", "images": [], "worktree": null
        }),
    )
    .await;
    let id = created["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s.api, &id, |events| turn_ends(events).len() == 1).await;
    call(
        &s.api,
        "wb_send",
        json!({ "threadId": id, "text": "Go on", "images": [] }),
    )
    .await;
    wait_for(&s.api, &id, |events| turn_ends(events).len() == 2).await;

    let told = told.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let [(thread, Some(times))] = told.as_slice() else {
        panic!("one first action with its times: {told:?}");
    };
    assert_eq!(thread, &id);
    let ready = times.agent_ready.expect("the agent said that it is ready");
    let whole = times.prepared + ready + times.first_action;
    assert!(
        times.asked >= asked_after && times.asked + whole <= std::time::Instant::now(),
        "{times:?}"
    );
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// Nexus and an app that tell the agent the same news use one key, and the agent hears it once.
#[tokio::test]
async fn a_queued_message_and_an_apps_message_with_one_key_are_one() {
    let s = setup("queue-once");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let created = call(
        &s.api,
        "wb_thread_create",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "Hello", "images": [], "worktree": null
        }),
    )
    .await;
    let id = created["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s.api, &id, |events| turn_ends(events).len() == 1).await;
    let wb = s.api.workbench();
    let since = nexus_workbench::now_ms();
    let app = |text: &str, key: &str| {
        serde_json::from_value(json!({ "session": id, "text": text, "idempotencyKey": key })).expect("args")
    };

    wb.queue_once(&id, "From Nexus", "one\nkey").await.expect("queued");
    s.api
        .send_session_message(&app("From the app", "one\nkey"))
        .await
        .expect("answered");
    s.api
        .send_session_message(&app("The app first", "another"))
        .await
        .expect("sent");
    wb.queue_once(&id, "Nexus second", "another").await.expect("answered");

    let wrote = wb.person_wrote_since(&id, since).expect("read");
    assert_eq!(wrote, ["From Nexus", "The app first"]);
    wb.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// Create, approve, send, interrupt and the session's events, all through `Api::call`.
#[tokio::test]
async fn drives_a_session_through_the_shared_commands() {
    let s = setup("session");
    // Word by word: the fake agent's one-line answer streams as it comes.
    s.api
        .workbench()
        .set_reply_streaming(nexus_workbench::reply_stream::ReplyStreaming::Word);
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    assert_eq!(keys(&project), ["id", "name", "path", "branch", "addedAt"]);
    let project_id = project["id"].as_str().unwrap_or_default().to_string();

    let created = call(
        &s.api,
        "wb_thread_create",
        json!({
            "projectId": project_id, "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "use a tool", "images": [], "worktree": null,
        }),
    )
    .await;
    // ThreadSummary, as contract.ts reads it (`pending` only when something is pending, `pinned` only when pinned,
    // `orchestration` only when on: this computer's switch is on by default).
    assert_eq!(
        keys(&created),
        [
            "id",
            "projectId",
            "title",
            "agent",
            "model",
            "permissionMode",
            "effort",
            "via",
            "account",
            "status",
            "costUsd",
            "nexusSessions",
            "contextTokens",
            "contextWindow",
            "createdAt",
            "updatedAt",
            "listedAt",
            "actedAt",
            "archived",
            "worktree",
            "orchestration",
        ]
    );
    assert_eq!(
        (&created["agent"], &created["permissionMode"], &created["via"]),
        (&json!("claude"), &json!("default"), &json!("nexus"))
    );
    let id = created["id"].as_str().unwrap_or_default().to_string();

    // The approval, then the person's answer.
    let events = wait_for(&s.api, &id, |e| kinds(e).contains(&"approval")).await;
    let approval = events
        .iter()
        .find(|e| e["event"]["kind"] == "approval")
        .cloned()
        .unwrap_or_default();
    assert_eq!(keys(&approval), ["threadId", "seq", "at", "event"]);
    assert_eq!(
        keys(&approval["event"]),
        [
            "kind",
            "requestId",
            "toolUseId",
            "tool",
            "input",
            "description",
            "suggestions"
        ]
    );
    let answered = call(
        &s.api,
        "wb_approve",
        json!({
            "threadId": id, "requestId": approval["event"]["requestId"], "decision": "allow",
            "message": null, "suggestion": null, "answers": null,
        }),
    )
    .await;
    assert_eq!(answered, Value::Null);
    let events = wait_for(&s.api, &id, |e| turn_ends(e).len() == 1).await;
    assert_eq!(turn_ends(&events), ["completed"]);
    assert!(kinds(&events).contains(&"approvalResolved"));

    // A message that works until interrupted.
    let sent = call(
        &s.api,
        "wb_send",
        json!({ "threadId": id, "text": "slow work", "images": [] }),
    )
    .await;
    assert_eq!(sent, Value::Null);
    let last = events.last().and_then(|e| e["seq"].as_i64()).unwrap_or_default();
    wait_for(&s.api, &id, |e| {
        e.iter()
            .any(|e| e["seq"].as_i64() > Some(last) && e["event"]["kind"] == "text")
    })
    .await;
    assert_eq!(
        call(&s.api, "wb_interrupt", json!({ "threadId": id })).await,
        Value::Null
    );
    let events = wait_for(&s.api, &id, |e| turn_ends(e).len() == 2).await;
    assert_eq!(turn_ends(&events), ["completed", "interrupted"]);

    // `afterSeq` gives only what came after.
    let later = call(&s.api, "wb_thread_events", json!({ "threadId": id, "afterSeq": last })).await;
    let later = later.as_array().cloned().unwrap_or_default();
    let seqs: Vec<i64> = later.iter().filter_map(|e| e["seq"].as_i64()).collect();
    assert_eq!(seqs.first(), Some(&(last + 1)));
    assert!(seqs.windows(2).all(|w| w[1] == w[0] + 1), "{seqs:?}");

    // What was pushed live is what the log gives back: same names, same payloads.
    let pushed: Vec<Value> = s
        .host
        .emitted
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .map(|emit| serde_json::to_value(Push::new(emit)).unwrap_or_default())
        .collect();
    let stored: Vec<&Value> = pushed
        .iter()
        .filter(|p| p["event"] == "wb:event")
        .map(|p| &p["payload"])
        .collect();
    for event in &events {
        assert!(stored.contains(&event), "not pushed: {event}");
    }
    assert!(
        pushed
            .iter()
            .any(|p| p["event"] == "wb:thread" && p["payload"]["id"] == json!(id))
    );
    assert!(
        pushed
            .iter()
            .any(|p| p["event"] == "wb:delta" && p["payload"]["threadId"] == json!(id))
    );
    assert!(
        pushed
            .iter()
            .any(|p| p["event"] == "wb:projects" && p["payload"].is_array())
    );

    // `restart: true` ends the agent and says so in the log.
    assert_eq!(
        call(&s.api, "wb_stop", json!({ "threadId": id, "restart": true })).await,
        Value::Null
    );
    wait_for(&s.api, &id, |events| {
        events
            .iter()
            .any(|e| e.to_string().contains(nexus_workbench::RESTARTED))
    })
    .await;
    assert_eq!(call(&s.api, "wb_stop", json!({ "threadId": id })).await, Value::Null);
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn overview_answers_as_the_code_page_reads_it() {
    let s = setup("overview");
    let overview = call(&s.api, "wb_overview", json!({})).await;
    let agents = [
        json!({ "agent": "claude", "path": "/fake/nexus-claude", "version": "2.1.287 (Claude Code)" }),
        json!({ "agent": "codex", "path": null, "version": null }),
        json!({ "agent": "nexus", "path": null, "version": null }),
        json!({ "agent": "antigravity", "path": null, "version": null }),
        #[cfg(feature = "opencode")]
        json!({ "agent": "opencode", "path": null, "version": null }),
        #[cfg(feature = "grok")]
        json!({ "agent": "grok", "path": null, "version": null }),
        #[cfg(feature = "copilot")]
        json!({ "agent": "copilot", "path": null, "version": null }),
        #[cfg(feature = "vibe")]
        json!({ "agent": "vibe", "path": null, "version": null }),
        #[cfg(feature = "muse")]
        json!({ "agent": "muse", "path": null, "version": null }),
    ];
    assert_eq!(
        overview,
        json!({
            "projects": [],
            "threads": [],
            "agents": agents,
            "persistent": true,
            "agentSubscriptions": true,
            "executionIdentities": [],
            "features": ["orchestration", "session-commands", "session-connection", "code-skills", "code-skills-mcp", "orchestration-controls", "session-start-choice", "session-start-place", "project-clone", "project-dirs", "folder-setup-run", "diff-sources", "commit-files", "project-files", "file-previews", "file-preview-pieces", "file-write", "inline-media", "project-pin-archive", "side-chats", "side-chats-read-only", "move-to-worktree", "send-once"],
            // The fixture's Sandbox switch is off, and no agy has run.
            "runFacts": { "sandbox": false, "autoOffered": null },
        })
    );
    // No arguments at all reads as `{}`.
    let default = call(&s.api, "wb_project_default", Value::Null).await;
    assert_eq!(default["name"], "nexus");
    assert!(s.root.join("home/nexus").is_dir());
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The outside tools list the sessions often, so the short answer starts no agent. It says the same as the whole one.
#[tokio::test]
async fn the_overview_of_the_sessions_only_starts_no_agent() {
    let s = setup("overview-sessions");
    call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let short = call(&s.api, "wb_overview", json!({ "sessionsOnly": true })).await;
    assert_eq!(s.machine.calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    let whole = call(&s.api, "wb_overview", json!({})).await;
    let mut said = keys(&short);
    said.sort_unstable();
    assert_eq!(said, ["projects", "runFacts", "threads"]);
    assert_eq!(short["projects"].as_array().map(Vec::len), Some(1));
    for key in keys(&short) {
        assert_eq!(short[key], whole[key], "{key}");
    }
    let _ = std::fs::remove_dir_all(&s.root);
}

#[test]
fn pushes_name_each_event_and_carry_its_payload() {
    let event = Emit::Event(StoredEvent {
        thread_id: "t1".into(),
        seq: 3,
        at: 1700,
        event: WbEvent::notice("Hi"),
    });
    assert_eq!(
        serde_json::to_value(Push::new(&event)).unwrap_or_default(),
        json!({ "event": "wb:event", "payload": { "threadId": "t1", "seq": 3, "at": 1700, "event": { "kind": "notice", "text": "Hi" } } })
    );
    let delta = Emit::Delta(Delta {
        thread_id: "t1".into(),
        id: "m1".into(),
        text: "Hel".into(),
        parent: None,
        offset: None,
    });
    assert_eq!(
        serde_json::to_value(Push::new(&delta)).unwrap_or_default(),
        json!({ "event": "wb:delta", "payload": { "threadId": "t1", "id": "m1", "text": "Hel", "parent": null } })
    );
    let projects = Emit::Projects(vec![Project {
        id: "p1".into(),
        name: "repo".into(),
        path: "/r".into(),
        branch: None,
        remotes: vec![],
        host: Default::default(),
        added_at: 5,
        orchestration: false,
        pinned: false,
        archived: false,
    }]);
    assert_eq!(
        serde_json::to_value(Push::new(&projects)).unwrap_or_default(),
        json!({ "event": "wb:projects", "payload": [{ "id": "p1", "name": "repo", "path": "/r", "branch": null, "addedAt": 5 }] })
    );
    // An emit alone is its payload: what a push carries under `Emit::name`.
    assert_eq!(
        serde_json::to_value(&delta).unwrap_or_default(),
        json!({ "threadId": "t1", "id": "m1", "text": "Hel", "parent": null })
    );
}

#[tokio::test]
async fn requests_and_replies_keep_their_shape() {
    let s = setup("request");
    let request: Request =
        serde_json::from_value(json!({ "id": 7, "call": "wb_search", "args": { "query": "anything" } }))
            .unwrap_or_else(|e| panic!("{e}"));
    let reply = s.api.answer(request).await;
    assert_eq!(
        serde_json::to_value(&reply).unwrap_or_default(),
        json!({ "id": 7, "ok": [] })
    );

    let unknown: Request =
        serde_json::from_value(json!({ "id": 8, "call": "wb_pick_folder" })).unwrap_or_else(|e| panic!("{e}"));
    let reply = s.api.answer(unknown).await;
    assert_eq!(
        serde_json::to_value(&reply).unwrap_or_default(),
        json!({ "id": 8, "error": "Unknown command wb_pick_folder." })
    );
    let back: Reply = serde_json::from_value(json!({ "id": 9, "ok": null })).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.answer, Answer::Ok(Value::Null));

    // Arguments are read by the webview's (camelCase) names.
    let wrong = s
        .api
        .call("wb_send", json!({ "thread_id": "t", "text": "x", "images": [] }))
        .await;
    assert_eq!(
        wrong,
        Err("Invalid arguments for wb_send: missing field `threadId`.".into())
    );
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A file of this crate's folder: a source, or `contract.ts`, the wire contract.
fn read(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The `Commands` of contract.ts, by name.
fn contract_commands() -> Vec<String> {
    let text = read("contract.ts");
    let start = text
        .find("export interface Commands {")
        .unwrap_or_else(|| panic!("no Commands in contract.ts"));
    let body = &text[start..];
    let body = &body[..body.find("\n}").unwrap_or(body.len())];
    body.lines()
        .filter_map(|line| line.trim().strip_prefix("wb_").map(|rest| (line, rest)))
        .filter_map(|(_, rest)| rest.split_once(':').map(|(name, _)| format!("wb_{name}")))
        .collect()
}

/// What the app answers itself: a window on this computer (pickers, editors, notifications) or the app's own
/// settings and keychain. A host answers them "Unknown command" until it gets its own.
const APP_ONLY: &[&str] = &[
    "wb_pull_watch",
    "wb_pull_watches",
    "wb_pull_watch_send",
    "wb_pull_watch_auto",
    "wb_pull_watch_agent_off",
    "wb_pull_page",
    "wb_pull_reply",
    "wb_pull_resolve",
    "wb_pull_merge",
    "wb_pull_auto_off",
    "wb_secret_requests",
    "wb_secret_answer",
    "wb_browser",
    "wb_browser_requests",
    "wb_browser_decline",
    "wb_preview_probe",
    "wb_nexus_install",
    "wb_pick_folder",
    "wb_editors",
    "wb_open_in",
    "wb_open_file",
    "wb_open_output",
    "wb_notifications",
    "wb_notifications_set",
    "wb_hooks",
    "wb_hooks_set",
    "wb_path_notifications",
    "wb_path_notifications_set",
    "wb_viewing",
    "wb_mcp_servers",
    "wb_mcp_servers_set",
    "wb_plans",
    "wb_account_add",
    "wb_account_remove",
    "wb_account_use",
    "wb_rotation",
    "wb_rotation_set",
    "wb_worktree_roots",
    "wb_worktree_roots_set",
    "wb_worktree_cleanup_settings",
    "wb_worktree_cleanup_set",
    "wb_worktree_cleanup_run",
    "wb_branch_prefix_set",
    "wb_draft_write",
];

#[test]
fn every_contract_command_is_shared_or_named_as_the_apps() {
    let contract = contract_commands();
    assert!(contract.len() > 40, "{contract:?}");
    for name in &contract {
        assert!(
            COMMANDS.contains(&name.as_str()) != APP_ONLY.contains(&name.as_str()),
            "{name}: shared or the app's, not both or neither"
        );
    }
    for name in COMMANDS.iter().chain(APP_ONLY) {
        assert!(contract.iter().any(|c| c == name), "{name} is not in contract.ts");
    }
}

/// contract.ts without its comments.
fn contract_types() -> String {
    let mut text = read("contract.ts");
    while let Some(start) = text.find("/*") {
        let end = text[start..].find("*/").map_or(text.len(), |end| start + end + 2);
        text.replace_range(start..end, "");
    }
    text
}

/// The names of the fields a TypeScript object type's body declares, at its top level.
fn field_names(body: &str) -> BTreeSet<String> {
    body.split([';', '\n'])
        .filter_map(|part| part.split_once(':'))
        .map(|(name, _)| name.trim().trim_end_matches('?'))
        .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$'))
        .map(String::from)
        .collect()
}

/// The fields of `WbEvent`'s member of this kind.
fn member_fields(types: &str, kind: &str) -> BTreeSet<String> {
    let events = &types[types.find("export type WbEvent =").expect("no WbEvent in contract.ts")..];
    let at = events
        .find(&format!("kind: \"{kind}\";"))
        .unwrap_or_else(|| panic!("no {kind} in WbEvent"));
    let open = events[..at].rfind('{').expect("a member opens with {");
    let mut depth = 0;
    let close = events[open..]
        .char_indices()
        .find_map(|(i, c)| {
            depth += match c {
                '{' => 1,
                '}' => -1,
                _ => 0,
            };
            (depth == 0).then_some(open + i)
        })
        .expect("a member closes with }");
    field_names(&events[open + 1..close])
}

/// The fields a JSON object has.
fn json_fields(value: &Value) -> BTreeSet<String> {
    value.as_object().expect("an object").keys().cloned().collect()
}

/// Snapshot and logical-message fields use the same camelCase/null wire contract as TypeScript.
#[test]
fn stream_snapshot_fields_match_the_contract() {
    use nexus_workbench::stream_snapshot::{Message, Snapshot};

    let types = contract_types();
    let mut snapshot = Snapshot {
        thread_id: "side".into(),
        summary: serde_json::from_value(json!({
            "id": "side", "projectId": "project", "title": "Side", "agent": "claude",
            "model": null, "permissionMode": "default", "via": "nexus", "status": "idle",
            "costUsd": 0.0, "nexusSessions": [], "createdAt": 100, "updatedAt": 100,
            "archived": false, "sideChat": true, "sourceThreadId": "parent"
        }))
        .expect("valid snapshot contract summary"),
        incarnation: Some("opaque-run".into()),
        revision: 0,
        through_seq: 0,
        events: vec![],
        more: false,
        messages: vec![Message {
            id: "main".into(),
            parent: None,
            text: "partial".into(),
        }],
    };
    let value = serde_json::to_value(&snapshot).expect("snapshot contract serializes");
    for (name, object) in [
        ("ThreadStreamSnapshot", &value),
        ("ThreadStreamMessage", &value["messages"][0]),
    ] {
        let start = types
            .find(&format!("export interface {name} {{"))
            .expect("snapshot interface");
        let body = &types[start..];
        let body = &body[body.find('{').expect("interface opens") + 1..body.find("\n}").expect("interface closes")];
        assert_eq!(json_fields(object), field_names(body), "{name}");
    }
    assert_eq!(value["incarnation"], "opaque-run");
    assert!(value["messages"][0]["parent"].is_null());
    snapshot.messages[0].parent = Some("child-call".into());
    let value = serde_json::to_value(&snapshot).expect("live child snapshot serializes");
    assert_eq!(value["incarnation"], "opaque-run");
    assert_eq!(value["messages"][0]["parent"], "child-call");
    snapshot.incarnation = None;
    snapshot.messages.clear();
    let value = serde_json::to_value(&snapshot).expect("inactive snapshot serializes");
    assert!(value["incarnation"].is_null());
    assert_eq!(value["messages"], json!([]));
}

/// Every event kind the core writes is a member of contract.ts's `WbEvent`, and the other way round.
#[test]
fn every_event_kind_is_in_the_contract() {
    // The events live in the plain-data crate; workbench re-exports them (`src/event.rs`).
    let source = read("../nexus-session-types/src/event.rs");
    let start = source.find("pub enum WbEvent {").expect("no WbEvent in event.rs");
    let body = &source[start..];
    let body = &body[..body.find("\n}").expect("WbEvent ends")];
    let core: BTreeSet<String> = body
        .lines()
        .filter_map(|line| line.strip_prefix("    "))
        .filter(|line| line.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|line| {
            let name: String = line.chars().take_while(char::is_ascii_alphanumeric).collect();
            name[..1].to_lowercase() + &name[1..]
        })
        .collect();
    let types = contract_types();
    let events = &types[types.find("export type WbEvent =").expect("no WbEvent in contract.ts")..];
    let end = events[1..].find("\nexport ").map_or(events.len(), |end| end + 1);
    let contract: BTreeSet<String> = events[..end]
        .split("kind: \"")
        .skip(1)
        .filter_map(|rest| rest.split_once('"').map(|(kind, _)| kind.to_string()))
        .collect();
    assert!(core.len() > 20, "{core:?}");
    assert_eq!(core, contract);
}

/// The fields the agent tree added to events (`parent`, the task's `detail`) are the ones contract.ts declares.
#[test]
fn every_agent_tree_field_is_in_the_contract() {
    let types = contract_types();
    let detail = TaskDetail {
        parent_task_id: Some("a1".into()),
        depth: Some(2),
        model: Some("m".into()),
        name: Some("Ada".into()),
        activity: Some("Reading".into()),
        backgrounded: Some(true),
        run_id: Some("run1".into()),
        progress: Some(true),
        reason: Some("process_ended".into()),
    };
    let start = types
        .find("export interface TaskDetail {")
        .expect("no TaskDetail in contract.ts");
    let body = &types[start..];
    let body = &body[body.find('{').unwrap_or(0) + 1..body.find("\n}").unwrap_or(body.len())];
    let detail_json = serde_json::to_value(&detail).expect("a detail serializes");
    assert_eq!(json_fields(&detail_json), field_names(body), "TaskDetail");
    let parent = Some("t1".to_string());
    for event in [
        WbEvent::ToolResult {
            images: vec![nexus_workbench::event::Image {
                media_type: "image/png".into(),
                data: "aGk=".into(),
                name: None,
            }],
            id: "t2".into(),
            output: String::new(),
            is_error: false,
            truncated: false,
            parent: parent.clone(),
        },
        WbEvent::Approval {
            request_id: "r".into(),
            tool_use_id: None,
            tool: "Bash".into(),
            input: json!({}),
            description: None,
            suggestions: vec![],
            parent: parent.clone(),
            feature: Some("secret-vault".into()),
        },
        WbEvent::Usage {
            model: "m".into(),
            input_tokens: 0,
            output_tokens: 0,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            cache_writes: None,
            cost_usd: 0.0,
            parent: parent.clone(),
        },
        WbEvent::Task {
            task_id: "a2".into(),
            tool_use_id: None,
            task_type: None,
            agent_type: None,
            status: TaskStatus::Running,
            description: String::new(),
            tool_count: None,
            total_tokens: None,
            duration_ms: None,
            detail: Some(Box::new(detail.clone())),
        },
    ] {
        let value = serde_json::to_value(&event).expect("an event serializes");
        let kind = value["kind"].as_str().expect("a kind").to_string();
        assert_eq!(json_fields(&value), member_fields(&types, &kind), "{kind}");
    }
    // What the running agent accepts, on the session's summary.
    let interface = |name: &str| {
        let start = types
            .find(&format!("export interface {name} {{"))
            .unwrap_or_else(|| panic!("no {name} in contract.ts"));
        let body = &types[start..];
        field_names(&body[body.find('{').unwrap_or(0) + 1..body.find("\n}").unwrap_or(body.len())])
    };
    let capabilities = AgentCapabilities {
        connection: Some(Box::default()),
        commands: Some(vec!["compact".into()]),
        compact: true,
        version: Some("2.1.292".into()),
        stop: vec!["agent".into()],
        background: vec!["shell".into()],
        output: vec!["shell".into()],
        message: vec!["agent".into()],
        interrupt_spares_agents: true,
    };
    let capabilities = serde_json::to_value(&capabilities).expect("capabilities serialize");
    assert_eq!(
        json_fields(&capabilities),
        interface("AgentCapabilities"),
        "AgentCapabilities"
    );
    assert!(
        interface("ThreadSummary").contains("capabilities"),
        "ThreadSummary.capabilities"
    );
    assert!(
        interface("ThreadSummary").contains("startedMode"),
        "ThreadSummary.startedMode"
    );
    assert!(
        interface("ThreadSummary").contains("atDepthLimit"),
        "ThreadSummary.atDepthLimit"
    );
}

/// Each shared command takes the arguments contract.ts gives it: a call with them fails, if at all, for what it asked
/// (no such session), never on the arguments.
#[tokio::test]
async fn every_shared_command_takes_the_contracts_arguments() {
    let s = setup("arguments");
    let t = json!("no-such-session");
    let p = json!("no-such-project");
    let calls = [
        ("wb_computer_list", json!({})),
        ("wb_computer_remove_from_list", json!({ "computerId": "computer" })),
        ("wb_computer_info", json!({})),
        ("wb_computer_name_set", json!({ "name": "Test computer" })),
        (
            "wb_computer_join_begin",
            json!({ "link": "nexus://connect#invite=example" }),
        ),
        ("wb_computer_join_poll", json!({ "inviteId": "invite" })),
        ("wb_computer_join_allow", json!({ "inviteId": "invite" })),
        (
            "wb_computer_request",
            json!({ "computerId": "computer", "requestId": "request", "operation": { "kind": "describeProjects" } }),
        ),
        (
            "wb_computer_request_get",
            json!({ "computerId": "computer", "requestId": "request" }),
        ),
        ("wb_local_history", json!({ "limit": 10 })),
        ("wb_synced_thread_page", json!({ "threadId": t, "limit": 10 })),
        (
            "wb_synced_command",
            json!({ "threadId": t, "requestId": "request", "action": { "kind": "stop" } }),
        ),
        (
            "wb_synced_command_get",
            json!({ "threadId": t, "requestId": "request" }),
        ),
        ("wb_phone_invitation_begin", json!({})),
        ("wb_phone_invitation_poll", json!({ "inviteId": "invite" })),
        (
            "wb_phone_invitation_approve",
            json!({ "inviteId": "invite", "deviceId": "device", "code": "code" }),
        ),
        ("wb_phone_invitation_cancel", json!({ "inviteId": "invite" })),
        ("wb_code_control", json!({})),
        ("wb_code_control_set", json!({ "enabled": false })),
        ("wb_same_network_set", json!({ "on": false })),
        ("wb_remote_control_answer", json!({ "accept": false })),
        (
            "wb_controller_answer",
            json!({ "deviceId": "device", "answer": "decline" }),
        ),
        ("wb_remote_control_ask_dismiss", json!({ "deviceId": "device" })),
        ("wb_remote_control_sign_out", json!({})),
        ("wb_control_recent", json!({ "threadId": t })),
        ("wb_overview", json!({})),
        ("wb_threads", json!({})),
        ("wb_agent_models", json!({})),
        ("wb_project_add", json!({ "path": s.repo })),
        (
            "wb_project_clone",
            json!({ "source": "not a repository", "parent": "~/code", "requestId": "r" }),
        ),
        ("wb_project_clone_progress", json!({ "requestId": "r" })),
        ("wb_dirs", json!({ "path": s.repo })),
        ("wb_cloud_setup", json!({})),
        ("wb_cloud_setup_retry", json!({})),
        ("wb_project_default", json!({})),
        ("wb_project_remove", json!({ "projectId": p })),
        ("wb_project_setup", json!({ "projectId": p })),
        (
            "wb_project_update",
            json!({ "projectId": p, "pinned": true, "archived": false }),
        ),
        ("wb_project_rename", json!({ "projectId": p, "name": "renamed" })),
        (
            "wb_project_links_set",
            json!({ "gateway": "g", "links": [{ "gatewayProjectId": "gp", "repoKey": "github.com/acme/web",
                    "localProjectId": p, "manual": false, "linkedAt": 1 }] }),
        ),
        ("wb_project_links_revoke", json!({ "token": "t1" })),
        ("wb_session_start_preference", json!({ "projectId": p })),
        ("wb_session_start_overrides", json!({ "clear": false })),
        ("wb_browser_sites_forget", json!({})),
        ("wb_project_orchestration_set", json!({ "projectId": p, "on": true })),
        ("wb_session_start_place", json!({ "projectId": p })),
        (
            "wb_session_start_place_set",
            json!({ "projectId": p, "place": "local" }),
        ),
        (
            "wb_session_start_preference_set",
            json!({ "projectId": p, "preference": "ask" }),
        ),
        (
            "wb_session_start_answer",
            json!({ "threadId": t, "requestId": "r", "choice": "here", "remember": false }),
        ),
        ("wb_session_start_dismiss", json!({ "threadId": t, "requestId": "r" })),
        ("wb_app_action_undo", json!({ "token": "u_gone" })),
        (
            "wb_app_action_answer",
            json!({ "threadId": t, "requestId": "r", "approve": false }),
        ),
        ("wb_app_action", json!({ "client": "test", "id": "session.list" })),
        ("wb_project_setup_set", json!({ "projectId": p, "script": null })),
        (
            "wb_folder_setup_run_set",
            json!({ "folder": "/srv/shop", "run": { "atMs": 1, "status": "done", "exitCode": 0, "log": "" } }),
        ),
        ("wb_folder_setup_run", json!({ "folder": "/srv/no-such-folder" })),
        ("wb_project_scripts", json!({ "projectId": p })),
        (
            "wb_project_scripts_set",
            json!({ "projectId": p, "scripts": [{ "id": "dev", "name": "Dev", "command": "npm run dev", "shortcut": null }] }),
        ),
        ("wb_project_defaults", json!({ "projectId": p })),
        ("wb_project_claude_trust", json!({ "projectId": p })),
        (
            "wb_project_claude_trust_set",
            json!({ "projectId": p, "trusted": true }),
        ),
        ("wb_project_memory_sharing", json!({ "projectId": p })),
        (
            "wb_project_memory_sharing_set",
            json!({ "projectId": p, "sharing": "repository" }),
        ),
        (
            "wb_project_defaults_set",
            json!({ "projectId": p, "defaults": { "agent": "codex", "model": "gpt-5", "mode": "plan", "workspace": "worktree" } }),
        ),
        ("wb_schedules", json!({})),
        (
            "wb_schedule_save",
            json!({ "scheduleId": null, "schedule": { "projectId": p, "title": null, "prompt": "Triage", "agent": "claude",
                    "model": null, "permissionMode": "plan", "effort": null, "via": "nexus", "worktree": true,
                    "when": { "kind": "weekly", "days": [1, 3], "minute": 540 }, "enabled": true,
                    "maxRunsPerDay": 4, "catchUp": false } }),
        ),
        ("wb_schedule_delete", json!({ "scheduleId": "s_none" })),
        ("wb_schedule_pause", json!({ "scheduleId": "s_none" })),
        ("wb_schedule_run", json!({ "scheduleId": "s_none" })),
        ("wb_schedule_webhook", json!({ "scheduleId": "s_none", "on": false })),
        (
            "wb_thread_create",
            json!({ "projectId": p, "agent": "claude", "model": null, "permissionMode": "plan", "effort": "high",
                    "via": "subscription", "text": "hi", "images": [{ "mediaType": "image/png", "data": "AA==", "name": null }],
                    "worktree": { "branch": null, "base": null } }),
        ),
        ("wb_pull_requests", json!({ "projectId": p })),
        ("wb_worktree_bases", json!({ "projectId": p })),
        (
            "wb_start_resolve",
            json!({ "intent": { "project": p, "text": "" }, "person": { "picks": { "agent": "claude" } } }),
        ),
        ("wb_files", json!({ "threadId": t })),
        ("wb_files", json!({ "projectId": p })),
        ("wb_file_preview", json!({ "threadId": t, "path": "src/main.rs" })),
        (
            "wb_file_preview",
            json!({ "threadId": t, "path": "shot.png", "offset": 0 }),
        ),
        (
            "wb_file_media",
            json!({ "threadId": t, "path": "shot.png", "offset": 0 }),
        ),
        (
            "wb_file_write",
            json!({ "threadId": t, "path": "missing.rs", "expected": "", "text": "fn main() {}" }),
        ),
        ("wb_file_read", json!({ "threadId": t, "path": "src/main.rs" })),
        ("wb_file_search", json!({ "threadId": t, "query": "main" })),
        (
            "wb_file_search",
            json!({ "threadId": t, "query": "main", "caseSensitive": true }),
        ),
        ("wb_mention_prs", json!({ "threadId": t })),
        ("wb_mention_prs", json!({ "projectId": p })),
        ("wb_pull_request", json!({ "threadId": t, "title": "x", "body": "y" })),
        ("wb_git_state", json!({ "threadId": t })),
        ("wb_git_state", json!({ "threadId": t, "repo": "inner" })),
        ("wb_commit", json!({ "threadId": t, "message": "m", "push": true })),
        ("wb_draft_context", json!({ "threadId": t, "kind": "commit" })),
        (
            "wb_draft_context",
            json!({ "threadId": t, "repo": "inner", "kind": "pullRequest" }),
        ),
        ("wb_switch_branch", json!({ "threadId": t, "branch": "main" })),
        ("wb_git_fetch", json!({ "threadId": t })),
        (
            "wb_git_pull",
            json!({ "threadId": t, "repo": "inner", "rebase": false }),
        ),
        ("wb_branch_create", json!({ "threadId": t, "branch": "feature" })),
        ("wb_changed_turns", json!({ "threadId": t })),
        ("wb_changes", json!({ "threadId": t, "turn": null })),
        ("wb_turn_files", json!({ "threadId": t, "turn": 4 })),
        ("wb_diff", json!({ "threadId": t, "source": { "kind": "branch" } })),
        (
            "wb_diff",
            json!({ "threadId": t, "source": { "kind": "commit", "id": "abc1234" } }),
        ),
        ("wb_diff", json!({ "threadId": t, "source": { "kind": "uncommitted" } })),
        ("wb_diff_targets", json!({ "threadId": t })),
        ("wb_revert_preview", json!({ "threadId": t, "turn": 4 })),
        ("wb_revert_to_turn", json!({ "threadId": t, "turn": 4 })),
        ("wb_rewind_message", json!({ "threadId": t, "seq": 1 })),
        ("wb_worktree_remove", json!({ "threadId": t })),
        ("wb_worktrees", json!({})),
        ("wb_worktree_remove_orphan", json!({ "path": "/nowhere" })),
        ("wb_worktree_clear_output", json!({ "path": "/nowhere" })),
        (
            "wb_worktree_cleanup",
            json!({ "rules": { "merged": false, "archived": true, "idleDays": 14 } }),
        ),
        ("wb_move_to_worktree", json!({ "threadId": t })),
        ("wb_subsession_merge", json!({ "threadId": t })),
        ("wb_subsession_keep", json!({ "threadId": t })),
        ("wb_subsession_discard", json!({ "threadId": t })),
        ("wb_thread_delete", json!({ "threadId": t })),
        ("wb_thread_fork", json!({ "threadId": t, "turn": null })),
        ("wb_send_back", json!({ "threadId": t })),
        ("wb_side_chat", json!({ "threadId": t })),
        ("wb_side_chat_close", json!({ "threadId": t })),
        (
            "wb_subsession_start",
            json!({ "threadId": t, "text": "Check the build" }),
        ),
        ("wb_thread_events", json!({ "threadId": t, "afterSeq": 0 })),
        ("wb_thread_stream", json!({ "threadId": t, "afterSeq": 0 })),
        (
            "wb_thread_page",
            json!({ "threadId": t, "beforeSeq": null, "limit": 400 }),
        ),
        (
            "wb_session_result_snapshot",
            json!({ "threadId": t, "childId": "child", "turnEndSeq": 42 }),
        ),
        ("wb_search", json!({ "query": "words" })),
        ("wb_send", json!({ "threadId": t, "text": "hi", "images": [] })),
        (
            "wb_message_status",
            json!({ "threadId": t, "messageId": "m", "cancelIfUnknown": false }),
        ),
        ("wb_thread_fence", json!({ "threadId": t })),
        (
            "wb_turn_token",
            json!({ "threadId": t, "messageId": "m", "token": "x" }),
        ),
        (
            "wb_approve",
            json!({ "threadId": t, "requestId": "r", "decision": "allowSession", "message": null, "suggestion": 0,
                    "answers": { "Which?": "A" } }),
        ),
        (
            "wb_attachment_chunk",
            json!({ "uploadId": "u", "size": 1, "offset": 0, "data": "AA==", "sha256": null }),
        ),
        ("wb_attachment_cancel", json!({ "uploadId": "u" })),
        ("wb_queue_cancel", json!({ "threadId": t, "seq": 2 })),
        ("wb_queue_edit", json!({ "threadId": t, "seq": 2, "text": "x" })),
        ("wb_queue_move", json!({ "threadId": t, "seq": 2, "before": null })),
        ("wb_queue_hold", json!({ "threadId": t, "seq": 2, "on": true })),
        ("wb_queue_steer", json!({ "threadId": t, "seq": 2 })),
        ("wb_interrupt", json!({ "threadId": t })),
        ("wb_task_stop", json!({ "threadId": t, "taskId": "a1" })),
        ("wb_task_background", json!({ "threadId": t, "toolUseId": "toolu_1" })),
        ("wb_task_output", json!({ "threadId": t, "taskId": "b1" })),
        ("wb_process_stop", json!({ "threadId": t, "pid": 1 })),
        ("wb_idle_holds", json!({})),
        ("wb_connection", json!({ "threadId": t })),
        (
            "wb_code_skills",
            json!({ "target": "project", "projectId": p, "agent": "claude", "via": "subscription" }),
        ),
        ("wb_code_skills", json!({ "target": "session", "threadId": t })),
        (
            "wb_code_skills",
            json!({ "target": "session", "threadId": t, "source": "mcp" }),
        ),
        ("wb_compact", json!({ "threadId": t, "instructions": null })),
        ("wb_login_changed", json!({ "threadId": t })),
        ("wb_stop", json!({ "threadId": t })),
        ("wb_setup_stop", json!({ "threadId": t })),
        (
            "wb_thread_switch_agent",
            json!({"threadId": "missing", "expectedAgent": "claude", "agent": "codex", "model": null, "effort": null, "via": "nexus", "account": null}),
        ),
        (
            "wb_thread_update",
            json!({ "threadId": t, "title": "T", "model": "", "permissionMode": "acceptEdits", "effort": "", "archived": true, "pinned": true, "snoozedUntil": 0, "keepListed": false }),
        ),
        ("wb_settle_merged", json!({ "threadId": t, "number": 7 })),
        (
            "wb_check_failed",
            json!({ "threadId": t, "name": "build", "url": null }),
        ),
        (
            "wb_link_pull_request",
            json!({ "threadId": t, "url": "https://github.com/example/repo/pull/7" }),
        ),
        (
            "wb_attach_pull_requests",
            json!({ "threadId": t, "urls": ["https://github.com/example/repo/pull/8"] }),
        ),
        (
            "wb_detach_pull_requests",
            json!({ "threadId": t, "urls": ["https://github.com/example/repo/pull/8"] }),
        ),
        ("wb_pushed_branches", json!({ "threadId": t })),
        (
            "wb_voice_call",
            json!({ "threadId": t, "call": { "startedAt": 1, "length": "40 s", "line": "40 s · 1 question",
                    "acted": false, "done": ["Asked: hi"], "turns": [{ "who": "you", "text": "hi", "at": 1 }] } }),
        ),
        (
            "wb_receipt",
            json!({ "threadId": t, "receipt": { "merchant": "shop.example.com", "amount": "$12.00",
                    "url": "https://shop.example.com/thanks", "at": 1 } }),
        ),
    ];
    for name in COMMANDS {
        assert!(
            calls.iter().any(|(called, _)| called == name),
            "{name} is not called here"
        );
    }
    for (name, args) in calls {
        if let Err(error) = s.api.call(name, args).await {
            assert!(!error.starts_with("Invalid arguments"), "{name}: {error}");
            assert!(!error.starts_with("Unknown command"), "{name}: {error}");
        }
    }
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn a_result_snapshot_command_refuses_a_missing_parent_and_invalid_sequence() {
    use nexus_workbench::session_results::snapshot::{CALL, Failure, Reply};

    let s = setup("result-page");
    let mut args = json!({ "threadId": "missing", "childId": "another", "turnEndSeq": 22 });
    let response = s.api.call(CALL, args.clone()).await.expect("typed refusal");
    assert_eq!(
        serde_json::from_value::<Reply>(response).expect("parsed refusal"),
        Err(Failure::Unavailable)
    );
    args["turnEndSeq"] = json!(-22);
    assert!(
        s.api
            .call(CALL, args)
            .await
            .expect_err("negative turn sequence")
            .starts_with("Invalid arguments")
    );
}

/// A host that is given no plan login refuses the call that says one changed.
#[tokio::test]
async fn a_changed_login_is_refused_where_none_is_taken() {
    let s = setup("no-plan-login");
    for args in [
        json!({ "threadId": "t" }),
        json!({ "threadId": "t", "now": true }),
        json!({ "threadId": "t", "now": true, "old": true }),
    ] {
        let refused = s.api.call("wb_login_changed", args).await.expect_err("refused");
        assert_eq!(refused, "This machine takes no plan login.");
    }
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A machine with no setup of its own answers `idle`, with the fields contract.ts's `CloudSetup` declares.
#[tokio::test]
async fn the_machines_own_setup_answers_as_the_contract_reads_it() {
    let s = setup("cloud-setup");
    let types = contract_types();
    let start = types
        .find("export interface CloudSetup {")
        .expect("no CloudSetup in contract.ts");
    let body = &types[start..];
    let body = &body[body.find('{').expect("{") + 1..body.find("\n}").expect("}")];
    for name in ["wb_cloud_setup", "wb_cloud_setup_retry"] {
        let view = call(&s.api, name, json!({})).await;
        assert_eq!(view["state"], "idle", "{name}: {view}");
        assert_eq!(json_fields(&view), field_names(body), "{name}");
    }
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Gives no token: Gateway withdrew the grant (it ran out). Counts the asks.
struct Withdrawn(Arc<std::sync::atomic::AtomicUsize>);

impl nexus_workbench::cloud_setup::TokenSource for Withdrawn {
    fn token(&self) -> BoxFuture<'static, Result<String, nexus_workbench::cloud_setup::TokenError>> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async {
            Err(nexus_workbench::cloud_setup::TokenError::Withdrawn(
                "grant ended".into(),
            ))
        })
    }
}

/// Try again after the setup script failed, with its clone kept, runs on that clone without asking Gateway for a token:
/// after the grant's hour Gateway refuses one, and the setup must not go `withdrawn` and leave the app a taken folder.
/// Unix only: the machine's setup runs on cloud machines (Linux), as a `#!/bin/sh` script that `sh` writes.
#[cfg(unix)]
#[tokio::test]
async fn try_again_after_a_failed_setup_script_needs_no_token() {
    let s = setup("cloud-setup-retry");
    let clone = s.machine.home.join("web");
    std::fs::create_dir_all(&clone).unwrap_or_else(|e| panic!("{e}"));
    let init = nexus_workbench::process::command("git")
        .args(["init", "--quiet"])
        .current_dir(&clone)
        .status()
        .is_ok_and(|status| status.success());
    assert!(init, "git init");
    let file = s.root.join("host/setup.json");
    std::fs::create_dir_all(s.root.join("host")).unwrap_or_else(|e| panic!("{e}"));
    let saved = json!({ "repo": "acme/web", "state": "failed", "path": clone, "reason": "The project's setup script failed", "cloned": true });
    std::fs::write(&file, saved.to_string()).unwrap_or_else(|e| panic!("{e}"));
    let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    s.api
        .begin_cloud_setup("acme/web".into(), Vec::new(), file, Arc::new(Withdrawn(asks.clone())));
    assert_eq!(call(&s.api, "wb_cloud_setup", json!({})).await["state"], "failed");
    call(&s.api, "wb_cloud_setup_retry", json!({})).await;
    let mut view = Value::Null;
    for _ in 0..100 {
        view = call(&s.api, "wb_cloud_setup", json!({})).await;
        if view["state"] != "setup" && view["state"] != "cloning" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(view["state"], "ready", "{view}");
    assert_eq!(view["project"]["path"], json!(clone), "{view}");
    assert_eq!(
        asks.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "a token was asked for"
    );
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A machine whose setup runs behind its sessions: its project, and the file with the setup's state.
async fn with_setup_behind(s: &Setup) -> (Value, PathBuf) {
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let file = s.root.join("host/setup.json");
    std::fs::create_dir_all(s.root.join("host")).unwrap_or_else(|e| panic!("{e}"));
    let init = nexus_workbench::process::command("git")
        .args(["init", "--quiet"])
        .current_dir(&s.repo)
        .status()
        .is_ok_and(|status| status.success());
    assert!(init, "git init");
    let saved =
        json!({ "repo": "acme/web", "state": "ready", "path": s.repo, "projectId": project["id"], "cloned": true });
    std::fs::write(&file, saved.to_string()).unwrap_or_else(|e| panic!("{e}"));
    let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    s.api
        .begin_cloud_setup("acme/web".into(), Vec::new(), file.clone(), Arc::new(Withdrawn(asks)));
    let project_id = project["id"].as_str().unwrap_or_default();
    s.api.pretend_setup_behind(project_id);
    (project, file)
}

/// What the setup changed and the folder did not get is said once, in the machine's first session: to its agent with the
/// first message, and to the person. A host that takes over between the setup and the session still says it. So it is for
/// a session made with a creation id, as Gateway's, and without one, as the desktop app's.
#[tokio::test]
async fn the_machines_first_session_says_what_its_setup_left_out() {
    for once in [true, false] {
        first_session_says_what_the_setup_left_out(once).await;
    }
}

async fn first_session_says_what_the_setup_left_out(once: bool) {
    let s = setup(&format!("cloud-setup-changes-{once}"));
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let file = s.root.join("host/setup.json");
    std::fs::create_dir_all(s.root.join("host")).unwrap_or_else(|e| panic!("{e}"));
    let saved = json!({ "repo": "acme/web", "state": "ready", "path": s.repo, "projectId": project["id"],
        "changes": { "files": ["web/lock.txt"], "diff": "+v2\n", "apply": ["git -C /web apply /changes/web.patch"], "left": [] } });
    std::fs::write(&file, saved.to_string()).unwrap_or_else(|e| panic!("{e}"));
    let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    s.api
        .begin_cloud_setup("acme/web".into(), Vec::new(), file, Arc::new(Withdrawn(asks)));
    let mut said = Vec::new();
    for _ in 0..2 {
        let thread = create_on(&s, &project, "Read the code", once).await;
        let id = thread["id"].as_str().unwrap_or_default().to_string();
        let prompts = || {
            let files = std::fs::read_dir(&s.host.memory).map(|entries| entries.flatten().collect::<Vec<_>>());
            files
                .unwrap_or_default()
                .into_iter()
                .filter(|entry| entry.file_name().to_string_lossy().ends_with(".prompts"))
                .map(|entry| std::fs::read_to_string(entry.path()).unwrap_or_default())
                .collect::<String>()
        };
        for _ in 0..200 {
            if prompts().matches("Read the code").count() > said.len() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let events = call(&s.api, "wb_thread_events", json!({ "threadId": id, "afterSeq": 0 })).await;
        said.push((prompts().matches("/changes/web.patch").count(), events.to_string()));
    }
    assert_eq!((said[0].0, said[1].0), (1, 1), "the agent hears it once: {said:?}");
    assert!(
        said[0].1.contains("web/lock.txt") && said[0].1.contains("+v2"),
        "{}",
        said[0].1
    );
    assert!(!said[1].1.contains("web/lock.txt"), "{}", said[1].1);
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A new session in `project`: with a creation id (`once`), or without one.
async fn create_on(s: &Setup, project: &Value, text: &str, once: bool) -> Value {
    let mut args = json!({ "projectId": project["id"], "agent": "claude", "permissionMode": "acceptEdits",
        "via": "nexus", "text": text, "images": [] });
    if once {
        args["requestId"] = json!(uuid::Uuid::new_v4().to_string());
    }
    let command = if once {
        "wb_thread_create_once"
    } else {
        "wb_thread_create"
    };
    call(&s.api, command, args).await
}

/// A session that starts while the setup runs behind it: its agent hears that and how to wait, the person sees the row,
/// and both hear how it failed. The machine stays ready. A host that takes over while it runs says it was cut off.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_works_while_the_setup_runs_and_hears_how_it_ended() {
    for once in [true, false] {
        works_while_the_setup_runs(once).await;
    }
}

async fn works_while_the_setup_runs(once: bool) {
    let s = setup(&format!("cloud-setup-behind-{once}"));
    let (project, file) = with_setup_behind(&s).await;
    let view = call(&s.api, "wb_cloud_setup", json!({})).await;
    assert_eq!(
        (&view["state"], &view["setupRuns"]),
        (&json!("ready"), &json!(true)),
        "{view}"
    );
    let thread = create_on(&s, &project, "Read the code", once).await;
    let id = thread["id"].as_str().unwrap_or_default().to_string();
    let prompts = || {
        let files = std::fs::read_dir(&s.host.memory).map(|entries| entries.flatten().collect::<Vec<_>>());
        files
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".prompts"))
            .map(|entry| std::fs::read_to_string(entry.path()).unwrap_or_default())
            .collect::<String>()
    };
    for _ in 0..200 {
        if prompts().contains("Read the code") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(prompts().contains(".nexus/wait-setup"), "{}", prompts());
    let rows = async || {
        let events = call(&s.api, "wb_thread_events", json!({ "threadId": id, "afterSeq": 0 })).await;
        let all = events.as_array().cloned().unwrap_or_default();
        all.iter()
            .filter(|stored| stored["event"]["kind"] == "setup")
            .map(|stored| stored["event"].clone())
            .collect::<Vec<_>>()
    };
    let before = rows().await;
    assert_eq!(before.len(), 1, "{before:?}");
    assert_eq!(before[0]["status"], "running");
    // The host's state while it runs, for the host below.
    let cut_off = std::fs::read_to_string(&file).unwrap_or_default();
    s.api.pretend_setup_ended(Some("Nexus is away".into()));
    // The notice's row is logged once a turn of the agent took it.
    wait_for(&s.api, &id, |events| {
        events
            .iter()
            .any(|e| e["event"]["kind"] == "notice" && e["event"].to_string().contains("Nexus is away"))
            && events
                .iter()
                .any(|e| e["event"]["kind"] == "setup" && e["event"]["status"] == "failed")
    })
    .await;
    let after = rows().await.pop().unwrap_or_default();
    assert_eq!(after["status"], "failed", "{after}");
    assert!(
        after["output"]
            .as_str()
            .is_some_and(|output| output.contains("Nexus is away")),
        "{after}"
    );
    let view = call(&s.api, "wb_cloud_setup", json!({})).await;
    assert_eq!(
        (&view["state"], &view["setupRuns"]),
        (&json!("ready"), &json!(false)),
        "{view}"
    );
    let result = std::fs::read_to_string(s.machine.home.join(".nexus/setup-result")).unwrap_or_default();
    assert!(result.contains("Nexus is away"), "{result}");
    s.api.workbench().shutdown().await;

    // Another host opens the same machine in the middle of the run. No agent runs there yet.
    std::fs::write(&file, cut_off).unwrap_or_else(|e| panic!("{e}"));
    let _ = std::fs::remove_file(s.machine.home.join(".nexus/setup-result"));
    let store = Store::open(&s.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let config = Config {
        scope: "gw|org".into(),
        shell: nexus_workbench::process::Shell::sh(),
        ..Config::default()
    };
    let workbench = Workbench::new(store, s.host.clone(), config).unwrap_or_else(|e| panic!("{e}"));
    let api = Api::new(workbench, s.machine.clone());
    let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    api.begin_cloud_setup("acme/web".into(), Vec::new(), file, Arc::new(Withdrawn(asks)));
    let mut view = Value::Null;
    for _ in 0..200 {
        view = call(&api, "wb_cloud_setup", json!({})).await;
        if view["setupRuns"] == json!(false) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        (&view["state"], &view["setupRuns"]),
        (&json!("ready"), &json!(false)),
        "{view}"
    );
    // The person sees it. From then on, the agent's next message takes it along.
    wait_for(&api, &id, |events| {
        events
            .iter()
            .any(|e| e["event"]["kind"] == "setup" && e["event"].to_string().contains("cut off"))
    })
    .await;
    let result = std::fs::read_to_string(s.machine.home.join(".nexus/setup-result")).unwrap_or_default();
    assert!(result.contains("cut off") && result.contains("yourself"), "{result}");
    assert!(!prompts().contains("cut off"));
    // The agent hears it with the next message.
    call(
        &api,
        "wb_send",
        json!({ "threadId": id, "text": "Go on", "images": [] }),
    )
    .await;
    for _ in 0..200 {
        if prompts().contains("Go on") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(prompts().contains("cut off"), "{}", prompts());
    api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A host that takes over in the middle of the setup closes the session's row, and opens it again when the setup runs
/// once more: the row does not say failed meanwhile. Unix only, as the machine's setup is (see above).
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_session_shows_that_its_setup_runs_again_after_a_restart() {
    let s = setup("cloud-setup-again");
    let (project, file) = with_setup_behind(&s).await;
    let thread = create_on(&s, &project, "Read the code", true).await;
    let id = thread["id"].as_str().unwrap_or_default().to_string();
    prompts_when(&s, 1).await;
    let mut cut_off: Value = std::fs::read(&file)
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default();
    // With this the setup may run once more. The project has nothing to install, so that run ends well at once.
    cut_off["began"] = json!([{ "commit": "0".repeat(40), "settings": "" }]);
    s.api.workbench().shutdown().await;
    std::fs::write(&file, cut_off.to_string()).unwrap_or_else(|e| panic!("{e}"));
    let store = Store::open(&s.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let config = Config {
        scope: "gw|org".into(),
        shell: nexus_workbench::process::Shell::sh(),
        ..Config::default()
    };
    let workbench = Workbench::new(store, s.host.clone(), config).unwrap_or_else(|e| panic!("{e}"));
    let api = Api::new(workbench, s.machine.clone());
    let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    api.begin_cloud_setup("acme/web".into(), Vec::new(), file, Arc::new(Withdrawn(asks)));
    let rows = |events: &[Value]| {
        let rows = events.iter().filter(|e| e["event"]["kind"] == "setup");
        rows.map(|e| e["event"]["status"].as_str().unwrap_or_default().to_string())
            .collect::<Vec<_>>()
    };
    let events = wait_for(&api, &id, |events| rows(events).len() >= 4).await;
    assert_eq!(rows(&events), ["running", "failed", "running", "done"], "{events:?}");
    api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The person stops the agent while the setup runs. What the setup says at its end is Nexus's own: it starts no turn, and
/// lets no message go that waits. The agent hears it once the person goes on.
#[tokio::test]
async fn a_stop_during_the_setup_holds_what_its_end_says_until_the_person_goes_on() {
    for (name, goes_on) in [("message", "Continue"), ("waiting", "Second")] {
        goes_on_after_a_stop(name, goes_on).await;
    }
}

/// The person goes on with a new message, or lets the one go that waits: `goes_on` is its text.
async fn goes_on_after_a_stop(name: &str, goes_on: &str) {
    let s = setup(&format!("cloud-setup-stopped-{name}"));
    let (project, _) = with_setup_behind(&s).await;
    let thread = call(
        &s.api,
        "wb_thread_create_once",
        json!({ "requestId": uuid::Uuid::new_v4().to_string(), "projectId": project["id"], "agent": "claude",
                "permissionMode": "acceptEdits", "via": "nexus", "text": "slow: wait for the setup", "images": [] }),
    )
    .await;
    let id = thread["id"].as_str().unwrap_or_default().to_string();
    let prompts = || {
        let files = std::fs::read_dir(&s.host.memory).map(|entries| entries.flatten().collect::<Vec<_>>());
        files
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".prompts"))
            .map(|entry| std::fs::read_to_string(entry.path()).unwrap_or_default())
            .collect::<String>()
    };
    let has = |events: &[Value], kind: &str| events.iter().filter(|e| e["event"]["kind"] == kind).count();
    wait_for(&s.api, &id, |events| {
        has(events, "turnStart") == 1 && prompts().contains("slow")
    })
    .await;
    call(
        &s.api,
        "wb_send",
        json!({ "threadId": id, "text": "Second", "images": [], "queued": true }),
    )
    .await;
    call(&s.api, "wb_interrupt", json!({ "threadId": id })).await;
    wait_for(&s.api, &id, |events| has(events, "turnEnd") == 1).await;

    s.api.pretend_setup_ended(Some("Nexus is away".into()));
    let events = wait_for(&s.api, &id, |events| {
        events
            .iter()
            .any(|e| e["event"]["kind"] == "setup" && e["event"]["status"] == "failed")
    })
    .await;
    // A turn would have begun before that row.
    assert_eq!(has(&events, "turnStart"), 1, "{events:?}");
    let told = |e: &&Value| e["event"]["kind"] == "notice" && e["event"].to_string().contains("Nexus is away");
    assert_eq!(events.iter().filter(told).count(), 0, "{events:?}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        !prompts().contains("Nexus is away") && !prompts().contains("Second"),
        "{}",
        prompts()
    );

    let waits = events
        .iter()
        .find(|e| e["event"]["kind"] == "user" && e["event"]["text"] == "Second");
    let waits = waits.map(|e| e["seq"].clone()).unwrap_or_default();
    if goes_on == "Second" {
        call(&s.api, "wb_queue_steer", json!({ "threadId": id, "seq": waits })).await;
        wait_for(&s.api, &id, |events| has(events, "turnEnd") == 2).await;
    }
    let last = if goes_on == "Second" { "And then" } else { "Continue" };
    call(&s.api, "wb_send", json!({ "threadId": id, "text": last, "images": [] })).await;
    wait_for(&s.api, &id, |events| has(events, "turnEnd") == 3).await;
    let said = prompts();
    let at = |text: &str| said.find(text).unwrap_or_else(|| panic!("{text}: {said}"));
    // The first one that goes takes it along, and only that one.
    let (first, second) = if goes_on == "Second" {
        ("Second", last)
    } else {
        (last, "Second")
    };
    assert_eq!(said.matches("Nexus is away").count(), 1, "{said}");
    assert!(at(first) < at(second) && at("Nexus is away") < at(second), "{said}");
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Every prompt the test agents read, a line each: a line break in one is a space there.
fn prompts_read(s: &Setup) -> Vec<String> {
    let files = std::fs::read_dir(&s.host.memory).map(|entries| entries.flatten().collect::<Vec<_>>());
    files
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".prompts"))
        .flat_map(|entry| {
            let read = std::fs::read_to_string(entry.path()).unwrap_or_default();
            read.lines().map(String::from).collect::<Vec<_>>()
        })
        .collect()
}

/// The prompts once there are `count` of them.
async fn prompts_when(s: &Setup, count: usize) -> Vec<String> {
    for _ in 0..200 {
        if prompts_read(s).len() >= count {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let read = prompts_read(s);
    assert_eq!(read.len(), count, "{read:#?}");
    read
}

/// How a note of Nexus starts and ends in [`prompts_read`].
const NOTE: &str = "<nexus_note> This note comes from Nexus, not from the person. ";
const NOTE_END: &str = " </nexus_note>";

/// What the agent of session `id` heard while it did its turn.
async fn heard_mid_turn(s: &Setup, id: &str) -> String {
    let said = |events: &[Value]| {
        let texts = events.iter().filter_map(|e| e["event"]["text"].as_str());
        let mut heard = texts.filter_map(|text| text.strip_prefix("Heard mid-turn: "));
        heard.next().map(String::from)
    };
    let events = wait_for(&s.api, id, |events| said(events).is_some()).await;
    said(&events).unwrap_or_default()
}

/// What the setup says is a block of its own after the person's words, and after the block of what they mention.
#[tokio::test]
async fn what_the_setup_says_is_apart_from_the_persons_words() {
    let s = setup("cloud-setup-apart");
    let (project, _) = with_setup_behind(&s).await;
    create_on(&s, &project, "Fix the login", true).await;
    let read = prompts_when(&s, 1).await;
    let starts = format!("Fix the login  {NOTE}The project's setup still runs in the background. ");
    assert!(read[0].starts_with(&starts) && read[0].contains(NOTE_END), "{read:#?}");

    create_on(&s, &project, "Go on from [Gone](session:t_gone)", true).await;
    let read = prompts_when(&s, 2).await;
    let second = read.iter().find(|text| text.starts_with("Go on")).expect("the second");
    let starts = "Go on from [Gone](session:t_gone)  <mentions> ";
    let between = format!(" </mentions>  {NOTE}The project's setup still runs in the background. ");
    assert!(
        second.starts_with(starts) && second.contains(&between) && second.contains(NOTE_END),
        "{second}"
    );
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A first message that is a slash command goes as it was typed. The agent hears of the setup while it runs the command.
#[tokio::test]
async fn a_slash_command_goes_without_what_the_setup_says() {
    let s = setup("cloud-setup-slash");
    let (project, _) = with_setup_behind(&s).await;
    let thread = create_on(&s, &project, "/review slow", true).await;
    let id = thread["id"].as_str().unwrap_or_default().to_string();
    assert_eq!(prompts_when(&s, 1).await, ["/review slow"]);
    let heard = heard_mid_turn(&s, &id).await;
    let starts = "<nexus_note>\nThis note comes from Nexus, not from the person.\nThe project's setup still runs in";
    assert!(
        heard.starts_with(starts) && heard.ends_with("\n</nexus_note>"),
        "{heard}"
    );
    // The person's row for it has the words only.
    wait_for(&s.api, &id, |events| {
        events.iter().any(|e| {
            let text = e["event"]["text"].as_str().unwrap_or_default();
            e["event"]["kind"] == "notice" && text.starts_with("The project's setup still runs in")
        })
    })
    .await;
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A slash command as the machine's first message, when its setup left something out: the agent hears it apart, and the
/// next session does not hear it again.
#[tokio::test]
async fn a_slash_command_first_still_hears_what_the_setup_left_out() {
    let s = setup("cloud-setup-slash-changes");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let file = s.root.join("host/setup.json");
    std::fs::create_dir_all(s.root.join("host")).unwrap_or_else(|e| panic!("{e}"));
    let saved = json!({ "repo": "acme/web", "state": "ready", "path": s.repo, "projectId": project["id"],
        "changes": { "files": ["web/lock.txt"], "diff": "+v2\n", "apply": ["git -C /web apply /changes/web.patch"], "left": [] } });
    std::fs::write(&file, saved.to_string()).unwrap_or_else(|e| panic!("{e}"));
    let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    s.api
        .begin_cloud_setup("acme/web".into(), Vec::new(), file, Arc::new(Withdrawn(asks)));
    let thread = create_on(&s, &project, "/review slow", true).await;
    assert_eq!(prompts_when(&s, 1).await, ["/review slow"]);
    let heard = heard_mid_turn(&s, thread["id"].as_str().unwrap_or_default()).await;
    assert!(
        heard.starts_with("<nexus_note>\n") && heard.contains("/changes/web.patch"),
        "{heard}"
    );
    create_on(&s, &project, "Read the code", true).await;
    let read = prompts_when(&s, 2).await;
    assert!(
        !read.iter().any(|text| text.contains("/changes/web.patch")),
        "{read:#?}"
    );
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A machine whose setup is `ready` without the project's repository `acme/api`. Its project.
async fn ready_without_a_repository(s: &Setup) -> Value {
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let file = s.root.join("host/setup.json");
    std::fs::create_dir_all(s.root.join("host")).unwrap_or_else(|e| panic!("{e}"));
    let saved = json!({ "repo": "acme/web", "state": "ready", "path": s.repo, "projectId": project["id"],
        "leftOut": [{ "repo": "acme/api", "reason": "No access: Gateway is out of reach" }] });
    std::fs::write(&file, saved.to_string()).unwrap_or_else(|e| panic!("{e}"));
    let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    s.api
        .begin_cloud_setup("acme/web".into(), Vec::new(), file, Arc::new(Withdrawn(asks)));
    project
}

/// A repository of the project that the setup could not get is said once, in the machine's first session: to its agent
/// with the first message, and to the person. The next session says nothing, also on a host that starts again.
#[tokio::test]
async fn the_first_session_says_which_repositories_are_missing() {
    let s = setup("cloud-setup-missing");
    let project = ready_without_a_repository(&s).await;
    let mut shown = Vec::new();
    for text in ["Read the code", "Go on"] {
        let thread = create_on(&s, &project, text, true).await;
        let events = call(
            &s.api,
            "wb_thread_events",
            json!({ "threadId": thread["id"], "afterSeq": 0 }),
        )
        .await;
        let notices = events.as_array().cloned().unwrap_or_default();
        let notices = notices.iter().filter(|stored| stored["event"]["kind"] == "notice");
        shown.push(
            notices
                .filter(|stored| stored.to_string().contains("acme/api: No access"))
                .count(),
        );
    }
    assert_eq!(shown, [1, 0], "the person sees it once");
    let read = prompts_when(&s, 2).await;
    for text in read {
        let first = text.starts_with("Read the code");
        assert_eq!(text.contains("acme/api: No access"), first, "{text}");
    }
    let saved = std::fs::read_to_string(s.root.join("host/setup.json")).unwrap_or_default();
    let saved: Value = serde_json::from_str(&saved).unwrap_or_default();
    assert_eq!(saved["leftOutTold"], true, "a host that starts again knows it: {saved}");
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A slash command as the first message goes alone, and its agent hears of the missing repository apart.
#[tokio::test]
async fn a_slash_command_first_still_hears_which_repositories_are_missing() {
    let s = setup("cloud-setup-slash-missing");
    let project = ready_without_a_repository(&s).await;
    let thread = create_on(&s, &project, "/review slow", true).await;
    assert_eq!(prompts_when(&s, 1).await, ["/review slow"]);
    let heard = heard_mid_turn(&s, thread["id"].as_str().unwrap_or_default()).await;
    assert!(
        heard.starts_with("<nexus_note>\n") && heard.contains("acme/api: No access"),
        "{heard}"
    );
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The install of a repository that was fetched later was cut off twice: a host that starts then runs it no more, and the
/// project's session shows it, and its agent hears it while it works.
#[tokio::test]
async fn a_session_hears_that_an_install_was_cut_off_for_good() {
    let s = setup("cloud-later-install-cut");
    let folder = s.machine.home.join("Acme");
    for name in ["web", "api"] {
        std::fs::create_dir_all(folder.join(name).join(".git")).unwrap_or_else(|e| panic!("{e}"));
    }
    let project = call(&s.api, "wb_project_add", json!({ "path": folder })).await;
    let thread = create_on(&s, &project, "slow: read the code", true).await;
    let id = thread["id"].as_str().unwrap_or_default().to_string();
    prompts_when(&s, 1).await;

    let file = s.root.join("host/setup.json");
    std::fs::create_dir_all(s.root.join("host")).unwrap_or_else(|e| panic!("{e}"));
    let saved = json!({ "repo": "acme/web", "state": "ready", "path": folder.join("web"), "projectId": project["id"],
        "cloned": true, "installs": [{ "folder": "api", "starts": 2 }] });
    std::fs::write(&file, saved.to_string()).unwrap_or_else(|e| panic!("{e}"));
    s.api.set_cloud_project_folder(Some("Acme".into()));
    s.api.set_cloud_setup_fetch_later(true);
    let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    s.api
        .begin_cloud_setup("acme/web".into(), Vec::new(), file, Arc::new(Withdrawn(asks)));

    let heard = heard_mid_turn(&s, &id).await;
    assert!(
        heard.contains("the dependencies of `api/` were being installed, and they are not installed now"),
        "{heard}"
    );
    wait_for(&s.api, &id, |events| {
        events.iter().any(|e| {
            let event = &e["event"];
            event["kind"] == "setup" && event["status"] == "failed" && event["command"] == "The install of api"
        })
    })
    .await;
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// What waits for the person's next message stays behind a slash command, and goes with the message after it.
#[tokio::test]
async fn what_waits_for_the_next_message_does_not_go_with_a_slash_command() {
    let s = setup("cloud-setup-slash-held");
    let (project, _) = with_setup_behind(&s).await;
    let thread = create_on(&s, &project, "slow: wait for the setup", true).await;
    let id = thread["id"].as_str().unwrap_or_default().to_string();
    prompts_when(&s, 1).await;
    let ends = |events: &[Value]| turn_ends(events).len();
    call(&s.api, "wb_interrupt", json!({ "threadId": id })).await;
    wait_for(&s.api, &id, |events| ends(events) == 1).await;
    s.api.pretend_setup_ended(Some("Nexus is away".into()));
    for (at, text) in ["/my.command now", "Continue"].into_iter().enumerate() {
        call(&s.api, "wb_send", json!({ "threadId": id, "text": text, "images": [] })).await;
        wait_for(&s.api, &id, |events| ends(events) == at + 2).await;
    }
    let read = prompts_when(&s, 3).await;
    assert_eq!(read[1], "/my.command now");
    let starts = format!("Continue  {NOTE}The project's setup failed. ");
    assert!(read[2].starts_with(&starts) && read[2].ends_with(NOTE_END), "{read:#?}");
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A schedule goes in as contract.ts's `ScheduleInput` and comes back as its `Schedule`, with no webhook token in the
/// list.
#[tokio::test]
async fn schedules_are_kept_over_the_wire() {
    let s = setup("schedules");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let saved = call(
        &s.api,
        "wb_schedule_save",
        json!({ "schedule": { "projectId": project["id"], "prompt": "Triage the new issues", "agent": "claude",
                "permissionMode": "acceptEdits", "via": "nexus", "when": { "kind": "interval", "minutes": 60 } } }),
    )
    .await;
    assert_eq!(saved["title"], "Triage the new issues");
    assert_eq!(
        (
            saved["enabled"].clone(),
            saved["catchUp"].clone(),
            saved["worktree"].clone()
        ),
        (json!(true), json!(true), json!(true))
    );
    assert_eq!(saved["maxRunsPerDay"], 12);
    assert!(saved["nextRunAt"].as_i64().is_some());
    let mut fields = keys(&saved);
    fields.sort_unstable();
    assert_eq!(
        fields,
        [
            "agent",
            "anchor",
            "catchUp",
            "createdAt",
            "createdBy",
            "day",
            "effort",
            "enabled",
            "id",
            "maxRunsPerDay",
            "model",
            "nextRunAt",
            "overlap",
            "permissionMode",
            "projectId",
            "prompt",
            "runs",
            "runsOnDay",
            "title",
            "turnedOn",
            "via",
            "webhook",
            "when",
            "worktree"
        ]
    );
    assert_eq!(saved["turnedOn"]["from"], "settings");
    let changed = call(
        &s.api,
        "wb_schedule_save",
        json!({ "scheduleId": saved["id"], "schedule": { "projectId": project["id"], "prompt": "Triage", "agent": "codex",
                "permissionMode": "plan", "via": "nexus", "enabled": false, "when": { "kind": "manual" } } }),
    )
    .await;
    assert_eq!(
        (changed["id"].clone(), changed["agent"].clone()),
        (saved["id"].clone(), json!("codex"))
    );
    assert_eq!(changed["nextRunAt"], Value::Null);
    let list = call(&s.api, "wb_schedules", json!({})).await;
    assert_eq!(list, json!([changed]));
    assert!(!list.to_string().contains("token"));
    call(&s.api, "wb_schedule_delete", json!({ "scheduleId": saved["id"] })).await;
    assert_eq!(call(&s.api, "wb_schedules", json!({})).await, json!([]));
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A project's commands go in and come back over the wire as contract.ts's `ProjectScript` list, in their order; a
/// refused list leaves the saved one as it was, and closing the project takes them away.
#[tokio::test]
async fn project_commands_are_kept_per_project_over_the_wire() {
    let s = setup("scripts");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let p = project["id"].clone();
    assert_eq!(
        call(&s.api, "wb_project_scripts", json!({ "projectId": p })).await,
        json!([])
    );
    let scripts = json!([
        { "id": "test", "name": " Test ", "command": "cargo test\n", "shortcut": "Mod+Alt+KeyT" },
        { "id": "dev", "name": "Dev server", "command": "npm run dev" },
    ]);
    let saved = call(
        &s.api,
        "wb_project_scripts_set",
        json!({ "projectId": p, "scripts": scripts }),
    )
    .await;
    let expected = json!([
        { "id": "test", "name": "Test", "command": "cargo test", "shortcut": "Mod+Alt+KeyT" },
        { "id": "dev", "name": "Dev server", "command": "npm run dev" },
    ]);
    assert_eq!(saved, expected);
    assert_eq!(
        call(&s.api, "wb_project_scripts", json!({ "projectId": p })).await,
        expected
    );

    let clash = json!([
        { "id": "a", "name": "A", "command": "ls", "shortcut": "Mod+Alt+KeyL" },
        { "id": "b", "name": "B", "command": "pwd", "shortcut": "Mod+Alt+KeyL" },
    ]);
    let refused = s
        .api
        .call("wb_project_scripts_set", json!({ "projectId": p, "scripts": clash }))
        .await
        .err()
        .unwrap_or_default();
    assert_eq!(refused, "“B” and “A” have the same key.");
    assert_eq!(
        call(&s.api, "wb_project_scripts", json!({ "projectId": p })).await,
        expected
    );
    let gone = s
        .api
        .call(
            "wb_project_scripts_set",
            json!({ "projectId": "no-such-project", "scripts": [] }),
        )
        .await
        .err()
        .unwrap_or_default();
    assert_eq!(gone, "That project is no longer open.");

    call(&s.api, "wb_project_remove", json!({ "projectId": p })).await;
    let again = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    assert_eq!(
        call(&s.api, "wb_project_scripts", json!({ "projectId": again["id"] })).await,
        json!([])
    );
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A server set up from the app runs the saved setup of the project at the folder there. A folder that is not there is
/// refused.
#[cfg(unix)]
#[tokio::test]
async fn the_host_runs_the_saved_setup_of_the_folder_s_project() {
    let s = setup("folder-setup-run");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let p = project["id"].clone();
    call(
        &s.api,
        "wb_project_setup_set",
        json!({ "projectId": p, "script": "echo ran; exit 3" }),
    )
    .await;
    let run = call(&s.api, "wb_folder_setup_run", json!({ "folder": s.repo })).await;
    assert_eq!(run["exitCode"], json!(3));
    assert!(run["log"].as_str().is_some_and(|log| log.contains("ran")), "{run}");
    let missing = s
        .api
        .call("wb_folder_setup_run", json!({ "folder": s.root.join("gone") }))
        .await
        .err()
        .unwrap_or_default();
    assert!(missing.starts_with("No folder at"), "{missing}");
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A new session that does not say gets subsessions from the computer's switch, on by default, never from its
/// project's saved flag. One that says keeps its own choice.
#[tokio::test]
async fn a_new_session_gets_subsessions_from_the_computers_switch_not_its_project() {
    let s = setup("subsessions-switch");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let p = project["id"].clone();
    async fn create(api: &Api, project: &Value, orchestration: Option<bool>) -> bool {
        let mut args = json!({
            "projectId": project, "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "hi", "images": [], "worktree": null,
        });
        if let Some(on) = orchestration {
            args["orchestration"] = json!(on);
        }
        let created = call(api, "wb_thread_create", args).await;
        created["orchestration"].as_bool().unwrap_or(false)
    }

    // The project's flag is off, as every project's is until set: the computer's switch, on, decides.
    assert_eq!(project.get("orchestration"), None);
    assert!(create(&s.api, &p, None).await, "on by default");
    assert!(
        !create(&s.api, &p, Some(false)).await,
        "a start that says keeps its choice"
    );

    // The person turned subsessions off on this computer; the project's old flag, on, is not read.
    call(
        &s.api,
        "wb_project_orchestration_set",
        json!({ "projectId": p, "on": true }),
    )
    .await;
    s.api.workbench().set_subsessions(nexus_workbench::Subsessions {
        on: false,
        ..Default::default()
    });
    assert!(!create(&s.api, &p, None).await, "off on this computer");
    assert!(
        create(&s.api, &p, Some(true)).await,
        "a start that says keeps its choice"
    );
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// `wb_project_update` pins and archives a project over the wire as contract.ts's `Project` says: each field only when
/// set, one change at a time, pushed to the app in `wb:projects`. The core says so in its features.
#[tokio::test]
async fn a_project_is_pinned_and_archived_over_the_wire() {
    let s = setup("project-update");
    let overview = call(&s.api, "wb_overview", json!({})).await;
    assert!(
        overview["features"]
            .as_array()
            .is_some_and(|features| features.contains(&json!("project-pin-archive")))
    );
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let p = project["id"].clone();
    assert_eq!((project.get("pinned"), project.get("archived")), (None, None));

    let pinned = call(&s.api, "wb_project_update", json!({ "projectId": p, "pinned": true })).await;
    assert_eq!((pinned["pinned"].clone(), pinned.get("archived")), (json!(true), None));
    let archived = call(&s.api, "wb_project_update", json!({ "projectId": p, "archived": true })).await;
    assert_eq!(
        (archived["pinned"].clone(), archived["archived"].clone()),
        (json!(true), json!(true)),
        "a field left out stays"
    );
    let pushed: Vec<Value> = s
        .host
        .emitted
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .map(|emit| serde_json::to_value(Push::new(emit)).unwrap_or_default())
        .filter(|push| push["event"] == "wb:projects")
        .collect();
    assert_eq!(pushed.last().map(|push| push["payload"][0].clone()), Some(archived));
    let overview = call(&s.api, "wb_overview", json!({})).await;
    assert_eq!(overview["projects"][0]["archived"], json!(true), "still listed");

    let back = call(
        &s.api,
        "wb_project_update",
        json!({ "projectId": p, "pinned": false, "archived": false }),
    )
    .await;
    assert_eq!((back.get("pinned"), back.get("archived")), (None, None));
    let gone = s
        .api
        .call(
            "wb_project_update",
            json!({ "projectId": "no-such-project", "pinned": true }),
        )
        .await
        .err()
        .unwrap_or_default();
    assert_eq!(gone, "That project is no longer open.");
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// `wb_project_rename` names the project in the list, trimmed, and pushes the list; the folder keeps its name. A blank
/// name is refused and changes nothing.
#[tokio::test]
async fn a_project_is_renamed_over_the_wire() {
    let s = setup("project-rename");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let p = project["id"].clone();
    let path = project["path"].clone();

    let renamed = call(
        &s.api,
        "wb_project_rename",
        json!({ "projectId": p, "name": "  Web app " }),
    )
    .await;
    assert_eq!(
        (renamed["name"].clone(), renamed["path"].clone()),
        (json!("Web app"), path)
    );
    let pushed: Vec<Value> = s
        .host
        .emitted
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .map(|emit| serde_json::to_value(Push::new(emit)).unwrap_or_default())
        .filter(|push| push["event"] == "wb:projects")
        .collect();
    assert_eq!(pushed.last().map(|push| push["payload"][0].clone()), Some(renamed));

    let blank = s
        .api
        .call("wb_project_rename", json!({ "projectId": p, "name": "   " }))
        .await
        .err()
        .unwrap_or_default();
    assert_eq!(blank, "A project needs a name.");
    let overview = call(&s.api, "wb_overview", json!({})).await;
    assert_eq!(overview["projects"][0]["name"], json!("Web app"));
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A folder the person adds in the app (`own`) and the empty workspace start trusted for their own settings. A folder
/// an agent's tool adds keeps the question, and adding a folder again never undoes Don't trust.
#[tokio::test]
async fn the_persons_own_projects_start_trusted() {
    let s = setup("own-trust");
    let trusted = |project: &Value| {
        let id = project["id"].as_str().unwrap_or_default().to_string();
        let api = &s.api;
        async move { call(api, "wb_project_claude_trust", json!({ "projectId": id })).await["trusted"].clone() }
    };
    let by_tool = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    assert_eq!(trusted(&by_tool).await, Value::Null);

    let mine = s.root.join("mine");
    std::fs::create_dir_all(&mine).unwrap_or_else(|e| panic!("{e}"));
    let own = call(&s.api, "wb_project_add", json!({ "path": mine, "own": true })).await;
    assert_eq!(trusted(&own).await, json!(true));

    let default = call(&s.api, "wb_project_default", json!({})).await;
    assert_eq!(trusted(&default).await, json!(true));

    let id = by_tool["id"].clone();
    call(
        &s.api,
        "wb_project_claude_trust_set",
        json!({ "projectId": id, "trusted": false }),
    )
    .await;
    let again = call(&s.api, "wb_project_add", json!({ "path": s.repo, "own": true })).await;
    assert_eq!(trusted(&again).await, json!(false));
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// `wb_project_clone` clones into the chosen folder under the machine's home, opens the clone as a project, and stops
/// answering its progress once it ends.
#[tokio::test]
async fn a_cloned_repository_opens_as_a_project() {
    let s = setup("clone");
    let git = |args: &[&str]| {
        let out = nexus_workbench::process::command("git")
            .arg("-C")
            .arg(&s.repo)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    git(&["init", "--quiet", "--initial-branch", "main"]);
    git(&["commit", "--quiet", "--allow-empty", "-m", "one"]);
    // A real file URL: `file:///C:/...` on Windows, where `file://C:\...` names no repository.
    let source = url::Url::from_file_path(&s.repo)
        .unwrap_or_else(|()| panic!("not absolute: {}", s.repo.display()))
        .to_string();
    let args = json!({ "source": source, "parent": "~/code", "requestId": "c1" });
    let project = call(&s.api, "wb_project_clone", args.clone()).await;
    let dest = s.root.join("home").join("code").join("repo");
    assert_eq!(project["path"], dest.to_string_lossy().as_ref());
    assert_eq!(project["branch"], "main");
    assert!(dest.join(".git").is_dir());
    let progress = call(&s.api, "wb_project_clone_progress", json!({ "requestId": "c1" })).await;
    assert_eq!(progress, Value::Null);
    // The folder is taken now: a second clone into it is refused, and the first is left as it is.
    let again = s.api.call("wb_project_clone", args).await.err().unwrap_or_default();
    assert!(again.contains("already exists"), "{again}");
    assert!(dest.join(".git").is_dir());
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// `wb_start_resolve` reads the machine, the project's folder and its settings, and starts nothing.
#[tokio::test]
async fn a_start_resolves_from_the_project_and_names_what_it_refuses() {
    let s = setup("start-resolve");
    let git = |args: &[&str]| {
        let out = nexus_workbench::process::command("git")
            .arg("-C")
            .arg(&s.repo)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .expect("git runs");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    git(&["init", "--quiet", "--initial-branch", "main"]);
    git(&["commit", "--quiet", "--allow-empty", "-m", "one"]);
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let id = &project["id"];
    let defaults = json!({ "projectId": id, "defaults": { "mode": "plan" } });
    call(&s.api, "wb_project_defaults_set", defaults).await;

    let args = json!({
        "intent": { "project": id, "text": "hi", "worktree": true },
        "person": { "picks": { "mode": "acceptEdits", "models": { "claude": { "model": "opus" } } } },
    });
    let start = call(&s.api, "wb_start_resolve", args).await["start"].take();
    assert_eq!(
        start["where"],
        json!({ "value": { "kind": "local" }, "from": "default" })
    );
    assert_eq!(start["mode"], json!({ "value": "plan", "from": "project" }));
    assert_eq!(start["model"], json!({ "value": "opus", "from": "person" }));
    assert_eq!(start["worktree"], json!({ "value": true, "from": "asked" }));
    assert_eq!(start["base"]["value"], "main");

    // This machine has no Codex.
    let args = json!({ "intent": { "project": id, "text": "hi", "agent": "codex" } });
    let refused = call(&s.api, "wb_start_resolve", args).await["refused"].take();
    assert_eq!(refused["code"], "start_refused");
    assert_eq!(refused["param"], "agent");
    assert!(s.api.workbench().threads().expect("sessions").is_empty());
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A session with no project works in a folder that the engine makes, and no app sees that folder as a project. A
/// person's own repository with the folder's name is left alone.
#[tokio::test]
async fn a_session_starts_with_no_project() {
    use nexus_protocol::args::WatchSessionsArgs;
    use nexus_protocol::start::{CreateSessionArgs, StartIntent};
    use nexus_workbench::start_resolver::NotStarted;

    let s = setup("start-no-project");
    let intent = |asks: Value| {
        let mut intent = json!({ "text": "Plan the trip" });
        for (name, ask) in asks.as_object().expect("fields") {
            intent[name] = ask.clone();
        }
        intent
    };
    let resolve = async |asks: Value| {
        let intent: StartIntent = serde_json::from_value(intent(asks)).expect("an intent");
        s.api.resolve_session_start(&intent).await
    };
    let shown = resolve(json!({})).await.expect("resolved");
    assert_eq!((shown.start.worktree.value, shown.choices.base.len()), (false, 0));
    assert!(!s.root.join("home/nexus").exists(), "a preview makes nothing");
    let refused = resolve(json!({ "worktree": true })).await.expect_err("no repository");
    let NotStarted::Refused(refused) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(refused.param.as_deref(), Some("worktree"));

    let create = async |key: &str| {
        let args = intent(json!({ "idempotencyKey": key }));
        let args: CreateSessionArgs = serde_json::from_value(args).expect("arguments");
        s.api.create_session(args).await.expect("started").session
    };
    let first = create("k-1").await;
    assert!(s.root.join("home/nexus").is_dir());
    let place = serde_json::from_value(json!({ "kind": "local" })).expect("a place");
    let project_of = |session: &str| {
        let row = s
            .api
            .workbench()
            .session_now(session, &place)
            .expect("read")
            .expect("a session")
            .row;
        row.project
    };
    assert_eq!(project_of(&first), None);
    let rows = s
        .api
        .workbench()
        .every_session_row(&WatchSessionsArgs::default(), &place, Vec::new())
        .expect("rows");
    assert_eq!(rows.iter().map(|row| &row.project).collect::<Vec<_>>(), [&None]);
    assert!(s.api.workbench().listed_projects().expect("projects").is_empty());

    // The person's own repository is there now.
    let config = s.root.join("home/nexus/.git/config");
    std::fs::create_dir_all(config.parent().expect("a folder")).expect("a folder");
    std::fs::write(config.with_file_name("HEAD"), "ref: refs/heads/main\n").expect("a file");
    std::fs::write(config, "[remote \"origin\"]\n\turl = git@github.com:acme/nexus.git\n").expect("a file");
    let listed = s.api.workbench().listed_projects().expect("projects");
    assert_eq!(listed[0].repositories, ["github.com/acme/nexus"]);
    let second = create("k-2").await;
    assert_eq!(project_of(&second), None);
    assert!(s.root.join("home/nexus-sessions").is_dir());
    assert_eq!(project_of(&first).as_ref(), Some(&listed[0].id));
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The protocol's `createSession` starts what `resolveSessionStart` shows, with a file sent before the session existed.
#[tokio::test]
async fn a_session_starts_as_its_preview_says_and_once_for_its_key() {
    use nexus_protocol::args::UploadAttachmentArgs;
    use nexus_protocol::start::{CreateSessionArgs, StartIntent};
    use nexus_workbench::start_resolver::NotStarted;

    let s = setup("start-create");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let upload: UploadAttachmentArgs = serde_json::from_value(json!({
        "upload": "u-1", "name": "notes.txt", "mediaType": "text/plain", "data": "bm90ZXM=", "done": true,
        "idempotencyKey": "u-1-1",
    }))
    .expect("an upload");
    let notes = s.api.upload_attachment(upload).await.expect("sent").expect("its id");
    let intent = json!({ "project": project["id"], "text": "Read it", "mode": "plan", "attachments": [notes] });
    let shown: StartIntent = serde_json::from_value(intent.clone()).expect("an intent");
    let preview = s.api.resolve_session_start(&shown).await.expect("resolved");
    let (shown, account) = (preview.start, preview.account.expect("an account"));

    // The person saw the start of one organization, and another one is signed in when they send.
    s.api.workbench().set_scope("gw|other");
    let mut args = intent.clone();
    args["account"] = account.clone().into();
    args["idempotencyKey"] = "k-0".into();
    let args: CreateSessionArgs = serde_json::from_value(args).expect("arguments");
    let refused = s.api.create_session(args).await.expect_err("another account");
    let NotStarted::Refused(refused) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(refused.param.as_deref(), Some("account"));
    s.api.workbench().set_scope("gw|org");
    assert!(s.api.workbench().threads().expect("sessions").is_empty());

    let create = async || {
        let mut args = intent.clone();
        args["account"] = account.clone().into();
        args["idempotencyKey"] = "k-1".into();
        let args: CreateSessionArgs = serde_json::from_value(args).expect("arguments");
        s.api.create_session(args).await.expect("started")
    };
    let started = create().await;
    assert_eq!(started.start, shown);
    let events = wait_for(&s.api, &started.session, |events| {
        events.iter().any(|event| event["event"]["kind"] == "user")
    })
    .await;
    let user = events
        .iter()
        .find(|event| event["event"]["kind"] == "user")
        .expect("the message");
    let text = user["event"]["text"].as_str().expect("a text");
    assert!(text.starts_with("Read it") && text.contains("notes.txt"), "{text}");
    let again = create().await;
    assert_eq!((again.session, again.turn), (started.session, started.turn));
    assert_eq!(s.api.workbench().threads().expect("sessions").len(), 1);
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Every file under `folder`, in its folders too.
fn files_under(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files.extend(files_under(&path));
        } else {
            files.push(path);
        }
    }
    files
}

/// A file sent before an incognito session existed moves into it, and its delete leaves no byte of the file.
#[tokio::test]
async fn an_incognito_session_leaves_no_upload_behind() {
    use base64::Engine;
    use nexus_protocol::args::UploadAttachmentArgs;
    use nexus_protocol::start::{CreateSessionArgs, StartIntent};

    const SECRET: &str = "incognito-upload-7d2e51";
    let s = setup("start-incognito-upload");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let data = base64::engine::general_purpose::STANDARD.encode(SECRET);
    let upload: UploadAttachmentArgs = serde_json::from_value(json!({
        "upload": "u-1", "name": "private.txt", "mediaType": "text/plain", "data": data, "done": true,
        "idempotencyKey": "u-1-1",
    }))
    .expect("an upload");
    let private = s.api.upload_attachment(upload).await.expect("sent").expect("its id");
    let intent = json!({
        "project": project["id"], "text": "Read it", "mode": "plan", "attachments": [private], "incognito": true,
    });
    let shown: StartIntent = serde_json::from_value(intent.clone()).expect("an intent");
    let preview = s.api.resolve_session_start(&shown).await.expect("resolved");
    let mut args = intent;
    args["account"] = preview.account.expect("an account").into();
    args["idempotencyKey"] = "k-1".into();
    let args: CreateSessionArgs = serde_json::from_value(args).expect("arguments");
    let started = s.api.create_session(args.clone()).await.expect("started");
    // A retry with the same key answers the same session, though the upload moved into it.
    let again = s.api.create_session(args).await.expect("the same start");
    assert_eq!((&again.session, &again.turn), (&started.session, &started.turn));

    let root = s.root.join("home/.nexus/attachments");
    let holding = || {
        let holds = |file: &PathBuf| {
            std::fs::read(file).is_ok_and(|bytes| bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()))
        };
        files_under(&root).into_iter().filter(holds).count()
    };
    assert_eq!(
        holding(),
        1,
        "the session's own file, and no copy left where it was sent"
    );
    call(&s.api, "wb_thread_delete", json!({ "threadId": started.session })).await;
    assert_eq!(holding(), 0);
    assert_eq!(files_under(&root), Vec::<PathBuf>::new());
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn a_local_first_message_cannot_be_created_in_a_new_account_scope() {
    const LOCAL_SCOPE: &str = "|";

    let s = setup("create-wrong-scope");
    let workbench = s.api.workbench();
    workbench.set_scope(LOCAL_SCOPE);
    let project = workbench.add_project(&s.root).expect("add a project");
    workbench.set_scope("https://gateway.example|new-account");
    let error = s
        .api
        .call(
            "wb_thread_create_bound",
            json!({
                "projectId": project.id,
                "agent": "claude",
                "permissionMode": "default",
                "via": "subscription",
                "text": "This prompt belongs to a local session",
                "images": [],
                "source": {"scope": LOCAL_SCOPE, "identity": null},
            }),
        )
        .await
        .expect_err("the new account must never receive the original draft");
    assert_eq!(error, "The account changed before the session could start.");
    assert!(workbench.threads().expect("account sessions").is_empty());
    workbench.set_scope(LOCAL_SCOPE);
    assert!(workbench.threads().expect("local sessions").is_empty());
}

/// A voice call's end-of-call card goes in the session's log as a typed `voiceCall` event, and reads back the same
/// once the store is opened again; a call where nothing was said writes nothing.
#[tokio::test]
async fn a_voice_calls_card_is_kept_in_the_sessions_log() {
    use nexus_workbench::event::{VoiceCall, VoiceLine, VoiceSide};

    let s = setup("voice-call");
    let project = call(&s.api, "wb_project_add", json!({ "path": s.repo })).await;
    let created = call(
        &s.api,
        "wb_thread_create",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "hi", "images": [], "worktree": null,
        }),
    )
    .await;
    let id = created["id"].as_str().unwrap_or_default().to_string();
    let card = VoiceCall {
        started_at: 1_000,
        length: "40 s".into(),
        line: "40 s · 1 question".into(),
        acted: false,
        done: vec!["Asked: Run the tests.".into()],
        turns: vec![
            VoiceLine {
                who: VoiceSide::You,
                text: "Run the tests.".into(),
                at: 1_000,
            },
            VoiceLine {
                who: VoiceSide::Nexus,
                text: "All tests pass.".into(),
                at: 9_000,
            },
        ],
    };
    let answer = call(&s.api, "wb_voice_call", json!({ "threadId": id, "call": card })).await;
    assert_eq!(answer, Value::Null);
    let empty = VoiceCall {
        turns: Vec::new(),
        ..card.clone()
    };
    let refused = s
        .api
        .call("wb_voice_call", json!({ "threadId": id, "call": empty }))
        .await;
    assert!(refused.is_err(), "nothing said, no card");
    let missing = s
        .api
        .call("wb_voice_call", json!({ "threadId": "missing", "call": card }))
        .await;
    assert!(missing.is_err(), "no session, no card");
    s.api.workbench().shutdown().await;

    // Opened again: the card reads back as it was written.
    let store = Store::open(&s.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let config = Config {
        scope: "gw|org".into(),
        shell: nexus_workbench::process::Shell::sh(),
        ..Config::default()
    };
    let workbench = Workbench::new(store, s.host.clone(), config).unwrap_or_else(|e| panic!("{e}"));
    let api = Api::new(workbench, s.machine.clone());
    let events = call(&api, "wb_thread_events", json!({ "threadId": id, "afterSeq": 0 })).await;
    let events: Vec<StoredEvent> = serde_json::from_value(events).unwrap_or_else(|e| panic!("{e}"));
    let calls: Vec<&VoiceCall> = events
        .iter()
        .filter_map(|stored| match &stored.event {
            WbEvent::VoiceCall(call) => Some(call),
            _ => None,
        })
        .collect();
    assert_eq!(calls, [&card], "one card, as written");
    api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A read by an id this host does not have answered an empty session, so the app showed "Nothing in this session
/// yet" for a session it had asked for by the wrong id. It says the session is not here.
#[tokio::test]
async fn a_read_of_a_session_this_host_does_not_have_says_so() {
    let s = setup("unknown-read");
    for (name, args) in [
        ("wb_thread_page", json!({ "threadId": "cs_1", "limit": 10 })),
        ("wb_thread_events", json!({ "threadId": "cs_1", "afterSeq": 0 })),
    ] {
        let error = s.api.call(name, args).await.expect_err(name).to_string();
        assert!(error.contains("No such session: cs_1."), "{name}: {error}");
    }
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A host that stopped before its clones' history arrived fetches it at the next start: of the primary in a project
/// folder, and of the other repository. The project is the folder, so neither is a project of its own.
#[tokio::test]
async fn a_restarted_machine_fetches_the_history_of_each_repository_of_its_project() {
    let s = setup("history-again");
    let git = |folder: &Path, args: &[&str]| {
        let out = nexus_workbench::process::command("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(folder)
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let origin = s.root.join("origin");
    std::fs::create_dir_all(&origin).unwrap_or_else(|e| panic!("{e}"));
    git(&origin, &["init", "-q", "-b", "main"]);
    for message in ["first", "second"] {
        git(&origin, &["commit", "-q", "--allow-empty", "-m", message]);
    }
    let folder = s.machine.home.join("Acme");
    std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
    let url = format!("file://{}", origin.display());
    let clones = ["web", "api"].map(|name| {
        git(&folder, &["clone", "-q", "--depth=1", &url, name]);
        folder.join(name)
    });
    let shallow = |clone: &Path| git(clone, &["rev-parse", "--is-shallow-repository"]) == "true";
    assert!(clones.iter().all(|clone| shallow(clone)));

    let project = call(&s.api, "wb_project_add", json!({ "path": folder })).await;
    let file = s.root.join("host/setup.json");
    std::fs::create_dir_all(s.root.join("host")).unwrap_or_else(|e| panic!("{e}"));
    let saved = json!({ "repo": "acme/web", "state": "ready", "path": clones[0], "siblings": [clones[1]],
        "projectId": project["id"], "cloned": true });
    std::fs::write(&file, saved.to_string()).unwrap_or_else(|e| panic!("{e}"));
    s.api.set_cloud_project_folder(Some("Acme".into()));
    let token = Arc::new(Withdrawn(Default::default()));
    s.api.begin_cloud_setup("acme/web".into(), Vec::new(), file, token);

    for _ in 0..200 {
        if !clones.iter().any(|clone| shallow(clone)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let left: Vec<_> = clones.iter().filter(|clone| shallow(clone)).collect();
    assert!(left.is_empty(), "their history did not arrive: {left:?}");
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A git that reads every GitHub repository from `github`.
#[cfg(unix)]
fn stand_in_git(github: &Path) -> String {
    let bin = github.join("bin");
    std::fs::create_dir_all(&bin).unwrap_or_else(|e| panic!("{e}"));
    let real = std::env::var_os("PATH")
        .and_then(|path| {
            std::env::split_paths(&path)
                .map(|dir| dir.join("git"))
                .find(|git| git.is_file())
        })
        .unwrap_or_else(|| panic!("no git"));
    let script = format!(
        "#!/bin/sh\nexec '{}' -c 'url.file://{}/.insteadOf=https://github.com/' \"$@\"\n",
        real.display(),
        github.display()
    );
    // Written by another process, so no handle of this one is open when it runs.
    let written = nexus_workbench::process::command("sh")
        .args(["-c", "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"", "sh", &script])
        .arg(bin.join("git"))
        .status()
        .is_ok_and(|status| status.success());
    assert!(written);
    format!("{}:/usr/bin:/bin", bin.display())
}

/// A machine that fetches its project's other repositories later fetches the one that a new session's first message
/// names with "@", without a call from the agent, and tells the agent so. One that is not named stays away.
#[cfg(unix)]
#[tokio::test]
async fn a_new_sessions_first_message_fetches_the_repository_it_names() {
    let s = setup("named-repository");
    let github = s.root.join("github");
    let origin = github.join("acme/api.git");
    let git = |args: &[&str]| {
        let done = nexus_workbench::process::command("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .arg(&origin)
            .status()
            .is_ok_and(|status| status.success());
        assert!(done, "git {args:?}");
    };
    std::fs::create_dir_all(&origin).unwrap_or_else(|e| panic!("{e}"));
    git(&["init", "-q", "--bare", "-b", "main"]);
    let seed = s.root.join("seed");
    let in_seed = |args: &[&str]| {
        let done = nexus_workbench::process::command("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(&seed)
            .status()
            .is_ok_and(|status| status.success());
        assert!(done, "git {args:?}");
    };
    std::fs::create_dir_all(&seed).unwrap_or_else(|e| panic!("{e}"));
    in_seed(&["init", "-q", "-b", "main"]);
    in_seed(&["commit", "-q", "--allow-empty", "-m", "first"]);
    in_seed(&["push", "-q", origin.to_str().unwrap_or_default(), "main"]);
    *s.machine.path.lock().unwrap_or_else(|p| p.into_inner()) = Some(stand_in_git(&github));

    let folder = s.machine.home.join("Acme");
    std::fs::create_dir_all(folder.join("web/.git")).unwrap_or_else(|e| panic!("{e}"));
    let project = call(&s.api, "wb_project_add", json!({ "path": folder })).await;
    let file = s.root.join("host/setup.json");
    std::fs::create_dir_all(s.root.join("host")).unwrap_or_else(|e| panic!("{e}"));
    let saved = json!({ "repo": "acme/web", "state": "ready", "path": folder, "projectId": project["id"],
        "cloned": true });
    std::fs::write(&file, saved.to_string()).unwrap_or_else(|e| panic!("{e}"));
    let token = Arc::new(Withdrawn(Default::default()));
    let siblings = ["api", "docs"]
        .map(|name| nexus_workbench::cloud_setup::Sibling {
            repo: format!("acme/{name}"),
            token: token.clone(),
            checkout: nexus_workbench::cloud_setup::Checkout {
                folder: Some(name.into()),
                branch: None,
            },
        })
        .into();
    s.api.set_cloud_project_folder(Some("Acme".into()));
    s.api.set_cloud_setup_fetch_later(true);
    s.api.begin_cloud_setup("acme/web".into(), siblings, file, token);

    let thread = create_on(&s, &project, "Fix the route in @api/src", false).await;
    let id = thread["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s.api, &id, |events| turn_ends(events).len() == 1).await;
    for _ in 0..200 {
        if folder.join("api/.git").is_dir() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(folder.join("api/.git").is_dir(), "the named repository did not arrive");
    assert!(!folder.join("docs").exists(), "one that is not named stays away");
    let prompts: String = std::fs::read_dir(&s.host.memory)
        .unwrap_or_else(|e| panic!("{e}"))
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".prompts"))
        .map(|entry| std::fs::read_to_string(entry.path()).unwrap_or_default())
        .collect();
    assert!(
        prompts.contains("Nexus fetches `api/` now"),
        "the agent is told: {prompts}"
    );
    s.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
