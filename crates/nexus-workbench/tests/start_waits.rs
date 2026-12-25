//! What a start waits for: the agent that starts, and no other one.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_protocol::start::{Choice, ResolveSessionStartAnswer};
use nexus_workbench::agent_models::Model;
use nexus_workbench::api::{AgentInfo, Api, Machine};
use nexus_workbench::event::{SessionAgent, Usage};
use nexus_workbench::store::Store;
use nexus_workbench::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench};
use serde_json::{Value, json};

const CLAUDE: SessionAgent = SessionAgent::Claude;
const CODEX: SessionAgent = SessionAgent::Codex;
const ANTIGRAVITY: SessionAgent = SessionAgent::Antigravity;
/// Longer than a start may take here, and shorter than any wait for an agent's models.
const PATIENCE: Duration = Duration::from_secs(10);

struct NoLaunch;

impl Host for NoLaunch {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch, String>> {
        Box::pin(async { Err("Nothing starts here.".into()) })
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }

    fn emit(&self, _: Emit) {}
}

/// A computer with Claude Code, Codex and Antigravity.
#[derive(Default)]
struct Computer {
    /// These never list their models.
    hang: Vec<SessionAgent>,
    /// Even the look at whether it is installed takes long.
    slow_look: Option<SessionAgent>,
    /// Claude Code is removed right after it was found.
    claude_goes: AtomicBool,
    /// Who was asked for models, in that order.
    asked: Mutex<Vec<SessionAgent>>,
}

impl Computer {
    fn asked(&self) -> Vec<SessionAgent> {
        self.asked.lock().expect("asked").clone()
    }
}

impl Machine for Computer {
    fn tool_path(&self) -> String {
        String::new()
    }

    fn home(&self) -> Result<PathBuf, String> {
        Err("no home".into())
    }

    fn agent(&self, agent: SessionAgent) -> AgentInfo {
        let gone = agent == CLAUDE && self.claude_goes.load(Ordering::SeqCst);
        AgentInfo {
            agent,
            path: (self.has_agent(agent) && !gone).then(|| format!("/bin/{}", agent.as_str())),
            version: Some("1.2.3".into()),
            models: None,
            problem: None,
        }
    }

    fn has_agent(&self, agent: SessionAgent) -> bool {
        if self.slow_look == Some(agent) {
            std::thread::sleep(Duration::from_secs(3));
        }
        [CLAUDE, CODEX, ANTIGRAVITY].contains(&agent)
    }

    fn subscriptions_allowed(&self) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn discover_models(&self, info: &AgentInfo, _: &str) -> BoxFuture<'static, Result<Option<Vec<Model>>, String>> {
        if info.path.is_none() {
            return Box::pin(async { Ok(None) });
        }
        self.asked.lock().expect("asked").push(info.agent);
        if self.hang.contains(&info.agent) {
            return Box::pin(std::future::pending());
        }
        let id = format!("{}-model", info.agent.as_str());
        let model = Model {
            name: id.clone(),
            id,
            efforts: Vec::new(),
            synthetic_default: false,
            resolved_id: None,
            fast: false,
        };
        Box::pin(async move { Ok(Some(vec![model])) })
    }
}

/// The commands of `computer`, with its sessions in a folder that ends with the test.
fn on(computer: Computer) -> (Api, Arc<Computer>, tempfile::TempDir) {
    let root = tempfile::tempdir().expect("a folder");
    let store = Store::open(&root.path().join("workbench.sqlite3")).expect("a store");
    let config = Config {
        scope: "gw|org".into(),
        shell: nexus_workbench::process::Shell::sh(),
        ..Config::default()
    };
    let workbench = Workbench::new(store, Arc::new(NoLaunch), config).expect("a workbench");
    let computer = Arc::new(computer);
    (Api::new(workbench, computer.clone()), computer, root)
}

async fn shown(api: &Api, intent: Value) -> ResolveSessionStartAnswer {
    let intent = serde_json::from_value(intent).expect("an intent");
    let shown = tokio::time::timeout(PATIENCE, api.resolve_session_start(&intent)).await;
    shown.expect("another agent held up the start").expect("a start")
}

fn values(choices: &[Choice]) -> Vec<&str> {
    choices.iter().map(|choice| choice.value.as_str()).collect()
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let wait = async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(PATIENCE, wait).await.expect(what);
}

#[tokio::test]
async fn an_agent_that_never_answers_holds_up_no_start_of_another() {
    let (api, computer, _root) = on(Computer {
        hang: vec![CODEX, ANTIGRAVITY],
        ..Computer::default()
    });
    let answer = shown(&api, json!({ "text": "" })).await;
    assert_eq!(answer.start.agent.value.as_deref(), Some("claude"));
    assert!(values(&answer.choices.model).contains(&"claude-model"));
    // The person can still pick the ones that did not answer.
    let agents = values(&answer.choices.agent);
    for agent in [CLAUDE, CODEX, ANTIGRAVITY] {
        assert!(agents.contains(&agent.as_str()), "{agents:?}");
    }
    assert_eq!(computer.asked()[0], CLAUDE);
    // They are asked behind the start.
    until("the others were not asked", || computer.asked().len() == 3).await;
    // Another start of the same agent asks nobody again.
    shown(&api, json!({ "text": "", "agent": "claude" })).await;
    assert_eq!(computer.asked().len(), 3);
}

#[tokio::test]
async fn a_start_reads_the_models_of_the_agent_it_names() {
    let (api, computer, _root) = on(Computer {
        hang: vec![CLAUDE],
        ..Computer::default()
    });
    let answer = shown(&api, json!({ "text": "", "agent": "codex" })).await;
    assert!(values(&answer.choices.model).contains(&"codex-model"));
    assert_eq!(computer.asked()[0], CODEX);
}

#[tokio::test]
async fn an_agent_that_is_slow_to_look_at_stays_in_the_list() {
    let (api, _, _root) = on(Computer {
        slow_look: Some(CODEX),
        ..Computer::default()
    });
    let began = std::time::Instant::now();
    let answer = shown(&api, json!({ "text": "" })).await;
    assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
    assert!(values(&answer.choices.agent).contains(&"codex"));
}

#[tokio::test]
async fn an_agent_that_is_gone_when_asked_gives_way_to_the_next() {
    let (api, computer, _root) = on(Computer::default());
    computer.claude_goes.store(true, Ordering::SeqCst);
    let answer = shown(&api, json!({ "text": "" })).await;
    assert_eq!(answer.start.agent.value.as_deref(), Some("codex"));
    assert!(values(&answer.choices.model).contains(&"codex-model"));
    assert!(!values(&answer.choices.agent).contains(&"claude"));
}
