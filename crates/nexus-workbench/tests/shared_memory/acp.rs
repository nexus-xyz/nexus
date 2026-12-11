use nexus_agent_memory::{Repository, Scope, Sharing, Source, Store};
use nexus_workbench::event::{PermissionMode, SessionAgent, Via};
use nexus_workbench::mcp_servers::{AppServers, SessionMcp};
use serde_json::{Value, json};

use super::support::{Setup, answered, new_root, root, setup_with, until_stopped};

const NOTE: &str = "Follow the blue fixture";
const GUIDE: &str = "# Nexus Shared memory";
const INDEX: &str = "<nexus-shared-memory>";

#[tokio::test]
async fn antigravity_appends_memory_on_new_and_load() {
    check_startup(SessionAgent::Antigravity, "recall").await;
}

#[cfg(feature = "grok")]
#[tokio::test]
async fn grok_sends_qualified_memory_on_new_only() {
    check_startup(SessionAgent::Grok, "nexus__recall").await;
}

#[cfg(feature = "opencode")]
#[tokio::test]
async fn opencode_loads_memory_from_a_store_owned_instruction_file() {
    check_startup(SessionAgent::Opencode, "nexus_recall").await;
}

#[cfg(feature = "opencode")]
#[tokio::test]
async fn opencode_reads_the_cloud_copy_with_read_only_guidance() {
    let s = setup("opencode-cloud-memory");
    install_copy(&s);

    root(&s, request(&s, SessionAgent::Opencode)).await;
    let prompt = startup(&s, SessionAgent::Opencode);
    assert_present(&prompt, "nexus_recall");
    assert!(prompt.contains("This cloud session has a read-only copy"), "{prompt}");
    assert!(prompt.contains("Cloud sessions can't save notes yet"), "{prompt}");
    assert!(!prompt.contains("before confirming that it was saved"), "{prompt}");
    cleanup(s).await;
}

#[tokio::test]
async fn antigravity_with_a_cloud_copy_needs_the_builtin_server() {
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
}

#[tokio::test]
async fn antigravity_review_reads_only_repository_memory() {
    let s = setup("antigravity-review-memory");
    let store = Store::new(s.root.join("shared-memory"));
    seed(&store);
    let mut request = request(&s, SessionAgent::Antigravity);
    request.worktree = Some(super::review_worktree(&s));
    let repository = Repository::discover(&s.root.join("repo")).expect("fixture repository");
    let repo_note = "Review the green fixture";
    store
        .remember(repository.scope(), Source::Person, repo_note)
        .expect("save repository note");
    let reviewed = root(&s, request).await;

    let prompt = startup(&s, SessionAgent::Antigravity);
    assert!(prompt.contains(INDEX) && prompt.contains(repo_note), "{prompt}");
    assert!(!prompt.contains(NOTE), "{prompt}");
    let launches = super::support::launches_of(&s, &reviewed.id);
    assert_eq!(
        launches.last().expect("review launch").memory_sharing,
        Sharing::Repository
    );
    cleanup(s).await;
}

#[cfg(feature = "grok")]
#[tokio::test]
async fn grok_resume_with_memory_off_ignores_the_old_index() {
    let s = setup("grok-resume-memory-off");
    seed(&Store::new(s.root.join("shared-memory")));
    let agent = SessionAgent::Grok;
    let old_memory = root(&s, request(&s, agent)).await;
    assert_present(&startup(&s, agent), "nexus__recall");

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

async fn check_startup(agent: SessionAgent, recall: &str) {
    let s = setup(agent.as_str());
    let memory = Store::new(s.root.join("shared-memory"));
    seed(&memory);

    let started = root(&s, request(&s, agent)).await;
    assert_present(&startup(&s, agent), recall);

    let opens_with_metadata = match agent {
        SessionAgent::Antigravity => true,
        #[cfg(feature = "grok")]
        SessionAgent::Grok => true,
        #[cfg(feature = "opencode")]
        SessionAgent::Opencode => false,
        SessionAgent::Claude | SessionAgent::Codex | SessionAgent::Nexus => panic!("expected an ACP agent"),
    };
    if opens_with_metadata {
        s.workbench.stop(&started.id).expect("stop fake agent");
        until_stopped(&s.workbench, &started.id).await;
        s.workbench.send(&started.id, "again").await.expect("resume fake agent");
        answered(&s.workbench, &started.id, "again").await;
        let loads = std::fs::read_to_string(s.host.memory.join("loads")).expect("captured ACP session/load");
        assert_eq!(loads.lines().count(), 1);
        if agent == SessionAgent::Antigravity {
            assert_present(&startup(&s, agent), recall);
        } else {
            assert!(last_record(&s, "session-meta").get("rules").is_none());
        }
    }

    s.workbench
        .set_memory_sharing(&s.project, Sharing::Off)
        .expect("turn off project memory");
    root(&s, request(&s, agent)).await;
    assert_absent(&startup(&s, agent));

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
        SessionAgent::Claude | SessionAgent::Codex | SessionAgent::Nexus => panic!("expected an ACP agent"),
    }
}

fn last_record(s: &Setup, file: &str) -> Value {
    let log = std::fs::read_to_string(s.host.memory.join(file)).expect("read fake agent log");
    serde_json::from_str(log.lines().last().expect("last fake agent record")).expect("parse fake agent record")
}

fn assert_present(prompt: &str, recall: &str) {
    let (guide, index) = prompt.split_once(INDEX).expect("startup index");
    assert!(
        guide.contains(GUIDE) && guide.contains(&format!("`{recall}`")),
        "{guide}"
    );
    assert!(!guide.contains("ToolSearch"), "{guide}");
    assert!(index.contains(NOTE), "{index}");
    assert!(index.contains(&format!("Use `{recall}` with a query")), "{index}");
}

fn assert_absent(prompt: &str) {
    assert!(!prompt.contains(GUIDE) && !prompt.contains(INDEX), "{prompt}");
}

async fn cleanup(s: Setup) {
    s.workbench.shutdown().await;
    std::fs::remove_dir_all(s.root).expect("remove fixture");
}
