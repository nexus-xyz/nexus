//! What an update of the fake engine waits for: its turns and questions, the commands in its terminals, and the install
//! of an agent.

use nexus_protocol::agent_installs::InstallRunState;
use serde_json::{Value, json};

use crate::{FakeServer, Follows, Session, Watch};

fn holds(id: &str, session: &Session) -> Vec<Value> {
    let mut found = Vec::new();
    if !session.prompts.is_empty() {
        found.push(json!({"kind": "question", "session": id}));
    } else if session.running.is_some() {
        found.push(json!({"kind": "turn", "session": id}));
    }
    for terminal in session.terminals.iter().map(|terminal| terminal.view()) {
        let kind = match (terminal["kind"].as_str(), terminal["state"].as_str()) {
            (Some("command"), Some("awaitingUser")) => "question",
            (Some("command"), Some("starting" | "running")) => "command",
            // Its shells have no processes: one runs something when it was opened with a command.
            (Some("shell"), Some("running")) if terminal["command"].is_string() => "terminal",
            _ => continue,
        };
        found.push(json!({"kind": kind, "session": id, "title": terminal["title"], "terminal": terminal["id"]}));
    }
    found
}

impl FakeServer {
    fn update_waits_for(&self) -> Value {
        let holds = self.sessions.iter().flat_map(|(id, session)| holds(id, session));
        let installs = self.agents.iter().filter(|agent| {
            let run = agent.install.run.as_ref();
            run.is_some_and(|run| run.state == InstallRunState::Running)
        });
        let installs = installs.map(|agent| json!({"kind": "agentInstall", "title": agent.name}));
        json!({"waitsFor": holds.chain(installs).collect::<Vec<Value>>()})
    }

    /// The first push of a watch on what an update waits for.
    pub(crate) fn start_engine_update(&mut self, sub: u32) {
        let all = self.update_waits_for();
        let watch = Watch {
            session: String::new(),
            follows: Follows::EngineUpdate(all.clone()),
            read: 0,
        };
        self.watches.insert(sub, watch);
        self.send_to(sub, "engineUpdateChanged", all, None);
    }

    /// Sends each watch on it all that an update waits for, when that changed.
    pub(crate) fn send_engine_update(&mut self) {
        let now = self.update_waits_for();
        let subs: Vec<u32> = self.watches.keys().copied().collect();
        for sub in subs {
            let Some(Follows::EngineUpdate(told)) = self.watches.get_mut(&sub).map(|watch| &mut watch.follows) else {
                continue;
            };
            if std::mem::replace(told, now.clone()) != now {
                self.send_to(sub, "engineUpdateChanged", now.clone(), None);
            }
        }
    }
}
