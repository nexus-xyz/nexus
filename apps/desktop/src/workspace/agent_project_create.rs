//! `project.create` for an agent (`WindowCommand::CreateProject`): the window opens New project (`new_project.rs`),
//! fills in the name, the owner and the repositories, and presses Create, as the person would. The person sees the
//! project being made, and the save, its refusals and Local mode's clones are the dialog's own. The answer waits until
//! the project is made: `windows/agent.rs` hands this a [`Reply`] instead of answering at once.
//!
//! Setup is optional: a made project is ready, so nothing opens Setup after it.
//!
//! - Gateway mode: answered on `ProjectsEvent::Made` with the project's id. A refusal (the name is taken, offline)
//!   closes the dialog and answers why; a project made with a step missing answers with what is missing, and the
//!   dialog stays open on its Retry.
//! - Local mode: "Make it on this computer", into the folder named for the project; answered with the folder once the
//!   window added it. A clone that fails answers which, and the dialog stays open on its Retry.

use gpui_kit::*;
use nexus_workbench::linked::{OrchCode, OrchError};
use serde_json::{Value, json};

use super::Workspace;
use super::new_project::{Load, NewProjectDialog};
use crate::models::local_clone::CloneState;
use crate::models::project_create::{Owner, step_label};
use crate::models::projects_mode::ProjectsEvent;

/// Where the window sends its answer, once.
pub(crate) type Reply = Box<dyn FnOnce(Result<Value, OrchError>)>;

/// An agent's create, while it runs.
pub(super) struct AgentCreate {
    dialog: WeakEntity<NewProjectDialog>,
    name: String,
    /// The repositories asked for, as `owner/name`.
    repos: Vec<String>,
    /// Create, or Make it on this computer, was pressed.
    pressed: bool,
    reply: Option<Reply>,
    _subscriptions: Vec<Subscription>,
}

fn failed(message: impl Into<String>) -> OrchError {
    OrchError::new(OrchCode::Failed, message)
}

fn bad(message: impl Into<String>) -> OrchError {
    OrchError::new(OrchCode::BadInput, message)
}

impl Workspace {
    /// Make project `name` with `repos` for an agent, through New project; `reply` gets the answer once it is made.
    pub(crate) fn agent_create_project(
        &mut self,
        name: String,
        repos: Vec<String>,
        personal: bool,
        reply: Reply,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.groups.new_project.is_some() || self.groups.agent_create.is_some() {
            return reply(Err(failed(
                "New project is already open in the Nexus window. Ask the person to finish or close it.",
            )));
        }
        if self.org_scope.projects_mode.read(cx).mode().gateway() && self.projects_offline(cx) {
            return reply(Err(failed("Nexus is offline. New projects wait until it reconnects.")));
        }
        if !repos.is_empty() && self.projects_gateway().is_none() {
            return reply(Err(failed(
                "Nexus can't read the organization's repositories here. Create it without repos.",
            )));
        }
        self.open_new_project(window, cx);
        let Some(dialog) = self.groups.new_project.as_ref().map(|(dialog, _)| dialog.clone()) else {
            return reply(Err(failed("The Nexus window could not open New project.")));
        };
        dialog.update(cx, |dialog, cx| {
            dialog.name.update(cx, |state, cx| state.set_value(name.clone(), window, cx));
            dialog.set_owner(if personal { Owner::Personal } else { Owner::Company }, cx);
        });
        let subscriptions = vec![
            cx.observe_in(&dialog, window, |this, _, window, cx| this.agent_create_step(window, cx)),
            cx.observe_in(&self.org_scope.projects_mode, window, |this, _, window, cx| {
                this.agent_create_step(window, cx)
            }),
            cx.subscribe(&self.org_scope.projects_mode, |this, _, event: &ProjectsEvent, cx| {
                if let ProjectsEvent::Made(id) = event
                    && this.groups.agent_create.as_ref().is_some_and(|create| create.pressed)
                {
                    let result = this.agent_made(json!({ "project_id": id }));
                    this.agent_create_answer(Ok(result), cx);
                }
            }),
        ];
        self.groups.agent_create = Some(AgentCreate {
            dialog: dialog.downgrade(),
            name,
            repos,
            pressed: false,
            reply: Some(reply),
            _subscriptions: subscriptions,
        });
        self.agent_create_step(window, cx);
    }

    /// The answer for a made project: `extra`, with its name and repositories.
    fn agent_made(&self, mut extra: Value) -> Value {
        if let Some(create) = &self.groups.agent_create {
            extra["name"] = json!(create.name);
            extra["repos"] = json!(create.repos);
        }
        extra
    }

    /// Answer the agent, once, and stop following the dialog.
    fn agent_create_answer(&mut self, answer: Result<Value, OrchError>, cx: &mut Context<Self>) {
        if let Some(reply) = self.groups.agent_create.take().and_then(|mut create| create.reply.take()) {
            reply(answer);
        }
        cx.notify();
    }

    /// Refuse the agent's create before anything was made: the dialog closes, as nothing in it is the person's.
    fn agent_create_refuse(&mut self, error: OrchError, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.groups.agent_create.as_ref().and_then(|create| create.dialog.upgrade()) {
            dialog.update(cx, |dialog, cx| dialog.close(window, cx));
            self.groups.new_project = None;
        }
        self.agent_create_answer(Err(error), cx);
    }

    /// Move the agent's create on: pick the repositories once listed, press Create, then watch how it ends.
    pub(super) fn agent_create_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(create) = &self.groups.agent_create else {
            return;
        };
        let (pressed, repos) = (create.pressed, create.repos.clone());
        let Some(dialog) = create.dialog.upgrade().filter(|_| self.groups.new_project.is_some()) else {
            // The dialog went: in Local mode because the window added the folder, else the person closed it.
            return self.agent_dialog_gone(pressed, cx);
        };
        if pressed {
            return self.agent_create_watch(&dialog, window, cx);
        }
        let local = dialog.read(cx).local(cx);
        if !repos.is_empty() {
            let linked = match &dialog.read(cx).linked {
                Load::Loading => return,
                Load::Failed(why) => {
                    let error = failed(format!("The organization's repositories didn't read: {why}"));
                    return self.agent_create_refuse(error, window, cx);
                }
                Load::Ready(linked) => linked.clone(),
            };
            for asked in &repos {
                let Some(repo) = linked.iter().find(|repo| repo.full_name.eq_ignore_ascii_case(asked)) else {
                    let names: Vec<&str> = linked.iter().map(|repo| repo.full_name.as_str()).collect();
                    let error = bad(if names.is_empty() {
                        format!("{asked} is not linked to the organization, which links no repositories yet.")
                    } else {
                        format!("{asked} is not linked to the organization. Linked: {}.", names.join(", "))
                    });
                    return self.agent_create_refuse(error, window, cx);
                };
                dialog.update(cx, |dialog, cx| {
                    if !dialog.picked_repo(&repo.key) {
                        dialog.toggle_repo(repo.clone(), cx);
                    }
                });
                if !dialog.read(cx).picked_repo(&repo.key) {
                    let error = failed(format!("The person's GitHub sign-in can't read {asked}."));
                    return self.agent_create_refuse(error, window, cx);
                }
            }
        }
        if let Some(create) = self.groups.agent_create.as_mut() {
            create.pressed = true;
        }
        if local {
            if !dialog.read(cx).can_make_here(cx) {
                let error = failed("Nexus can't make the project's folder on this computer.");
                return self.agent_create_refuse(error, window, cx);
            }
            dialog.update(cx, |dialog, cx| dialog.make_here(cx));
        } else {
            if let Some(why) = dialog.read(cx).blocked(cx) {
                let why = if why.is_empty() { "New project can't create it now." } else { why };
                return self.agent_create_refuse(failed(why), window, cx);
            }
            dialog.update(cx, |dialog, cx| dialog.submit(window, cx));
        }
        // Local mode with no repository adds the folder at once, and the dialog is gone already.
        self.agent_create_step(window, cx);
    }

    /// After Create: a refusal, a project made with a step missing, or a clone that failed ends the call here. A
    /// project made whole ends it on `ProjectsEvent::Made`, and a folder added when the dialog goes.
    fn agent_create_watch(&mut self, dialog: &Entity<NewProjectDialog>, window: &mut Window, cx: &mut Context<Self>) {
        match agent_ending(dialog.read(cx), cx) {
            // Nothing was made: the dialog closes, as on any refusal before Create.
            Some(Ending::Refused(error)) => self.agent_create_refuse(error, window, cx),
            // Something was made, or cloned: the dialog stays on its Retry.
            Some(Ending::Stuck(error)) => self.agent_create_answer(Err(error), cx),
            Some(Ending::Partial(result)) => {
                let result = self.agent_made(result);
                self.agent_create_answer(Ok(result), cx);
            }
            None => {}
        }
    }

    /// The dialog went. In Local mode after Make it on this computer, the folder is the project; otherwise the person
    /// closed it before the project was made.
    fn agent_dialog_gone(&mut self, pressed: bool, cx: &mut Context<Self>) {
        let local = !self.org_scope.projects_mode.read(cx).mode().gateway();
        if pressed && local {
            let name = self.groups.agent_create.as_ref().map(|create| create.name.clone()).unwrap_or_default();
            let folder = super::new_project::default_project_folder(&name)
                .map(|folder| folder.to_string_lossy().into_owned());
            let result = self.agent_made(json!({ "folder": folder }));
            return self.agent_create_answer(Ok(result), cx);
        }
        // Gateway mode: `ProjectsEvent::Made` answers first when the project was made whole.
        self.agent_create_answer(Err(failed("New project was closed before the project was made.")), cx);
    }
}

/// How an agent's create ended after Create, when it ended other than made whole.
enum Ending {
    /// Nothing was made.
    Refused(OrchError),
    /// Local mode: the folder could not be made, or a clone failed. The dialog stays on Retry.
    Stuck(OrchError),
    /// Gateway mode: the project was made with a step missing (`{"project_id", "missing"}`).
    Partial(Value),
}

/// What `dialog` and the projects model say of the agent's create after Create; None while it runs, or once made whole
/// (`ProjectsEvent::Made` answers that).
fn agent_ending(dialog: &NewProjectDialog, cx: &App) -> Option<Ending> {
    if let Some(why) = &dialog.folder_error {
        return Some(Ending::Stuck(failed(why.to_string())));
    }
    if let Some(clones) = dialog.clones.as_ref().filter(|clones| !clones.busy() && !clones.all_done()) {
        let failed_repos: Vec<String> = clones
            .repos
            .iter()
            .filter_map(|repo| match &repo.state {
                CloneState::Failed(why) => Some(format!("{} ({why})", repo.full_name)),
                _ => None,
            })
            .collect();
        return Some(Ending::Stuck(failed(format!(
            "These repositories didn't clone: {}. New project is open on Retry.",
            failed_repos.join(", ")
        ))));
    }
    let mode = dialog.mode.read(cx);
    let creating = mode.creating().filter(|creating| !creating.busy())?;
    if let Some((why, _)) = creating.refused.as_ref().filter(|_| creating.project.is_none()) {
        return Some(Ending::Refused(failed(why.clone())));
    }
    let project = creating.project.as_ref()?;
    let missing: Vec<String> = creating.missing().iter().map(|write| step_label(&write.step)).collect();
    (!missing.is_empty()).then(|| Ending::Partial(json!({"project_id": project.id, "missing": missing})))
}
