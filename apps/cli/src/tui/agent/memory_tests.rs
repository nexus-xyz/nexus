use super::*;
use crate::tui::agent::{specs as agent_specs, system_prompt, tools::replay};
use nexus_agent_memory::{
    Scope, Source, Store,
    tools::{CLOUD_REFUSAL, COPY_ENV, PERSONAL_REFUSAL, ROOT_ENV},
};

pub(in crate::tui::agent) struct Fixture {
    root: std::path::PathBuf,
    pub store: Store,
}

impl Fixture {
    pub fn new() -> Self {
        let root = std::env::temp_dir().join(format!("nexus-agent-memory-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temporary workspace");
        let store = Store::new(root.join("memory"));
        Self { root, store }
    }

    pub fn workspace(&self) -> &Path {
        &self.root
    }

    pub fn load(&self, sharing: &str, copy: bool) -> Option<Session> {
        load(
            Host::Desktop,
            self.workspace(),
            Some("desktop-thread"),
            &|name| match name {
                AGENT_ENV => Some(AGENT.into()),
                ROOT_ENV => Some(self.store.root().to_str().expect("UTF-8 store path").into()),
                SHARING_ENV => Some(sharing.into()),
                COPY_ENV if copy => Some("1".into()),
                _ => None,
            },
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn offered(session: Option<&Session>) -> Vec<String> {
    agent_specs(None, session)
        .as_array()
        .expect("tool list")
        .iter()
        .filter_map(|spec| spec["function"]["name"].as_str())
        .filter(|name| tools::NAMES.contains(name))
        .map(String::from)
        .collect()
}

#[test]
fn tool_list_and_index_follow_the_store_and_sharing_switches() {
    let fixture = Fixture::new();
    let disabled = fixture.load("shared", false);
    assert!(offered(disabled.as_ref()).is_empty());
    fixture.store.set_enabled(true).expect("enabled store");
    let off = fixture.load("off", false);
    assert!(offered(off.as_ref()).is_empty());
    assert!(fixture.load("off", true).is_none());
    assert!(!system_prompt(fixture.workspace(), Host::Desktop, None, off.as_ref()).contains("<nexus-shared-memory>"));

    let session = fixture.load("shared", false).expect("local memory session");
    assert_eq!(offered(Some(&session)), tools::NAMES);
}

#[test]
fn personal_remember_uses_the_shared_refusal() {
    let fixture = Fixture::new();
    fixture.store.set_enabled(true).expect("enabled store");
    let session = fixture.load("shared", false).expect("local memory session");
    let (_, action) = run(
        &session,
        "remember",
        r#"{"text":"Private note","scope":"personal"}"#,
        &mut |_| Decision::Allow,
    )
    .expect("remember tool");
    assert!(matches!(action, Action::Called { error: true, output, .. } if output == PERSONAL_REFUSAL));
}

#[test]
fn approved_remember_saves_with_the_session_source_and_recall_reads_without_asking() {
    let fixture = Fixture::new();
    fixture.store.set_enabled(true).expect("enabled store");
    let session = fixture.load("shared", false).expect("local memory session");
    let input = r#"{"text":"Follow the local guide."}"#;
    let (saved, action) = run(&session, "remember", input, &mut |ask| {
        assert!(matches!(ask, Ask::Tool { name, .. } if name == "remember"));
        Decision::Allow
    })
    .expect("remember tool");
    assert_eq!(action, replay("remember", input, &saved));
    let (recalled, _) = run(&session, "recall", r#"{"query":"local guide"}"#, &mut |_| {
        panic!("recall asked")
    })
    .expect("recall tool");
    let recalled: Value = serde_json::from_str(&recalled).expect("recall JSON");
    assert_eq!(recalled["notes"][0]["text"], "Follow the local guide.");
    assert_eq!(
        recalled["notes"][0]["source"],
        json!({"kind": "session", "agent": "nexus", "session": "desktop-thread"})
    );
}

#[test]
fn copy_refuses_writes_even_after_approval() {
    let fixture = Fixture::new();
    fixture.store.set_enabled(true).expect("enabled store");
    let session = fixture.load("shared", true).expect("copy memory session");
    for tool in ["remember", "edit", "forget"] {
        let (_, action) = run(&session, tool, "{}", &mut |_| Decision::Allow).expect("memory write tool");
        assert!(matches!(action, Action::Called { error: true, output, .. } if output == CLOUD_REFUSAL));
    }
}

#[test]
fn startup_index_points_to_native_recall() {
    let fixture = Fixture::new();
    fixture.store.set_enabled(true).expect("enabled store");
    fixture
        .store
        .remember(Scope::Shared, Source::Person, &"A long note. ".repeat(1000))
        .expect("stored note");
    let session = fixture.load("shared", false).expect("local memory session");
    let prompt = system_prompt(fixture.workspace(), Host::Desktop, None, Some(&session));
    assert!(prompt.contains("Shared memory is on. Use the shared memory tools"));
    assert!(prompt.contains("Use `recall` with a query to find full notes"));
    assert!(!prompt.contains("Run `nexus memory list` to read full notes"));
}
