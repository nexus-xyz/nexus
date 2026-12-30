#[path = "acp/visibility.rs"]
mod visibility;

use nexus_agent_memory::{Scope, Sharing, Source, Store};
use nexus_workbench::event::{PermissionMode, SessionAgent, Via};
use nexus_workbench::mcp_servers::{AppServers, SessionMcp};
use serde_json::{Value, json};

use super::support::{Setup, answered, new_root, root, setup_with, until_stopped};

const NOTE: &str = "Follow the blue fixture";
const GUIDE: &str = "# Nexus Shared memory";
const INDEX: &str = "<nexus-shared-memory>";

#[test]
fn antigravity_appends_memory_on_new_and_load() {
    own_runtime(check_startup(SessionAgent::Antigravity, ""));
}

#[cfg(feature = "grok")]
#[test]
fn grok_sends_qualified_memory_on_new_only() {
    own_runtime(check_startup(SessionAgent::Grok, "nexus__"));
}

#[cfg(all(feature = "copilot", any(target_os = "linux", target_os = "macos")))]
#[test]
fn copilot_starts_with_the_shared_terminal_and_cleans_up_its_registry() {
    own_runtime(async {
        let s = setup_with("copilot-launch", Default::default(), true, |config| {
            nexus_workbench::Config {
                terminal: true,
                ..config
            }
        });
        let new = nexus_workbench::NewThread {
            worktree: Some(Default::default()),
            ..request(&s, SessionAgent::Copilot)
        };
        let started = root(&s, new).await;
        let worktree = started.worktree.as_ref().expect("a project worktree");
        assert_ne!(std::path::Path::new(&worktree.path), s.root.join("repo"));
        assert_eq!(started.via, Via::Subscription);
        let args = last_record(&s, "args");
        let args = args.as_array().expect("Copilot arguments");
        assert!(args.contains(&json!("--allow-tool=nexus_app(terminal_read)")));
        assert_eq!(last_record(&s, "copilot-registry"), json!({}));
        let registry = last_record(&s, "copilot-registry-path");
        let registry = std::path::Path::new(registry.as_str().expect("Copilot registry path"));
        assert!(registry.is_file());
        cleanup(s).await;
        assert!(!registry.exists());
    });
}

#[cfg(all(feature = "copilot", any(target_os = "linux", target_os = "macos")))]
#[test]
fn copilot_refuses_projects_without_express_trust_before_spawning() {
    own_runtime(async {
        use nexus_workbench::event::WbEvent;

        for declined in [false, true] {
            let s = crate::support::setup_unanswered("copilot-project-trust", Default::default());
            let repo = s.root.join("repo");
            if declined {
                s.workbench.set_claude_trust(&s.project, false).expect("decline trust");
                std::fs::write(repo.join(".mcp.json"), r#"{"mcpServers":{}}"#).expect("write project config");
            }
            let started = root(&s, request(&s, SessionAgent::Copilot)).await;
            s.wait_for_event(&started.id, |events| {
                events.iter().any(|event| {
                    matches!(&event.event, WbEvent::Error { text, .. }
                    if text.contains(repo.to_string_lossy().as_ref()) && text.contains("Trust project"))
                })
            })
            .await;
            assert!(!s.host.memory.join("args").exists(), "Copilot did not spawn");
            cleanup(s).await;
        }
    });
}

#[cfg(feature = "opencode")]
#[test]
fn opencode_loads_memory_from_a_store_owned_instruction_file() {
    own_runtime(check_startup(SessionAgent::Opencode, ""));
}

#[cfg(feature = "opencode")]
#[test]
fn opencode_reads_the_cloud_copy_with_read_only_guidance() {
    own_runtime(async {
        let s = setup("opencode-cloud-memory");
        install_copy(&s);

        root(&s, request(&s, SessionAgent::Opencode)).await;
        let prompt = startup(&s, SessionAgent::Opencode);
        assert_present(&prompt, "");
        assert!(prompt.contains("This cloud session has a read-only copy"), "{prompt}");
        assert!(prompt.contains("through their Nexus app"), "{prompt}");
        assert!(prompt.contains("at the next connect"), "{prompt}");
        cleanup(s).await;
    });
}

#[test]
fn antigravity_with_a_cloud_copy_needs_the_builtin_server() {
    own_runtime(async {
        let s = setup("antigravity-cloud-memory");
        install_copy(&s);
        for mcp in [
            SessionMcp {
                cloud_without_tools: true,
                ..Default::default()
            },
            SessionMcp {
                left_out: vec!["nexus".into()],
                ..Default::default()
            },
            SessionMcp {
                app_servers: AppServers {
                    nexus: true,
                    ..Default::default()
                },
                ..Default::default()
            },
            SessionMcp {
                servers: builtin().servers,
                ..Default::default()
            },
        ] {
            *s.host.session_mcp.lock().expect("fake server setup") = mcp;
            root(&s, request(&s, SessionAgent::Antigravity)).await;
            assert_absent(&startup(&s, SessionAgent::Antigravity));
        }
        cleanup(s).await;
    });
}

#[cfg(feature = "grok")]
#[test]
fn grok_resume_with_memory_off_ignores_the_old_index() {
    own_runtime(async {
        let s = setup("grok-resume-memory-off");
        seed(&Store::new(s.root.join("shared-memory")));
        let agent = SessionAgent::Grok;
        let old_memory = root(&s, request(&s, agent)).await;
        assert_present(&startup(&s, agent), "nexus__");

        s.workbench
            .set_memory_sharing(&s.project, Sharing::Off)
            .expect("turn off project memory");
        let no_memory = root(&s, request(&s, agent)).await;
        assert_absent(&startup(&s, agent));

        for (id, expected) in [(&old_memory.id, true), (&no_memory.id, false)] {
            s.workbench.stop(id).expect("stop Grok");
            until_stopped(&s.workbench, id).await;
            s.workbench.send(id, "again").await.expect("resume Grok");
            answered(&s.workbench, id, "again").await;

            assert!(last_record(&s, "session-meta").get("rules").is_none());
            let prompt = last_record(&s, "prompts");
            let blocks = prompt.as_array().expect("prompt blocks");
            assert_eq!(blocks.last().expect("user message")["text"], "again");
            assert_eq!(
                prompt.to_string().contains("Ignore the earlier notes index."),
                expected,
                "{prompt}"
            );
        }
        s.workbench.send(&old_memory.id, "later").await.expect("continue Grok");
        answered(&s.workbench, &old_memory.id, "later").await;
        assert!(
            !last_record(&s, "prompts")
                .to_string()
                .contains("Ignore the earlier notes index.")
        );
        cleanup(s).await;
    });
}

fn install_copy(s: &Setup) {
    let local = Store::new(s.root.join("laptop-memory"));
    seed(&local);
    let copy = local
        .cloud_notes(None, Sharing::Shared)
        .expect("read laptop memory")
        .expect("build a cloud copy");
    Store::new(s.root.join("shared-memory"))
        .install_copy(&copy)
        .expect("install cloud copy");
}

#[cfg(feature = "opencode")]
#[test]
fn opencode_reuses_a_single_memory_instruction_file_on_resume() {
    own_runtime(async {
        let s = setup("opencode-resume-file");
        seed(&Store::new(s.root.join("shared-memory")));
        let agent = SessionAgent::Opencode;
        let started = root(&s, request(&s, agent)).await;
        let config = last_record(&s, "opencode_config");
        let files = config["instructions"].as_array().expect("instruction files");
        let memory_file = files
            .iter()
            .find(|file| {
                let file = file.as_str().expect("file name");
                std::path::Path::new(file).starts_with(s.root.join("shared-memory/prompts"))
            })
            .expect("memory instruction file");
        s.host.extra.lock().expect("fake environment").insert(
            "OPENCODE_CONFIG_CONTENT".into(),
            json!({"instructions": [memory_file]}).to_string(),
        );
        resume(&s, &started.id, "again").await;
        let loads = std::fs::read_to_string(s.host.memory.join("loads")).expect("captured ACP session/load");
        assert_eq!(loads.lines().count(), 1);
        let resumed = last_record(&s, "opencode_config");
        let resumed_files = resumed["instructions"].as_array().expect("resumed instruction files");
        assert_eq!(resumed_files.iter().filter(|file| *file == memory_file).count(), 1);
        assert_present(&startup(&s, agent), "");
        cleanup(s).await;
    });
}

async fn resume(s: &Setup, id: &str, message: &str) {
    s.workbench.stop(id).expect("stop fake agent");
    until_stopped(&s.workbench, id).await;
    s.workbench.send(id, message).await.expect("resume fake agent");
    answered(&s.workbench, id, message).await;
}

async fn check_startup(agent: SessionAgent, prefix: &str) {
    let s = setup(agent.as_str());
    let memory = Store::new(s.root.join("shared-memory"));
    seed(&memory);

    let started = root(&s, request(&s, agent)).await;
    assert_present(&startup(&s, agent), prefix);

    let opens_with_metadata = match agent {
        SessionAgent::Antigravity => true,
        #[cfg(feature = "grok")]
        SessionAgent::Grok => true,
        #[cfg(feature = "opencode")]
        SessionAgent::Opencode => false,
        #[cfg(feature = "copilot")]
        SessionAgent::Copilot => panic!("agent has no test process"),
        #[cfg(feature = "vibe")]
        SessionAgent::Vibe => panic!("agent has no test process"),
        #[cfg(feature = "muse")]
        SessionAgent::Muse => panic!("agent has no test process"),
        SessionAgent::Claude | SessionAgent::Codex | SessionAgent::Nexus | SessionAgent::Acp => {
            panic!("expected an ACP agent")
        }
    };
    if opens_with_metadata {
        resume(&s, &started.id, "again").await;
        let loads = std::fs::read_to_string(s.host.memory.join("loads")).expect("captured ACP session/load");
        assert_eq!(loads.lines().count(), 1);
        if agent == SessionAgent::Antigravity {
            assert_present(&startup(&s, agent), prefix);
        } else {
            assert!(last_record(&s, "session-meta").get("rules").is_none());
        }
    }

    s.workbench
        .set_memory_sharing(&s.project, Sharing::Off)
        .expect("turn off project memory");
    root(&s, request(&s, agent)).await;
    assert_absent(&startup(&s, agent));
    if agent == SessionAgent::Antigravity {
        resume(&s, &started.id, "after memory off").await;
        let loads = std::fs::read_to_string(s.host.memory.join("loads")).expect("captured ACP session/load");
        assert_eq!(loads.lines().count(), 2);
        assert_absent(&startup(&s, agent));
    }

    s.workbench
        .set_memory_sharing(&s.project, Sharing::Shared)
        .expect("use shared notes");
    memory.set_enabled(false).expect("turn off memory");
    assert!(!memory.root().join("prompts").exists());
    root(&s, request(&s, agent)).await;
    assert_absent(&startup(&s, agent));
    cleanup(s).await;
}

fn setup(name: &str) -> Setup {
    let s = setup_with(&format!("acp-memory-{name}"), Default::default(), true, |config| {
        let fixture = config
            .worktrees
            .as_deref()
            .and_then(|worktrees| worktrees.parent())
            .expect("fixture folder");
        nexus_workbench::Config {
            memory: Some(Store::new(fixture.join("shared-memory"))),
            instructions: Some(fixture.join("instructions")),
            reviews: Some(fixture.join("reviews")),
            ..config
        }
    });
    *s.host.session_mcp.lock().expect("fake server setup") = builtin();
    *s.host.antigravity_program.lock().expect("fixture program") = Some(crate::support::fake_acp_install(&s.root));
    s.host
        .extra
        .lock()
        .expect("host environment")
        .insert("FAKE_AGY_VERSION".into(), "1.5.15".into());
    s
}

fn builtin() -> SessionMcp {
    SessionMcp {
        servers: vec![json!({"name":"nexus","command":"fixture","args":[],"env":[]})],
        app_servers: AppServers {
            nexus: true,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn seed(memory: &Store) {
    memory.set_enabled(true).expect("enable memory");
    // A long body keeps the index footer visible for testing.
    let body = format!("{NOTE}\n{}", "x".repeat(nexus_agent_memory::INJECTION_LIMIT));
    memory
        .remember(Scope::Shared, Source::Person, &body)
        .expect("save fixture note");
}

fn request(s: &Setup, agent: SessionAgent) -> nexus_workbench::NewThread {
    nexus_workbench::NewThread {
        agent,
        via: Via::Subscription,
        permission_mode: PermissionMode::Default,
        orchestration: false,
        ..new_root(&s.project, "hello")
    }
}

fn startup(s: &Setup, agent: SessionAgent) -> String {
    match agent {
        SessionAgent::Antigravity => last_record(s, "session-meta")["antigravity"]["systemPrompt"]["append"]
            .as_str()
            .expect("Antigravity's appended instructions")
            .into(),
        #[cfg(feature = "grok")]
        SessionAgent::Grok => last_record(s, "session-meta")["rules"]
            .as_str()
            .expect("Grok's rules")
            .into(),
        #[cfg(feature = "opencode")]
        SessionAgent::Opencode => {
            let config = last_record(s, "opencode_config");
            let files = config["instructions"].as_array().expect("OpenCode instruction files");
            let mut prompt = String::new();
            for file in files {
                let path = std::path::Path::new(file.as_str().expect("instruction file path"));
                let text = std::fs::read_to_string(path).expect("read OpenCode instruction file");
                if text.contains(INDEX) {
                    assert!(path.starts_with(s.root.join("shared-memory/prompts")), "{path:?}");
                }
                prompt.push_str(&text);
            }
            prompt
        }
        #[cfg(feature = "copilot")]
        SessionAgent::Copilot => panic!("agent has no test process"),
        #[cfg(feature = "vibe")]
        SessionAgent::Vibe => panic!("agent has no test process"),
        #[cfg(feature = "muse")]
        SessionAgent::Muse => panic!("agent has no test process"),
        SessionAgent::Claude | SessionAgent::Codex | SessionAgent::Nexus | SessionAgent::Acp => {
            panic!("expected an ACP agent")
        }
    }
}

fn last_record(s: &Setup, file: &str) -> Value {
    let log = std::fs::read_to_string(s.host.memory.join(file)).expect("read fake agent log");
    serde_json::from_str(log.lines().last().expect("last fake agent record")).expect("parse fake agent record")
}

fn assert_present(prompt: &str, prefix: &str) {
    let (_, memory) = prompt.split_once(GUIDE).expect("shared memory guidance");
    let (guide, index) = memory.split_once(INDEX).expect("startup index");
    assert!(guide.contains("`nexus` MCP server"), "{guide}");
    for tool in ["remember", "recall", "edit", "forget"] {
        assert!(guide.contains(&format!("`{prefix}{tool}`")), "{guide}");
    }
    assert!(!guide.contains("ToolSearch"), "{guide}");
    assert!(index.contains(NOTE), "{index}");
    assert!(index.contains(&format!("Use `{prefix}recall` with a query")), "{index}");
}

fn assert_absent(prompt: &str) {
    assert!(!prompt.contains(GUIDE) && !prompt.contains(INDEX), "{prompt}");
}

thread_local! {
    /// The fixtures that [`own_runtime`] removes once its runtime ends.
    static FIXTURES: std::cell::RefCell<Vec<std::path::PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Runs `test` on a runtime of its own, then removes the fixtures that its [`cleanup`] calls noted. The workbench's
/// tasks hold its store open until their runtime ends, and Windows deletes no open file (os error 32).
fn own_runtime(test: impl std::future::Future<Output = ()>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    runtime.block_on(test);
    drop(runtime);
    for root in FIXTURES.take() {
        std::fs::remove_dir_all(root).expect("remove fixture");
    }
}

/// Shuts the workbench down. Its fixture goes when [`own_runtime`] ends.
async fn cleanup(s: Setup) {
    s.workbench.shutdown().await;
    FIXTURES.with_borrow_mut(|fixtures| fixtures.push(s.root.clone()));
}
