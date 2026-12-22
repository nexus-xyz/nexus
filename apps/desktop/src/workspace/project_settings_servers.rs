//! Project settings › Servers (design `pag_CAq2QUD3PExg`, boards S0–S6): the person's servers for one Gateway project,
//! and the project's own copy on each. The page reads a [`Servers`] from the window as it draws, and each change goes
//! back through one function here. A server's copy is the folder linked to the project there
//! (`project_groups_server_links.rs`); unlinking forgets the link and leaves the folder on the server.

use gpui_kit::*;
use nexus_remote::machine::Status;

use super::Workspace;
use super::project_clone_here::CloneHere;
use super::project_clone_server::first_folder_on;
use super::project_settings_here::{HereRepo, RunsHere, SettingUp, repos_in, setting_up};

/// Whether a server can take a set-up now (board S6).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Reach {
    Ready,
    /// It connects, or its host updates: wait.
    Connecting,
    /// Connected, but its host is not signed in to Nexus.
    SignIn,
    /// Why it can't be reached, in plain words.
    CantConnect(String),
}

/// What a server's status means for a set-up there.
pub(super) fn reach(status: &Status) -> Reach {
    match status {
        Status::Connected { host, .. } if host.org.is_none() => Reach::SignIn,
        Status::Connected { .. } => Reach::Ready,
        Status::Connecting { .. } | Status::Updating => Reach::Connecting,
        Status::NeedsUpdate { host, .. } => Reach::CantConnect(format!(
            "It runs Nexus host {}, which this app can't talk to. Update it in Settings › Servers.",
            host.version
        )),
        Status::Unreachable { error, .. } => {
            let (reason, raw) = crate::machine_view::plain_reason(error);
            Reach::CantConnect(reason.unwrap_or(raw).to_string())
        }
        Status::Closed => Reach::CantConnect("It is offline.".into()),
    }
}

/// A path on a server as a person reads it: its home is `~`.
pub(super) fn tilde(path: &str) -> String {
    let rest = path.strip_prefix("/root").or_else(|| {
        ["/home/", "/Users/"].iter().find_map(|home| {
            let user = path.strip_prefix(home)?;
            Some(user.find('/').map_or("", |at| &user[at..]))
        })
    });
    match rest {
        Some("") => "~".into(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// The server the tab shows: the one picked, while it is still listed, else the first.
pub(super) fn picked<'a>(servers: &'a [ServerPill], want: Option<&str>) -> Option<&'a ServerPill> {
    servers
        .iter()
        .find(|server| Some(server.id.as_str()) == want)
        .or_else(|| servers.first())
}

/// One server in the tab's row of pills.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ServerPill {
    pub id: String,
    pub name: String,
    pub reach: Reach,
}

/// The project's copy on the picked server.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Copy {
    /// Not set up there: where Set up would clone it.
    None {
        clone_to: String,
    },
    /// Its set-up dialog, minimized while it clones there.
    SettingUp(SettingUp),
    Linked(Linked),
}

/// A folder on the server linked as the project's copy (board S5).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Linked {
    /// The server's project for the folder.
    pub project: String,
    /// `devbox:~/nexus-lab`; None until the server's projects are read.
    pub folder: Option<String>,
    pub repos: Vec<HereRepo>,
    /// Whether agents trust the folder there; None until read.
    pub trusted: Option<bool>,
    pub trust_saving: bool,
    pub trust_reading: bool,
    /// Where new sessions run, with this server offered.
    pub runs: RunsHere,
}

/// The tab, as the page draws it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Servers {
    pub pills: Vec<ServerPill>,
    /// The picked server, its reach and the project's copy there; None with no server (board S0).
    pub picked: Option<(ServerPill, Copy)>,
    /// How many repositories the project has.
    pub repos: usize,
}

/// The project's repositories, `(key, owner/name)`, and its name, as the list has them.
fn project_of(workspace: &Workspace, id: &str, cx: &App) -> (String, Vec<(String, String)>) {
    let mode = workspace.org_scope.projects_mode.read(cx);
    let Some(project) = mode
        .gateway_projects()
        .and_then(|listed| listed.projects.iter().find(|project| project.id == id))
    else {
        return (id.to_string(), Vec::new());
    };
    let repos = project
        .repos
        .iter()
        .map(|repo| (repo.key.clone(), repo.full_name.clone()))
        .collect();
    (mode.name_of(project), repos)
}

/// The window reads and changes the tab through these. They take the window explicitly: the servers, the links and
/// trust are the window's.
impl Servers {
    /// The tab for Gateway project `id`, on server `want` when it is listed.
    pub(super) fn of(workspace: &Workspace, id: &str, want: Option<&str>, cx: &App) -> Servers {
        let pills: Vec<ServerPill> = workspace
            .servers
            .iter()
            .map(|server| ServerPill {
                id: server.id.clone(),
                name: server.name.clone(),
                reach: reach(&server.status),
            })
            .collect();
        let (name, repos) = project_of(workspace, id, cx);
        let picked = picked(&pills, want).cloned().map(|server| {
            let copy = Servers::copy_on(workspace, id, &server, &name, &repos, cx);
            (server, copy)
        });
        Servers {
            pills,
            picked,
            repos: repos.len(),
        }
    }

    fn copy_on(
        workspace: &Workspace,
        id: &str,
        server: &ServerPill,
        name: &str,
        repos: &[(String, String)],
        cx: &App,
    ) -> Copy {
        let groups = &workspace.groups.groups;
        let Some(project) = groups.gateway_server_copy(&server.id, id).map(str::to_string) else {
            return match setting_up(workspace, id, Some(&server.id), cx) {
                Some(setting_up) => Copy::SettingUp(setting_up),
                None => Copy::None {
                    clone_to: first_folder_on(&server.name, name),
                },
            };
        };
        let folder = crate::machines::get()
            .projects_on(&server.id)
            .into_iter()
            .find(|listed| listed.id == project)
            .map(|listed| format!("{}:{}", server.name, tilde(&listed.path)));
        let trust = &workspace.claude_trust;
        let offline = workspace.org_scope.projects_mode.read(cx).offline();
        Copy::Linked(Linked {
            runs: RunsHere::of(workspace, id, offline, Some(&server.id)),
            folder,
            repos: repos_in(None, None, repos),
            trusted: trust.read.get(&project).map(|answer| answer.trusted == Some(true)),
            trust_saving: trust.saving.contains(&project),
            trust_reading: trust.menu_reading.contains_key(&project),
            project,
        })
    }

    /// Read whether agents trust the project's folder on `server`, as the tab shows it.
    pub(super) fn read(workspace: &mut Workspace, id: &str, server: &str, cx: &mut Context<Workspace>) {
        let Some(project) = workspace
            .groups
            .groups
            .gateway_server_copy(server, id)
            .map(str::to_string)
        else {
            return;
        };
        if !workspace.claude_trust.read.contains_key(&project)
            && !workspace.claude_trust.menu_reading.contains_key(&project)
        {
            workspace.read_project_trust(project, cx);
        }
    }

    /// Set up: the set-up dialog for `server` (board S3).
    pub(super) fn set_up(
        workspace: &mut Workspace,
        id: &str,
        server: &str,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        CloneHere::open_on_server(workspace, id, server, false, window, cx);
    }

    /// Server `server`'s project `project` (a folder its host added as its own) becomes Gateway project `id`'s copy
    /// there: Choose…'s Use this folder.
    pub(super) fn link(
        workspace: &mut Workspace,
        id: &str,
        server: &str,
        project: String,
        cx: &mut Context<Workspace>,
    ) {
        if workspace
            .groups
            .groups
            .replace_gateway_server_link(server, &project, id)
        {
            workspace.save_groups();
        }
        workspace.read_project_trust(project, cx);
        cx.notify();
    }

    /// Unlink this folder: sessions stop running in it. The folder and the server's project stay.
    pub(super) fn unlink(workspace: &mut Workspace, id: &str, server: &str, cx: &mut Context<Workspace>) {
        if workspace.groups.groups.remove_gateway_server_link(server, id).is_some() {
            workspace.save_groups();
        }
        cx.notify();
    }

    /// Trust (or stop trusting) the project's folder on `server`.
    pub(super) fn set_trust(
        workspace: &mut Workspace,
        id: &str,
        server: &str,
        trusted: bool,
        cx: &mut Context<Workspace>,
    ) {
        let Some(project) = workspace
            .groups
            .groups
            .gateway_server_copy(server, id)
            .map(str::to_string)
        else {
            return;
        };
        if workspace.claude_trust.saving.contains(&project) {
            return;
        }
        match workspace.runs(&project) {
            Some(runs) => workspace.save_project_trust(vec![(project, runs)], trusted, false, cx),
            None => workspace.refuse_read_only(cx),
        }
        cx.notify();
    }

    /// Try again: connect to `server` now.
    pub(super) fn retry(server: &str, cx: &mut Context<Workspace>) {
        if let Err(why) = crate::machines::get().reconnect(server) {
            log::warn!("reconnect {server}: {why}");
        }
        cx.notify();
    }

    /// Sign in: Settings › Servers signs the server in to Nexus.
    pub(super) fn sign_in(workspace: &mut Workspace, server: &str, window: &mut Window, cx: &mut Context<Workspace>) {
        crate::machines::get().ask_sign_in(server);
        Servers::add_server(workspace, window, cx);
    }

    /// Add a server…: Settings › Servers, where its add row is.
    pub(super) fn add_server(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
        workspace.open_settings(super::SettingsSection::Page(crate::pages::PageId::Servers), window, cx);
    }
}
