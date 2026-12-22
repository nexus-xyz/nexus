//! Approved profiles in the New session picker and its remembered choice.

use gpui_kit::Task;
use nexus_desktop_sessions::code_run::AcpProfileStatus;
use nexus_workbench::{acp_profile::ProfileId, event::SessionAgent, harness::harness};
use serde_json::{Value, json};

#[derive(Clone)]
pub struct ProfileRow {
    pub id: ProfileId,
    pub label: String,
    pub command_label: String,
    pub icon: Option<nexus_desktop_ui::profile_mark::ProfileImage>,
}

#[derive(Default)]
pub struct ProfilePicker {
    pub rows: Vec<ProfileRow>,
    pub reading: Option<Task<()>>,
    pub validating: Option<Task<()>>,
    pub explicit: bool,
}

pub fn launchable_rows(profiles: Vec<AcpProfileStatus>) -> Vec<ProfileRow> {
    let mut rows: Vec<_> = profiles
        .into_iter()
        .filter(AcpProfileStatus::launchable)
        .map(|profile| ProfileRow {
            id: profile.id,
            label: profile.name,
            command_label: profile.command_label,
            icon: profile.icon,
        })
        .collect();
    rows.sort_by_cached_key(|row| (row.label.to_lowercase(), row.id.to_string()));
    rows
}

pub fn matching(rows: &[ProfileRow], query: &str) -> Vec<ProfileRow> {
    let query = query.trim().to_lowercase();
    rows.iter()
        .filter(|row| row.label.to_lowercase().contains(&query))
        .cloned()
        .collect()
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
        workspace: harness.session_features().offers_workspace_choice,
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
                command_label: "zulu".into(),
                reason: None,
                icon: None,
            },
            AcpProfileStatus {
                id: ProfileId::generate(),
                name: "Env peer".into(),
                command_label: "peer".into(),
                reason: Some("Needs environment".into()),
                icon: None,
            },
            AcpProfileStatus {
                id: alpha,
                name: "alpha Peer".into(),
                command_label: "alpha".into(),
                reason: None,
                icon: None,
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
            command_label: "peer".into(),
            icon: None,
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
    fn explicit_builtin_picks_replace_the_remembered_profile() {
        use crate::form::CodeForm;
        use nexus_workbench::project_defaults::ProjectDefaults;

        let profile = ProfileRow {
            id: ProfileId::generate(),
            label: "Peer".into(),
            command_label: "peer".into(),
            icon: None,
        };
        let mut form = CodeForm::default();
        form.profile_picker.rows.push(profile.clone());
        let picks: [fn(&mut CodeForm); 5] = [
            |form| form.pick_builtin_agent(SessionAgent::Codex),
            |form| form.pick_catalog_model(Some("sonnet".into())),
            |form| form.pick_plan(SessionAgent::Codex),
            |form| form.pick_local_provider(nexus_providers::InstanceId::new("provider".into())),
            CodeForm::pick_auto_any,
        ];
        for pick in picks {
            form.remember_profile(Some(profile.id));
            pick(&mut form);
            assert!(remembered_row(&form.profile_picker.rows, &form.remembered).is_none());
        }

        form.remember_profile(Some(profile.id));
        form.apply_defaults(ProjectDefaults {
            agent: Some(SessionAgent::Codex),
            ..Default::default()
        });
        assert_eq!(form.agent, SessionAgent::Codex);
        assert!(form.selected_profile().is_none());
        form.apply_defaults(ProjectDefaults::default());
        assert_eq!(form.selected_profile().map(|row| row.id), Some(profile.id));
    }

    #[test]
    fn matching_profiles_preserves_label_order() {
        let rows = launchable_rows(vec![
            AcpProfileStatus {
                id: ProfileId::generate(),
                name: "Zulu peer".into(),
                command_label: "zulu".into(),
                reason: None,
                icon: None,
            },
            AcpProfileStatus {
                id: ProfileId::generate(),
                name: "Alpha PEER".into(),
                command_label: "alpha".into(),
                reason: None,
                icon: None,
            },
            AcpProfileStatus {
                id: ProfileId::generate(),
                name: "Another agent".into(),
                command_label: "other".into(),
                reason: None,
                icon: None,
            },
        ]);
        let matches = matching(&rows, "  pEER ");
        assert_eq!(
            matches.iter().map(|row| row.label.as_str()).collect::<Vec<_>>(),
            ["Alpha PEER", "Zulu peer"]
        );
    }
}
