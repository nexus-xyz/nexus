//! `whoami`: where this session runs and what it can reach from there, so an agent plans with what works here
//! instead of finding out by a refusal.
//!
//! It answers `{self, kind, owner, computer, reach: {sessions, bots}, actions: {state, window}, missing}`. `missing`
//! names each tool or action that can't work here, why, and what would make it work: the same `{why, fix}` a refused
//! call answers ([`crate::linked::OrchError::unavailable_here`]). It reads; it changes nothing.

use serde_json::{Value, json};

use crate::Workbench;
use crate::app_actions::{self, Runs};
use crate::linked::OrchError;

pub const NAME: &str = "whoami";

pub(crate) fn definition() -> Value {
    json!({
        "name": NAME,
        "title": "Where am I",
        "description": "Says where this session runs (this computer or a cloud machine), whose it is, which sessions \
                        and bots it can message, which app actions work here (state ones run anywhere, window ones \
                        need an open Nexus window), and what can't work here, why, and how to fix it. Call it before \
                        planning work that reaches other sessions or the app. It changes nothing.",
        "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
        "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
    })
}

/// One missing tool or action: what, why, and the fix.
fn missing(what: (&str, &str), why: &str, fix: &str) -> Value {
    json!({what.0: what.1, "why": why, "fix": fix})
}

/// The app actions by where they run: `state` with no window, `window` in a Nexus window.
fn actions() -> (Vec<&'static str>, Vec<&'static str>) {
    let (mut state, mut window) = (Vec::new(), Vec::new());
    for action in app_actions::find(None) {
        match action.runs {
            Runs::Store(_) | Runs::Undo => state.push(action.id),
            Runs::Window(_) | Runs::Mcp(_) | Runs::AcpSetup(_) => window.push(action.id),
        }
    }
    (state, window)
}

pub(crate) async fn call(workbench: &Workbench, caller: &str) -> Result<Value, OrchError> {
    let caller_record = workbench.orchestrating_parent(caller)?;
    let on_cloud = workbench.on_cloud_machine();
    let mut gaps = Vec::new();

    let mut sessions: Vec<Value> = workbench
        .list_sessions_all(caller)
        .map(|listed| {
            listed
                .into_iter()
                .map(|session| json!({"id": session.session_id, "title": session.title, "where": "here"}))
                .collect()
        })
        .unwrap_or_default();
    let mesh = workbench.mesh_gateway().await.is_some();
    if mesh {
        sessions.extend(
            workbench
                .directory_for(&caller_record)
                .into_iter()
                .map(|entry| json!({"id": entry.id, "title": entry.title, "where": entry.kind, "reach": entry.reach})),
        );
    } else {
        gaps.push(missing(
            ("tool", super::tools::MESSAGE),
            "Sessions on the person's other computers and in the cloud are out of reach: the session mesh is off, \
             or this app is signed out.",
            "Sign in to Nexus. The organization's Gateway must serve the session mesh.",
        ));
    }
    if let Some(limit) = workbench.tree_limit(&caller_record) {
        gaps.push(missing(
            ("tool", super::tools::MESSAGE),
            limit,
            "Trust the project in Nexus: right-click it in the sidebar and choose Trust project.",
        ));
    }

    let bots = match workbench.bot_names().await {
        Some(bots) => bots,
        None => {
            gaps.push(missing(
                ("tool", "message_bot"),
                "Bots are off for this session: the app is signed out, or Gateway serves no bots.",
                "Sign in to Nexus with an organization that has bots.",
            ));
            Vec::new()
        }
    };

    let (state, window) = actions();
    if on_cloud {
        gaps.push(missing(
            ("action", "window"),
            "This session runs on a cloud machine: no Nexus window is there, so window actions need the app \
             connected to it.",
            "Send the person a notification asking them to open Nexus, or use a state action instead.",
        ));
    }

    Ok(json!({
        "self": caller,
        "kind": if on_cloud { "cloud" } else { "local" },
        "owner": workbench.owner_identity(),
        "computer": if on_cloud {
            json!({"cloudSession": workbench.cloud_session_of(caller)})
        } else {
            json!({"id": workbench.computer_id().ok()})
        },
        "reach": {"sessions": sessions, "bots": bots},
        "actions": {"state": state, "window": window},
        "missing": gaps,
    }))
}

impl Workbench {
    fn on_cloud_machine(&self) -> bool {
        self.inner.host.on_cloud_machine()
    }

    fn owner_identity(&self) -> Option<String> {
        self.inner.host.session_choice_identity()
    }

    fn cloud_session_of(&self, thread_id: &str) -> Option<String> {
        self.inner.host.cloud_session(thread_id)
    }

    /// The bots this session may message, `{id, name}` each: None when the bot tools are off here.
    async fn bot_names(&self) -> Option<Vec<Value>> {
        if !self.bots_on().await {
            return None;
        }
        let gateway = self.inner.host.bots_gateway()?;
        let listed = gateway.get("/v1/bots").await.ok()?;
        let bots = listed
            .get("bots")
            .or_else(|| listed.get("data"))
            .and_then(Value::as_array)
            .map(|bots| {
                bots.iter()
                    .map(|bot| json!({"id": bot.get("id"), "name": bot.get("name")}))
                    .collect()
            })
            .unwrap_or_default();
        Some(bots)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_is_state_or_window_and_the_definition_reads_only() {
        let (state, window) = actions();
        assert_eq!(state.len() + window.len(), app_actions::find(None).len());
        assert!(!state.is_empty());
        let definition = definition();
        assert_eq!(definition["name"], NAME);
        assert_eq!(definition["annotations"]["readOnlyHint"], true);
        let gap = missing(("tool", "message_session"), "why", "fix");
        assert_eq!(gap, json!({"tool": "message_session", "why": "why", "fix": "fix"}));
    }
}
