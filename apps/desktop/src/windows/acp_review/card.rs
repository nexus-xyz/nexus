use gpui_kit::SharedString;
use nexus_desktop_services::paths::LOCAL_ACP_DIR;
use nexus_workbench::acp_profile::{Declaration, REVIEW_WARNING, setup::Preview};
use nexus_workbench::app_actions::{ActionRequest, acp_setup};
use uuid::Uuid;

use super::state::{Decision, Pending, State};

#[derive(Clone)]
pub(crate) struct CardContent {
    pub(crate) origin: Option<String>,
    pub(crate) request: ActionRequest,
    pub(crate) proposal_json: Option<SharedString>,
    pub(crate) icon: Option<nexus_desktop_ui::profile_mark::ProfileImage>,
    load_failed: bool,
    actions: &'static [(&'static str, Decision)],
}

impl CardContent {
    pub(super) fn new(id: Uuid, pending: &Pending) -> Self {
        let (name, mut detail, submitted_json, icon) = match &pending.state {
            State::Ready(save) | State::SaveFailed(save) => {
                let preview = save.preview();
                let mut text = describe(preview.declaration());
                if matches!(pending.state, State::SaveFailed(_)) {
                    text.push_str("\nCould not save the profile. Approve again to retry the save.");
                }
                (
                    Some(preview.name()),
                    text,
                    Some(preview.submitted_json()),
                    Some(preview.icon()),
                )
            }
            State::Blocked(review) | State::PreparationFailed(review) => {
                let preview = review.preview();
                let mut text = describe_review(preview);
                if matches!(pending.state, State::PreparationFailed(_)) {
                    text.push_str("\nCould not prepare the save. Retry to review the profile again.");
                }
                (
                    Some(preview.name()),
                    text,
                    Some(preview.submitted_json()),
                    Some(preview.icon()),
                )
            }
            State::LoadFailed(_) => (None, "Could not load the pending ACP profile.".into(), None, None),
        };
        if let Some(notice) = icon.and_then(|icon| icon.notice()) {
            detail.push_str(&format!("\n{notice} Approval saves the profile without an icon."));
        }
        let (detail, proposal_json) = profile_details(detail, submitted_json);
        let icon = icon
            .and_then(|icon| icon.pixels())
            .cloned()
            .map(nexus_desktop_ui::profile_mark::image);
        Self {
            icon,
            origin: pending.origin.as_ref().map(|origin| origin.session_id.clone()),
            proposal_json,
            request: ActionRequest {
                id: id.to_string(),
                action: acp_setup::PROPOSE.into(),
                question: name.map_or_else(
                    || "Review ACP profile".into(),
                    |name| format!("Save ACP profile “{name}”?"),
                ),
                detail,
                schedule: None,
            },
            load_failed: matches!(pending.state, State::LoadFailed(_)),
            actions: actions_for(&pending.state),
        }
    }

    #[cfg(test)]
    pub(crate) fn test_ready(id: Uuid) -> Self {
        let (detail, proposal_json) = profile_details(
            "A profile".into(),
            Some(r#"{"version":1,"name":"Example","protocol":"acp","command":"/example"}"#),
        );
        Self {
            origin: Some("fixture".into()),
            proposal_json,
            icon: None,
            request: ActionRequest {
                id: id.to_string(),
                action: acp_setup::PROPOSE.into(),
                question: "Save ACP profile?".into(),
                detail,
                schedule: None,
            },
            load_failed: false,
            actions: actions_for(&State::<(), (), ()>::Ready(())),
        }
    }

    pub(crate) fn actions(&self) -> &'static [(&'static str, Decision)] {
        self.actions
    }

    pub(crate) fn retry_without_origin(&self) -> bool {
        self.load_failed && self.origin.is_none()
    }
}

fn profile_details(mut detail: String, submitted_json: Option<&str>) -> (String, Option<SharedString>) {
    let proposal_json = submitted_json.map(|json| {
        detail.push_str(&format!(
            "\nApproving saves it to this computer's Nexus profile list (~/{LOCAL_ACP_DIR}). No agent configuration file changes."
        ));
        serde_json::from_str::<serde_json::Value>(json)
            .and_then(|value| serde_json::to_string_pretty(&value))
            .unwrap_or_else(|_| json.to_owned())
            .into()
    });
    (detail, proposal_json)
}

fn describe_review(preview: &Preview) -> String {
    let mut text = preview
        .declaration()
        .map_or_else(|error| format!("{error}\n{REVIEW_WARNING}"), describe);
    if !preview.environment_names().is_empty() {
        text.push_str(&format!(
            "\nLocal environment values are required for {}.",
            preview.environment_names().join(", ")
        ));
    }
    text
}

pub(super) fn actions_for<R, S, D>(state: &State<R, S, D>) -> &'static [(&'static str, Decision)] {
    const APPROVE: (&str, Decision) = ("Approve and save", Decision::Approve);
    const DECLINE: (&str, Decision) = ("Decline", Decision::Decline);
    const RETRY: (&str, Decision) = ("Retry review", Decision::Retry);
    match state {
        State::Ready(_) | State::SaveFailed(_) => &[DECLINE, APPROVE],
        State::Blocked(_) => &[DECLINE],
        State::PreparationFailed(_) | State::LoadFailed(Some(_)) => &[DECLINE, RETRY],
        State::LoadFailed(None) => &[RETRY],
    }
}

fn describe(declaration: &Declaration) -> String {
    let path = declaration.resolved.display();
    let args = &declaration.args;
    let tools = if declaration.tools_enabled && !declaration.tools.is_empty() {
        declaration
            .tools
            .iter()
            .map(|tool| format!("{tool:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        "None".into()
    };
    format!("Executable: {path}\nArguments: {args:?}\nNexus tools: {tools}\n{REVIEW_WARNING}")
}

#[cfg(test)]
mod tests;
