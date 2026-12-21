use gpui_kit::{App, Context, Window};
use nexus_desktop_new_session::profile_picker::{self, LaunchOptions, ProfileRow};
use nexus_workbench::{acp_profile::ProfileId, event::SessionAgent};

use super::{View, Workspace};

fn offers_profiles(workspace: &Workspace, cx: &App) -> bool {
    matches!(workspace.view, View::NewCode)
        && matches!(
            super::run_place::place(workspace, cx),
            nexus_desktop_new_session::place::RunPlace::ThisComputer
        )
        && workspace.code_list.custom_epoch.is_some()
        && workspace.sidebar_epoch(workspace.sidebar_session_source().as_ref()) == workspace.code_list.custom_epoch
}

pub(super) fn refresh_profile_picker(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
    if !matches!(workspace.view, View::NewCode)
        || workspace.code_form.profile_picker.reading.is_some()
        || workspace.code_form.profile_picker.validating.is_some()
    {
        return;
    }
    let Some(sessions) = workspace.sidebar_session_source() else {
        return;
    };
    let Some(epoch) = workspace.sidebar_epoch(Some(&sessions)) else {
        return;
    };
    workspace.code_form.profile_picker.reading = Some(cx.spawn(async move |this, cx| {
        let rows = profile_picker::launchable_rows(sessions.profiles().await.unwrap_or_default());
        if let Err(error) = this.update(cx, |this, cx| {
            if this.sidebar_epoch(this.sidebar_session_source().as_ref()) == Some(epoch) {
                this.code_form.profile_picker.reading = None;
                this.code_form.profile_picker.rows = rows;
                cx.notify();
            }
        }) {
            log::debug!("The profile picker closed: {error}");
        }
    }));
}

pub(super) fn selected_profile<'a>(workspace: &'a Workspace, cx: &App) -> Option<&'a ProfileRow> {
    offers_profiles(workspace, cx)
        .then(|| workspace.code_form.selected_profile())
        .flatten()
}

pub(super) fn launch_profiles(workspace: &Workspace, query: &str, cx: &App) -> (Vec<ProfileRow>, Option<ProfileId>) {
    if !offers_profiles(workspace, cx) {
        return (Vec::new(), None);
    }
    let form = &workspace.code_form;
    (
        profile_picker::matching(&form.profile_picker.rows, query),
        form.selected_profile().map(|row| row.id),
    )
}

pub(super) fn profile_picker_rows(workspace: &Workspace, query: &str, cx: &App) -> Vec<ProfileRow> {
    launch_profiles(workspace, query, cx).0
}

pub(super) fn launch_agent(workspace: &Workspace, cx: &App) -> SessionAgent {
    selected_profile(workspace, cx).map_or(workspace.code_form.agent, |_| SessionAgent::Acp)
}

pub(super) fn uses_desktop_launch_setup(workspace: &Workspace, cx: &App) -> bool {
    nexus_workbench::harness::harness(launch_agent(workspace, cx))
        .session_features()
        .uses_desktop_launch_setup
}

pub(super) fn composer_launch_options(workspace: &Workspace, cx: &App) -> LaunchOptions {
    profile_picker::launch_options(launch_agent(workspace, cx))
}

pub(super) fn pick_profile(
    workspace: &mut Workspace,
    profile: ProfileId,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if offers_profiles(workspace, cx)
        && workspace
            .code_form
            .profile_picker
            .rows
            .iter()
            .any(|row| row.id == profile)
    {
        workspace.code_form.remember_profile(Some(profile));
        workspace.close_launch_menu(cx);
        workspace.focus_composer(window, cx);
    }
}

pub(super) fn validate_send(
    workspace: &mut Workspace,
    profile: ProfileId,
    prompt: String,
    queued: bool,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if workspace.code_form.profile_picker.validating.is_some() {
        return;
    }
    let Some(sessions) = workspace.sidebar_session_source() else {
        return;
    };
    let Some(epoch) = workspace.sidebar_epoch(Some(&sessions)) else {
        return;
    };
    let project = workspace.code_form.project.clone();
    let plain = workspace.code_form.plain;
    let text = workspace.composer.text.read(cx).value();
    let prepared = workspace.compose_code_prompt(&prompt);
    let attachments: Vec<_> = workspace.draft.all().map(|item| item.id).collect();
    workspace.code_form.profile_picker.reading = None;
    workspace.code_form.profile_picker.validating = Some(cx.spawn_in(window, async move |this, cx| {
        let listed = sessions.profiles().await;
        if let Err(error) = this.update_in(cx, |workspace, window, cx| {
            workspace.code_form.profile_picker.validating = None;
            if workspace.sidebar_epoch(workspace.sidebar_session_source().as_ref()) != Some(epoch)
                || selected_profile(workspace, cx).map(|row| row.id) != Some(profile)
            {
                return;
            }
            let refusal = match &listed {
                Ok(entries) => entries
                    .iter()
                    .find(|entry| entry.id == profile)
                    .map_or(Some(nexus_workbench::local_acp::PROFILE_APPROVAL_REQUIRED), |entry| {
                        entry.reason
                    }),
                Err(error) => Some(error.as_str()),
            };
            let launchable = refusal.is_none();
            if let Some(refusal) = refusal {
                workspace.code_form.remember_profile(None);
                workspace.composer.set_note(Some(refusal.to_owned().into()), cx);
            }
            workspace.code_form.profile_picker.rows = profile_picker::launchable_rows(listed.unwrap_or_default());
            if launchable
                && workspace.code_form.project == project
                && workspace.code_form.plain == plain
                && workspace.composer.text.read(cx).value() == text
                && workspace.compose_code_prompt(&prompt) == prepared
                && workspace.draft.all().map(|item| item.id).eq(attachments)
            {
                workspace.submit_code_checked(prompt, queued, window, cx);
            }
            cx.notify();
        }) {
            log::debug!("The profile send closed: {error}");
        }
    }));
}

pub(super) fn apply_profile_options(new: &mut crate::code_run::NewSession) {
    new.agent = SessionAgent::Acp;
    let options = profile_picker::launch_options(new.agent);
    if !options.model {
        new.model = None;
    }
    if !options.effort {
        new.effort = None;
    }
    if !options.mode {
        new.permission_mode = nexus_workbench::harness::harness(new.agent)
            .default_mode()
            .as_str()
            .into();
    }
    if !options.workspace {
        new.worktree = false;
        new.review = None;
        new.base = None;
    }
    new.via = nexus_workbench::event::Via::Subscription;
    new.provider = None;
}

#[cfg(all(test, target_os = "linux"))]
#[path = "acp_picker_tests.rs"]
mod tests;

pub(super) fn custom_picker_session(workspace: &Workspace) -> Option<&crate::code::CodeSession> {
    workspace
        .code_session()
        .filter(|session| session.agent == SessionAgent::Acp && workspace.dock_menu_is(super::code_dock::Menu::Model))
}

pub(super) fn render_custom_session_picker(
    workspace: &Workspace,
    session: &crate::code::CodeSession,
    palette: crate::palette::Palette,
    cx: &mut Context<Workspace>,
) -> gpui_kit::AnyElement {
    use super::model_menu::{harness_mark, maker_mark};
    use nexus_desktop_new_session::{
        model_panel::render_profile_panel, model_rows::render_current_profile, unavailable::profile_unswitchable_agents,
    };

    let name = super::session_peek::session_agent_label(session, nexus_workbench::driver::label);
    let row = render_current_profile(name, maker_mark(harness_mark(SessionAgent::Acp), 13., palette), palette);
    let fixer = workspace.fixer(cx);
    let unavailable = profile_unswitchable_agents(name, &workspace.session_offered_agents())
        .map(|row| super::blocked_models::render_unavailable(&row, None, "", &fixer, palette, cx))
        .collect::<Vec<_>>();
    render_profile_panel(row, unavailable, workspace.frosted(cx), palette, cx)
}
