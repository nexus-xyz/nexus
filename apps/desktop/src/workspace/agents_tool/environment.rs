//! The Environment fact's text: where the session runs, what it serves, and who pays for its model calls.
use super::model::port_of;
use nexus_workbench::crew_fold::{AgentKind, AgentNode, Crew};
use nexus_workbench::event::{SessionAgent, Via};

/// A service's name: its command line, cut to this many characters.
const SERVICE_CHARS: usize = 40;

/// What the Environment fact names. The payer is a name, never an amount: the total stays in the Session fact.
pub(super) struct Environment<'a> {
    pub computer: &'a str,
    pub folder: &'a str,
    pub branch: Option<&'a str>,
    pub removed: bool,
    pub services: &'a [String],
    pub ports: &'a [String],
    pub payer: &'a str,
}

/// The fact's text lines, in order. A missing branch or an empty port list shows no line.
pub(super) fn environment_lines(env: &Environment) -> Vec<String> {
    let mut lines = vec![
        format!("Computer · {}", env.computer),
        format!("Folder · {}", env.folder),
    ];
    if let Some(branch) = env.branch {
        lines.push(format!("Branch · {branch}"));
    }
    if env.removed {
        lines.push("Worktree removed".into());
    }
    if !env.services.is_empty() {
        lines.push(format!("Services · {}", env.services.join(", ")));
    }
    if !env.ports.is_empty() {
        lines.push(format!("Ports · {}", env.ports.join(", ")));
    }
    lines.push(format!("Who pays · {}", env.payer));
    lines
}

/// Who pays for the session's model calls: the agent's plan, or Nexus Gateway.
pub(super) fn payer(via: Via, agent: SessionAgent) -> String {
    match via {
        Via::Subscription => crate::pages::subscriptions::plan_payer(agent),
        Via::Nexus => "Nexus Gateway · API".to_string(),
    }
}

/// The session's services and the ports they serve: each running command that serves a port (`port_of`, as its row
/// shows it), named by its command line. Each list keeps one of each, first seen first.
pub(super) fn live_services(crew: &Crew) -> (Vec<String>, Vec<String>) {
    let (mut services, mut ports) = (vec![], vec![]);
    let serving = crew
        .nodes
        .iter()
        .filter(|node| node.kind == AgentKind::Shell && node.status.is_live())
        .filter_map(|node| port_of(node).map(|port| (service_name(node), port)));
    for (service, port) in serving {
        if !services.contains(&service) {
            services.push(service);
        }
        if !ports.contains(&port) {
            ports.push(port);
        }
    }
    (services, ports)
}

fn service_name(node: &AgentNode) -> String {
    let title = node.title.trim();
    if title.chars().count() <= SERVICE_CHARS {
        return title.to_string();
    }
    let cut: String = title.chars().take(SERVICE_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
#[path = "environment_tests.rs"]
mod tests;
