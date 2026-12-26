//! "Setting up {project} on {server}" (design `pag_CAq2QUD3PExg`, boards S3 and S4): the set-up dialog
//! (`project_clone_here.rs`) with one of the person's servers as its place. It does what it does on this computer,
//! through the server's host: it finds the folder `~/<project>` there, or its first free sibling
//! (`project_clone_here_folder.rs`), clones each repository into it (`wb_project_clone`), runs the project's setup
//! there (`wb_folder_setup_run`; a host too old for it skips it), then adds the folder as the host's project
//! (`wb_project_add`) and keeps it as the Gateway project's own copy on that server
//! (`project_groups_server_links.rs`). The dialog's Minimize, chip, Ready, Failed and Cancel work as on this computer.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::*;
use nexus_workbench::dirs::Dirs;
use nexus_workbench::event::SetupStatus;
use nexus_workbench::folder_setup::FolderRun;
use serde_json::{Value, json};

use super::Workspace;
use super::folder_setup_run::ran;
use super::new_project::folder_name;
use super::project_clone_here::{CloneHere, CloneHereDialog};
use super::project_clone_here_folder::free_folder;
use super::project_clone_here_setup::SetupStep;
use crate::models::local_clone::{Cloner, LocalClones};

/// A `wb_*` call on the server's host, answered as the host answers it: `Machines::call`, or a test's stand-in.
pub(super) type ServerCall = Arc<dyn Fn(&str, Value) -> BoxFuture<'static, Result<Value, String>> + Send + Sync>;

/// How often a clone's progress is read on the server, as Add a project's clone form reads it.
const POLL: std::time::Duration = super::clone_form::POLL;

/// The server a set-up runs on.
#[derive(Clone)]
pub(super) struct OnServer {
    pub id: String,
    pub name: String,
    pub call: ServerCall,
    /// Its host runs a folder's setup when asked (`folder-setup-run`). An older one skips the setup.
    pub runs_setup: bool,
    /// Its home folder, once read: the folder shows from it as `~/…`.
    pub home: Option<PathBuf>,
}

/// The calls to server `machine`'s host. Tests never reach a server: their calls fail at once unless a test gives its
/// own.
pub(super) fn server_call(machine: &str) -> ServerCall {
    if cfg!(test) {
        return Arc::new(|_, _| async { Err("No server in tests.".to_string()) }.boxed());
    }
    let machine = machine.to_string();
    Arc::new(move |call, args| {
        let answer = crate::machines::get().call(&machine, call, args);
        async move {
            answer
                .await
                .unwrap_or_else(|_| Err("The server's answer was lost.".into()))
        }
        .boxed()
    })
}

/// A call, waited for. Call it off the UI thread.
fn ask(call: &ServerCall, name: &str, args: Value) -> Result<Value, String> {
    futures::executor::block_on(call(name, args))
}

/// A path as the server reads it: a Linux path, whatever this computer's separator.
pub(super) fn remote(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The folders in `folder` on the server (`wb_dirs`); None when nothing is there. A file in its place, or a folder
/// that can't be read, counts as taken.
fn entries(call: &ServerCall, folder: &Path) -> Option<Vec<String>> {
    match ask(call, "wb_dirs", json!({ "path": remote(folder) })) {
        Ok(listed) => Some(
            serde_json::from_value::<Dirs>(listed)
                .map(|listed| listed.dirs.into_iter().map(|dir| dir.name).collect())
                .unwrap_or_else(|_| vec![String::new()]),
        ),
        Err(error) if error.starts_with("No folder at") => None,
        Err(_) => Some(vec![String::new()]),
    }
}

/// The server's home folder, and the folder a set-up of project `name` clones into there: `~/<its folder name>`, the
/// name rule of this computer's (`new_project::folder_name`), or its first free sibling. `dirs` are the project's
/// repository folders.
pub(super) fn server_folder(call: &ServerCall, name: &str, dirs: &[String]) -> Result<(PathBuf, PathBuf), String> {
    let home = ask(call, "wb_dirs", json!({ "path": "~" }))?;
    let home = serde_json::from_value::<Dirs>(home).map_err(|_| "The server answered something else.".to_string())?;
    let home = PathBuf::from(home.path);
    let base = PathBuf::from(format!("{}/{}", remote(&home), folder_name(name)));
    let folder = free_folder(&base, dirs, |folder| entries(call, folder))
        .ok_or_else(|| "There is no free folder for this project in the server's home folder.".to_string())?;
    Ok((home, folder))
}

/// Clones a repository into the project's folder on the server, reading git's progress there as it goes. A repository
/// an earlier set-up already cloned there stays as it is. The clone is one of the folder's repositories, not a
/// project of the server's own, so it leaves the server's list once it is in.
pub(super) fn server_cloner(call: ServerCall) -> Cloner {
    Arc::new(move |full_name, folder, progress| {
        let name = full_name.rsplit('/').next().unwrap_or(full_name);
        if entries(&call, folder).is_some_and(|there| there.iter().any(|entry| entry == name)) {
            return Ok(());
        }
        let request = uuid::Uuid::new_v4().to_string();
        let args = json!({ "source": full_name, "parent": remote(folder), "requestId": request });
        let mut clone = call("wb_project_clone", args);
        let answer = loop {
            if let Some(answer) = (&mut clone).now_or_never() {
                break answer;
            }
            std::thread::sleep(POLL);
            if let Ok(stage) = ask(&call, "wb_project_clone_progress", json!({ "requestId": request }))
                && let Some(word) = stage["stage"].as_str()
            {
                let percent = stage["percent"].as_u64().and_then(|percent| u8::try_from(percent).ok());
                progress(word.to_string(), percent);
            }
        };
        let project = answer.map_err(|error| crate::machine_view::plain_error(&error))?;
        if let Some(id) = project["id"].as_str()
            && let Err(error) = ask(&call, "wb_project_remove", json!({ "projectId": id }))
        {
            log::warn!("the clone of {full_name} stays in the server's list: {error}");
        }
        Ok(())
    })
}

/// The setup step on the server, once every repository is in: its host runs it (`wb_folder_setup_run`). A host too
/// old for that, or one with nothing to run, skips it. A call that fails is a failed setup, which never stops the
/// set-up.
pub(super) fn server_setup(call: &ServerCall, runs_setup: bool, folder: &Path) -> SetupStep {
    if !runs_setup {
        return SetupStep::Skipped;
    }
    match ask(call, "wb_folder_setup_run", json!({ "folder": remote(folder) })) {
        Ok(Value::Null) => SetupStep::Skipped,
        Ok(run) => SetupStep::Ended(
            serde_json::from_value::<FolderRun>(run)
                .unwrap_or_else(|_| ran(SetupStatus::Failed, "The server answered something else.\n")),
        ),
        Err(error) => SetupStep::Ended(ran(SetupStatus::Failed, &format!("{error}\n"))),
    }
}

/// The folder as the dialog shows it: `devbox:~/nexus-lab`. Before it is found, the folder it looks for first.
pub(super) fn shown_on(server: &OnServer, folder: Option<&Path>, project: &str) -> String {
    let Some(folder) = folder else {
        return first_folder_on(&server.name, project);
    };
    let path = remote(folder);
    let path = match server.home.as_deref().map(remote) {
        Some(home) if path == home => "~".to_string(),
        Some(home) => match path.strip_prefix(&format!("{home}/")) {
            Some(rest) => format!("~/{rest}"),
            None => path,
        },
        None => path,
    };
    format!("{}:{path}", server.name)
}

/// The folder Set up looks for first on server `server` (its name): `devbox:~/nexus-lab`.
pub(super) fn first_folder_on(server: &str, project: &str) -> String {
    format!("{server}:~/{}", folder_name(project))
}

impl CloneHereDialog {
    /// The dialog on server `server`: it clones there, and finds its folder there as it starts.
    pub(super) fn on_server(mut self, server: OnServer) -> Self {
        self.cloner = server_cloner(server.call.clone());
        self.folder = None;
        self.server = Some(server);
        self
    }

    /// Start on the server: find the folder there first, unless it is known; then clone into it.
    pub(super) fn start_on_server(&mut self, server: OnServer, cx: &mut Context<Self>) {
        if let Some(folder) = self.folder.clone() {
            self.folder_error = None;
            self.clones = Some(LocalClones::new(folder, self.repos.clone()));
            if self.repos.is_empty() {
                self.open(cx);
            } else {
                self.run(cx);
            }
            return;
        }
        let dirs = super::project_clone_here_folder::repo_dirs(&self.repos);
        let name = self.name.clone();
        let found = cx.background_spawn(async move { server_folder(&server.call, &name, &dirs) });
        self.finding = Some(cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                this.finding = None;
                match found {
                    Ok((home, folder)) => {
                        if let Some(server) = this.server.as_mut() {
                            server.home = Some(home);
                        }
                        this.folder = Some(folder);
                        this.start(cx);
                    }
                    Err(why) => {
                        this.folder_error = Some(crate::machine_view::plain_error(&why).into());
                        cx.notify();
                    }
                }
            });
        }));
        cx.notify();
    }

    /// Where it sets up, in words: "this computer", or the server's name.
    pub(super) fn place_name(&self) -> String {
        match &self.server {
            Some(server) => server.name.clone(),
            None => "this computer".into(),
        }
    }
}

impl CloneHere {
    /// Gateway project `project`'s set-up on server `server`: from New session's Runs on, or Project settings ›
    /// Servers. False when the project isn't listed, and nothing opens.
    pub(super) fn open_on_server(
        workspace: &mut Workspace,
        project: &str,
        server: &str,
        from_new_session: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> bool {
        let mode = workspace.org_scope.projects_mode.read(cx);
        let Some(summary) = mode
            .gateway_projects()
            .and_then(|listed| listed.projects.iter().find(|listed| listed.id == project).cloned())
        else {
            return false;
        };
        let name = mode.name_of(&summary);
        let on = OnServer {
            id: server.to_string(),
            name: workspace
                .servers
                .iter()
                .find(|listed| listed.id == server)
                .map_or_else(|| server.to_string(), |listed| listed.name.clone()),
            call: server_call(server),
            runs_setup: crate::machines::get().has_feature(server, nexus_workbench::folder_setup::FEATURE),
            home: None,
        };
        CloneHere::open(workspace, &summary, name, from_new_session, Some(on), window, cx);
        true
    }

    /// The repositories are in `folder` on the server: its host adds the folder as its own project, and that becomes
    /// the Gateway project's copy there. Then New session opens in it, as on this computer; minimized, the chip says
    /// Ready and its click opens it.
    pub(super) fn add_on_server(
        dialog: &Entity<CloneHereDialog>,
        folder: &Path,
        stays: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let (project, server) = {
            let dialog = dialog.read(cx);
            (dialog.project_id.clone(), dialog.server.clone())
        };
        let Some(server) = server else {
            return;
        };
        let added = (server.call)("wb_project_add", json!({ "path": remote(folder), "own": true }));
        let dialog = dialog.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let added = added.await.and_then(|added| {
                added["id"]
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "The server answered something else.".to_string())
            });
            let _ = this.update_in(cx, |workspace, window, cx| {
                let Some(dialog) = dialog.upgrade() else {
                    return;
                };
                let local = match added {
                    Ok(local) => local,
                    Err(why) => {
                        let why = crate::machine_view::plain_error(&why);
                        dialog.update(cx, |dialog, cx| dialog.refused(why.into(), cx));
                        return;
                    }
                };
                workspace
                    .groups
                    .groups
                    .replace_gateway_server_link(&server.id, &local, &project);
                workspace.save_groups();
                CloneHere::added_on_server(workspace, &dialog, local, stays, window, cx);
            });
        })
        .detach();
    }

    /// The folder is the project's copy on the server now. Minimized, the chip turns to Ready; else the dialog closes,
    /// unless a failed setup keeps it, and the waiting session opens there.
    fn added_on_server(
        workspace: &mut Workspace,
        dialog: &Entity<CloneHereDialog>,
        local: String,
        stays: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let Some(here) = workspace.groups.clone_here.as_mut() else {
            return;
        };
        if here.dialog != *dialog {
            return;
        }
        if dialog.read(cx).minimized.is_some() {
            here.local = Some(local);
            CloneHere::mark_ready(workspace, cx);
        } else {
            let opens = here.from_new_session;
            if !stays {
                workspace.groups.clone_here = None;
            }
            if opens {
                workspace.open_new_code_in(local, window, cx);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
#[path = "project_clone_server_tests.rs"]
mod tests;
