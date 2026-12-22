//! Servers' Choose… (design `pag_CAq2QUD3PExg`, board S2): pick a folder on the server, browsed through its host
//! (`wb_dirs`) in Add a project's folder field, never the local file picker. The line under it says which of the
//! project's repositories the folder holds, so the right one is plain before the click. Use this folder adds it as
//! the server's own project and links it to the Gateway project there.

use std::rc::Rc;

use futures::FutureExt as _;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::dirs::Dirs;
use serde_json::json;

use super::super::new_project_view::title_row;
use super::super::project_clone_server::server_call;
use super::super::project_dialog::browser::{BrowserEvent, Fetch, FolderBrowser};
use super::super::project_settings_servers::{Servers, tilde};
use super::dialogs::{dialog_body, footer};
use super::view::failure;
use super::{Dialog, ProjectPage};
use crate::palette::Palette;

/// The open Choose…: its server, the project's repositories (`owner/name`) and the folder field.
pub(in crate::workspace) struct Browse {
    pub server: String,
    pub name: String,
    pub repos: Vec<String>,
    pub browser: Entity<FolderBrowser>,
    pub adding: bool,
    pub problem: Option<SharedString>,
    _events: Subscription,
}

/// Which of `repos` (`owner/name`) folder `listed` holds: each in a folder of its name, or the folder itself when it
/// is the one repository.
pub(super) fn held<'a>(listed: &Dirs, repos: &'a [String]) -> Vec<&'a str> {
    let dir = |full_name: &'a str| full_name.rsplit('/').next().unwrap_or(full_name);
    let own = listed.path.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    repos
        .iter()
        .map(String::as_str)
        .filter(|full_name| {
            listed.dirs.iter().any(|child| child.name == dir(full_name))
                || (repos.len() == 1 && listed.branch.is_some() && own == dir(full_name))
        })
        .collect()
}

/// The line under the field: which of the project's `total` repositories the folder holds.
pub(super) fn held_line(held: &[&str], total: usize) -> String {
    match (held, total) {
        ([], _) => "Holds none of this project's repositories.".into(),
        ([one], 1) => format!("Holds {one}: this project's repository."),
        ([a, b], 2) => format!("Holds {a} and {b}: both of this project's repositories."),
        (all, n) if all.len() == n => format!("Holds all {n} of this project's repositories."),
        (some, n) => format!(
            "Holds {}: {} of this project's {n} repositories.",
            some.join(", "),
            some.len()
        ),
    }
}

/// How the field reads server `server`'s folders.
fn fetch(server: &str) -> Fetch {
    let call = server_call(server);
    Rc::new(move |path: String| {
        let answer = call("wb_dirs", json!({ "path": path }));
        async move { serde_json::from_value(answer.await?).map_err(|error| error.to_string()) }.boxed_local()
    })
}

impl ProjectPage {
    /// Choose… on server `server` (named `name`): the folder field opens on its home.
    pub(super) fn open_browse(&mut self, server: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let repos = self
            .project(cx)
            .map(|project| project.repos.into_iter().map(|repo| repo.full_name).collect())
            .unwrap_or_default();
        let fetch = fetch(&server);
        let browser = cx.new(|cx| FolderBrowser::new("~/".into(), Some(fetch), window, cx));
        let events = cx.subscribe(&browser, |this, _, event: &BrowserEvent, cx| match event {
            BrowserEvent::Submit => this.use_browsed(cx),
        });
        cx.observe(&browser, |_, _, cx| cx.notify()).detach();
        self.open_dialog(
            Dialog::Browse(Browse {
                server,
                name,
                repos,
                browser,
                adding: false,
                problem: None,
                _events: events,
            }),
            cx,
        );
    }

    /// Use this folder: the server's host adds it as its own project, and it becomes the project's copy there. A
    /// refusal shows in the dialog.
    pub(super) fn use_browsed(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Browse(browse)) = &mut self.dialog else {
            return;
        };
        let Some(target) = browse.browser.read(cx).target(cx).filter(|_| !browse.adding) else {
            return;
        };
        let Some(id) = self.gateway_id().map(str::to_string) else {
            return;
        };
        let Some(Dialog::Browse(browse)) = &mut self.dialog else {
            return;
        };
        browse.adding = true;
        browse.problem = None;
        let server = browse.server.clone();
        let added = server_call(&server)("wb_project_add", json!({ "path": target.path, "own": true }));
        cx.spawn(async move |this, cx| {
            let added = added.await.and_then(|added| {
                added["id"]
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "The server answered something else.".to_string())
            });
            let _ = this.update(cx, |this, cx| {
                match added {
                    Ok(project) => {
                        this.dialog = None;
                        let _ = this
                            .host
                            .update(cx, |workspace, cx| Servers::link(workspace, &id, &server, project, cx));
                    }
                    Err(why) => {
                        if let Some(Dialog::Browse(browse)) = &mut this.dialog {
                            browse.adding = false;
                            browse.problem = Some(crate::machine_view::plain_error(&why).into());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The dialog's parts: its title, the field with what the folder holds, and the footer with the folder.
    pub(super) fn browse_content(&self, browse: &Browse, palette: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let browser = browse.browser.read(cx);
        let target = browser.target(cx);
        let held = browser
            .listed(cx)
            .filter(|listed| target.as_ref().is_some_and(|target| target.path == listed.path))
            .map(|listed| held_line(&held(listed, &browse.repos), browse.repos.len()));
        let blocked = browser.blocked(cx);
        let mut body = v_flex().child(div().mt(px(4.)).child(browse.browser.clone()));
        if let Some(line) = held {
            body = body.child(
                div()
                    .debug_selector(|| "project-server-browse-held".into())
                    .mt(px(10.))
                    .text_size(px(12.5))
                    .text_color(palette.muted)
                    .child(line),
            );
        }
        if let Some(problem) = &browse.problem {
            body = body.child(
                div().mt(px(12.)).child(
                    failure(
                        "project-server-browse-failed",
                        "Couldn't use it.",
                        problem.clone(),
                        None,
                        palette,
                    )
                    .mb(px(0.)),
                ),
            );
        }
        let note = target
            .as_ref()
            .map(|target| SharedString::from(format!("{}:{}", browse.name, tilde(&target.path))));
        vec![
            title_row(
                "project-server-browse-close",
                format!("Pick a folder on {}", browse.name),
                !browse.adding,
                palette,
                cx.listener(|this, _, _, cx| this.close_dialog(cx)),
            )
            .into_any_element(),
            dialog_body(body, palette),
            footer(
                note,
                "Use this folder",
                target.is_some() && !blocked && !browse.adding,
                false,
                palette,
                cx.listener(|this, _, _, cx| this.use_browsed(cx)),
                cx,
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use nexus_workbench::dirs::{Dir, Dirs};

    use super::{held, held_line};

    fn listed(path: &str, branch: Option<&str>, names: &[&str]) -> Dirs {
        Dirs {
            path: path.into(),
            branch: branch.map(String::from),
            project_id: None,
            dirs: names
                .iter()
                .map(|name| Dir {
                    name: (*name).into(),
                    branch: Some("main".into()),
                    project_id: None,
                })
                .collect(),
            truncated: false,
        }
    }

    #[test]
    fn a_folder_holds_the_repositories_in_folders_of_their_names() {
        let repos = vec!["nexus-xyz/nexus".to_string(), "nexus-xyz/web".to_string()];
        let lab = listed("/home/me/code/nexus-lab", None, &["nexus", "web", "notes"]);
        assert_eq!(held(&lab, &repos), ["nexus-xyz/nexus", "nexus-xyz/web"]);
        let scratch = listed("/home/me/scratch", None, &["web"]);
        assert_eq!(held(&scratch, &repos), ["nexus-xyz/web"]);
        // The one repository itself, cloned as the folder.
        let one = vec!["acme/payments".to_string()];
        assert_eq!(
            held(&listed("/home/me/payments", Some("main"), &[]), &one),
            ["acme/payments"]
        );
        assert!(
            held(&listed("/home/me/payments", None, &[]), &one).is_empty(),
            "not a repository"
        );
    }

    #[test]
    fn the_line_says_how_many_of_the_project_s_repositories_it_holds() {
        assert_eq!(held_line(&[], 2), "Holds none of this project's repositories.");
        assert_eq!(held_line(&["a/x"], 1), "Holds a/x: this project's repository.");
        assert_eq!(
            held_line(&["a/x", "a/y"], 2),
            "Holds a/x and a/y: both of this project's repositories."
        );
        assert_eq!(
            held_line(&["a/x", "a/y", "a/z"], 3),
            "Holds all 3 of this project's repositories."
        );
        assert_eq!(held_line(&["a/x"], 3), "Holds a/x: 1 of this project's 3 repositories.");
    }
}
