//! `listSessionTools`: the Nexus tools of a session's agent, and what each needs from an app.

use nexus_protocol::args::{ListSessionToolsAnswer, ListSessionToolsArgs, SessionTool};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::hello::Feature;
use nexus_protocol::ops;
use nexus_workbench::app_tools::{release_tool_definition, secret_tool_definition};
use nexus_workbench::mcp_servers::BROWSER;
use nexus_workbench::session_tools::Tool;
use nexus_workbench::{browser_routing, video_routing};

use super::calls::{Answer, Client, args, ok};
use crate::app_relay::AppRelay;
use crate::server::Server;

/// A tool, the server it comes from when that is not Nexus's own, and the features it needs.
#[derive(Debug, Clone)]
pub(super) struct Listed {
    pub(super) tool: Tool,
    pub(super) server: Option<String>,
    pub(super) requires: Vec<Feature>,
}

/// The tools that reach an app or this host over the app's socket. The pull request tools are not here: only a
/// version 1 app runs them, and the protocol has no feature for it.
fn relayed(relay: &AppRelay, session: &str) -> Vec<Listed> {
    let listed = |definition, server: Option<&str>, requires: &[Feature]| {
        Some(Listed {
            tool: Tool::of(&definition)?,
            server: server.map(str::to_owned),
            requires: requires.to_vec(),
        })
    };
    let mut tools = Vec::new();
    if relay.takes_secrets() {
        tools.extend(listed(secret_tool_definition(), None, &[Feature::Secret]));
        tools.extend(listed(release_tool_definition(), None, &[]));
    }
    // A cloud machine has a browser of its own.
    let needs: &[Feature] = if relay.browsers().is_some() {
        &[]
    } else {
        &[Feature::Browser]
    };
    let browser = browser_routing::tool_definitions().into_iter();
    tools.extend(browser.filter_map(|definition| listed(definition, Some(BROWSER), needs)));
    if relay.granted_video(session) {
        tools.extend(
            video_routing::tool_definitions()
                .into_iter()
                .filter_map(|definition| listed(definition, Some(video_routing::NAME), &[Feature::Video])),
        );
    }
    tools
}

/// The tools of the session's running agent. None is running: it has none now.
fn of_session(server: &Server, session: &str) -> Vec<Listed> {
    #[cfg(test)]
    if let Some(played) = server.hub.v2.played_tools(session) {
        return played;
    }
    let Some(granted) = server.api.workbench().granted_tools(session) else {
        return Vec::new();
    };
    let own = granted.into_iter().map(|tool| Listed {
        tool,
        server: None,
        requires: Vec::new(),
    });
    let relay = server.app_tools().and_then(|tools| tools.relay.clone());
    own.chain(relay.iter().flat_map(|relay| relayed(relay, session)))
        .collect()
}

/// Whether a connected app does the work of `feature` for this host's agents.
fn reached(server: &Server, feature: &Feature) -> bool {
    let relay = server.app_tools().and_then(|tools| tools.relay.clone());
    let version_1 = match feature {
        Feature::Secret => relay.is_some_and(|relay| relay.secrets_go_to_version_1()),
        Feature::Browser | Feature::Window => server.hub.clients() > 0,
        _ => false,
    };
    version_1 || server.hub.v2.offers(feature)
}

impl Client {
    pub(super) async fn tools(&self, call: Call) -> Answer {
        let ListSessionToolsArgs { session, cursor, limit } = args::<ops::ListSessionTools>(call.args)?;
        self.held(&session).await?;
        let from = match cursor.as_deref().map(str::parse::<usize>) {
            None => 0,
            Some(Ok(from)) => from,
            Some(Err(_)) => {
                let error = ErrorObject::new("invalid_request", "cursor is not the next of a page.");
                return Err(error.with_param("cursor"));
            }
        };
        let most = self.limits.tools.unwrap_or(u32::MAX).max(1);
        let size = limit.unwrap_or(most).clamp(1, most) as usize;
        let mut tools = of_session(&self.server, &session);
        if !self.offers.contains(&Feature::Video) {
            tools.retain(|item| item.server.as_deref() != Some(video_routing::NAME));
        }
        let to = from.saturating_add(size);
        ok::<ops::ListSessionTools>(&ListSessionToolsAnswer {
            next: (to < tools.len()).then(|| to.to_string()),
            tools: tools
                .into_iter()
                .skip(from)
                .take(size)
                .map(|Listed { tool, server, requires }| SessionTool {
                    name: tool.name,
                    description: tool.description,
                    server,
                    available: requires.iter().all(|feature| reached(&self.server, feature)),
                    requires,
                })
                .collect(),
        })
    }
}
