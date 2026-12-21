//! Approved profiles in the New session picker and its remembered choice.

use gpui_kit::Task;
use nexus_desktop_sessions::code_run::AcpProfileStatus;
use nexus_workbench::{acp_profile::ProfileId, event::SessionAgent, harness::harness};
use serde_json::{Value, json};

#[derive(Clone)]
pub struct ProfileRow {
    pub id: ProfileId,
    pub label: String,
}

#[derive(Default)]
pub struct ProfilePicker {
    pub rows: Vec<ProfileRow>,
    pub reading: Option<Task<()>>,
}

pub fn launchable_rows(profiles: Vec<AcpProfileStatus>) -> Vec<ProfileRow> {
    let mut rows: Vec<_> = profiles
        .into_iter()
        .filter(AcpProfileStatus::launchable)
        .map(|profile| ProfileRow {
            id: profile.id,
            label: profile.name,
        })
        .collect();
    rows.sort_by_cached_key(|row| (row.label.to_lowercase(), row.id.to_string()));
    rows
}

pub fn remembered_row<'a>(rows: &'a [ProfileRow], remembered: &Value) -> Option<&'a ProfileRow> {
    let id = ProfileId::parse(remembered["acpProfile"].as_str()?)?;
    rows.iter().find(|row| row.id == id)
}

pub fn remember(remembered: &mut Value, id: Option<ProfileId>) -> bool {
    let value = json!(id.map(|id| id.to_string()));
    if remembered["acpProfile"] == value {
        return false;
    }
    if !remembered.is_object() {
        *remembered = json!({});
    }
    remembered["acpProfile"] = value;
    true
}

pub struct LaunchOptions {
    pub model: bool,
    pub effort: bool,
    pub mode: bool,
    pub workspace: bool,
}

pub fn launch_options(agent: SessionAgent) -> LaunchOptions {
    let harness = harness(agent);
    LaunchOptions {
        model: harness.reads_model_catalog(),
        effort: harness.session_features().effort_selection,
        mode: !harness.offered_modes().is_empty(),
        workspace: harness.offers_workspace_choice(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_keeps_launchable_names_in_label_order() {
        let zulu = ProfileId::generate();
        let alpha = ProfileId::generate();
        let rows = launchable_rows(vec![
            AcpProfileStatus {
                id: zulu,
                name: "Zulu".into(),
                reason: None,
            },
            AcpProfileStatus {
                id: ProfileId::generate(),
                name: "Env peer".into(),
                reason: Some("Needs environment"),
            },
            AcpProfileStatus {
                id: alpha,
                name: "alpha Peer".into(),
                reason: None,
            },
        ]);
        assert_eq!(
            rows.iter().map(|row| (row.id, row.label.as_str())).collect::<Vec<_>>(),
            [(alpha, "alpha Peer"), (zulu, "Zulu")]
        );
    }

    #[test]
    fn remembered_profile_needs_a_current_launchable_row() {
        let profile = ProfileRow {
            id: ProfileId::generate(),
            label: "Peer".into(),
        };
        let mut saved = json!({"agent": "codex"});
        assert!(remember(&mut saved, Some(profile.id)));
        assert_eq!(
            remembered_row(std::slice::from_ref(&profile), &saved).map(|row| row.id),
            Some(profile.id)
        );
        assert!(remembered_row(&[], &saved).is_none());
        assert_eq!(saved["agent"], "codex");
    }

    #[test]
    fn launch_controls_follow_the_harness() {
        let custom = launch_options(SessionAgent::Acp);
        assert!(!custom.model && !custom.effort && !custom.mode && !custom.workspace);
        let codex = launch_options(SessionAgent::Codex);
        assert!(codex.model && codex.effort && codex.mode && codex.workspace);
    }
}
