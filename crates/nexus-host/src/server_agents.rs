//! The agents that a person's server and a cloud machine offer. One binary serves them and the local engine, so this
//! list decides, not what the build has. The local engine offers every agent of the build (this crate's `default`
//! features). A new agent goes to a server only when it is added here.

use nexus_workbench::SubsessionAgents;
use nexus_workbench::event::SessionAgent;

const SERVER_AGENTS: [SessionAgent; 5] = [
    SessionAgent::Claude,
    SessionAgent::Codex,
    SessionAgent::Antigravity,
    SessionAgent::Opencode,
    SessionAgent::Nexus,
];

/// Whether a host lists `agent`. Antigravity is in a server's list, and its sessions start on the person's computer
/// only (`SessionFeatures::local_only`).
pub(crate) fn offers(on_server: bool, agent: SessionAgent) -> bool {
    !on_server || SERVER_AGENTS.contains(&agent)
}

/// `agents` with the ones that a server does not offer turned off.
pub(crate) fn subsessions(agents: SubsessionAgents) -> SubsessionAgents {
    SessionAgent::ALL
        .into_iter()
        .filter(|agent| !offers(true, *agent))
        .fold(agents, |agents, agent| agents.with(agent, false))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use nexus_workbench::api::Machine as _;
    use nexus_workbench::provider::LocalProvidersOptIn;

    use super::*;
    use crate::Shell;
    use crate::gateway::{HeadlessHost, HeadlessMachine};
    use crate::server::Hub;

    #[test]
    fn a_server_offers_the_same_agents_in_every_build() {
        for on_server in [true, false] {
            let home = std::env::temp_dir();
            let host = HeadlessHost::new(
                None,
                home.clone(),
                Hub::new(),
                Shell::sh(),
                on_server,
                LocalProvidersOptIn::Disabled,
            );
            let host = Arc::new(host);
            let machine = HeadlessMachine {
                host: host.clone(),
                home,
            };
            let listed: Vec<_> = SessionAgent::ALL
                .into_iter()
                .filter(|agent| machine.offers(*agent))
                .map(|agent| agent.as_str())
                .collect();
            let runs = |agent: &str| host.runs(SessionAgent::parse(agent).expect("an agent of this build"));
            if on_server {
                assert_eq!(listed, ["claude", "codex", "nexus", "antigravity", "opencode"]);
                assert!(runs("claude") && !runs("antigravity"));
            } else {
                assert_eq!(listed.len(), SessionAgent::ALL.len());
            }
            // This crate's `default` features have them.
            for agent in ["grok", "muse", "vibe"] {
                assert_eq!(listed.contains(&agent), !on_server, "{agent}");
                assert_eq!(runs(agent), !on_server, "{agent}");
            }
        }
    }

    #[test]
    fn an_agent_on_a_server_starts_subsessions_of_the_servers_agents_only() {
        let agents = subsessions(SubsessionAgents::default().with(SessionAgent::Codex, false));
        for agent in SessionAgent::ALL {
            let on = SERVER_AGENTS.contains(&agent) && agent != SessionAgent::Codex;
            assert_eq!(agents.allows(agent), on, "{agent:?}");
        }
    }
}
