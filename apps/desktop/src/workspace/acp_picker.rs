use nexus_desktop_new_session::profile_picker;
use nexus_workbench::event::SessionAgent;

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
