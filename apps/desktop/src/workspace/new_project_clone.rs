//! Local mode's "Make it on this computer" with repositories picked (design `pag_efI7bKnKBTc3`, L-CLONING): the dialog
//! stays, its fields lock, and each repository is cloned in turn into the project's folder, its chip showing where it
//! stands. When all are cloned, the window adds the folder as the project (`DialogEvent::MakeHere`). A failed clone
//! leaves the others going; then the footer offers Retry and "Open project" without the ones that failed
//! (L-CLONE-FAILED). The states are `models/local_clone.rs`; the look is `new_project_clone_view.rs`.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::*;

use super::new_project::{DialogEvent, NewProjectDialog};
use crate::models::local_clone::{CloneState, LocalClones};

/// How often a running clone's chip reads git's progress.
const POLL: Duration = Duration::from_millis(250);

impl NewProjectDialog {
    /// Whether a clone runs or waits to: the dialog can't close.
    pub fn cloning(&self) -> bool {
        self.clones.as_ref().is_some_and(LocalClones::busy)
    }

    /// Where `key`'s clone stands, once the clones started.
    pub fn clone_state(&self, key: &str) -> Option<&CloneState> {
        self.clones.as_ref()?.state(key)
    }

    pub(super) fn start_clones(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        if let Err(error) = std::fs::create_dir_all(&folder) {
            self.folder_error = Some(format!("The folder could not be made: {error}").into());
            cx.notify();
            return;
        }
        let repos = self.repos.iter().map(|repo| (repo.key.clone(), repo.full_name.clone()));
        self.clones = Some(LocalClones::new(folder, repos));
        self.picker = None;
        self.run_clones(cx);
    }

    /// Retry: the failed ones are cloned again; the ones cloned stay.
    pub fn retry_clones(&mut self, cx: &mut Context<Self>) {
        if self.cloning() {
            return;
        }
        if let Some(clones) = self.clones.as_mut() {
            clones.retry();
        }
        self.run_clones(cx);
    }

    /// "Open project" after a failure: the project is the folder with what was cloned.
    pub fn open_cloned(&mut self, cx: &mut Context<Self>) {
        if let Some(clones) = self.clones.as_ref().filter(|clones| !clones.busy()) {
            cx.emit(DialogEvent::MakeHere(clones.folder.clone()));
        }
    }

    /// Clone each waiting repository in turn, off the UI thread; at the end, with all cloned, the project is made.
    fn run_clones(&mut self, cx: &mut Context<Self>) {
        let (cloner, seen) = (self.cloner.clone(), self.clone_seen.clone());
        cx.notify();
        self.clone_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, cx| {
                    let clones = this.clones.as_mut()?;
                    let index = clones.next()?;
                    let repo = &mut clones.repos[index];
                    repo.state = CloneState::Running {
                        stage: "Starting".into(),
                        percent: None,
                    };
                    cx.notify();
                    Some((index, repo.full_name.clone(), clones.folder.clone()))
                });
                let Ok(Some((index, full_name, folder))) = next else {
                    break;
                };
                if let Ok(mut seen) = seen.lock() {
                    *seen = None;
                }
                let job = {
                    let (cloner, seen) = (cloner.clone(), seen.clone());
                    cx.background_spawn(async move {
                        cloner(&full_name, &folder, &|stage, percent| {
                            if let Ok(mut seen) = seen.lock() {
                                *seen = Some((stage, percent));
                            }
                        })
                    })
                };
                let poll = this.update(cx, |_, cx| {
                    cx.spawn(async move |this, cx| {
                        loop {
                            cx.background_executor().timer(POLL).await;
                            let running = this.update(cx, |this, cx| this.take_progress(index, cx));
                            if !matches!(running, Ok(true)) {
                                break;
                            }
                        }
                    })
                });
                let ended = job.await;
                drop(poll);
                let _ = this.update(cx, |this, cx| {
                    if let Some(repo) = this.clones.as_mut().and_then(|clones| clones.repos.get_mut(index)) {
                        repo.state = match ended {
                            Ok(()) => CloneState::Done,
                            Err(why) => CloneState::Failed(why),
                        };
                    }
                    cx.notify();
                });
            }
            let _ = this.update(cx, |this, cx| {
                if this.clones.as_ref().is_some_and(LocalClones::all_done) {
                    this.open_cloned(cx);
                }
            });
        }));
    }
}

impl NewProjectDialog {
    /// Copy git's last word into clone `index`'s chip. False once that clone no longer runs.
    fn take_progress(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let said = self.clone_seen.lock().ok().and_then(|mut seen| seen.take());
        let Some(repo) = self.clones.as_mut().and_then(|clones| clones.repos.get_mut(index)) else {
            return false;
        };
        if !matches!(repo.state, CloneState::Running { .. }) {
            return false;
        }
        if let Some((stage, percent)) = said {
            repo.state = CloneState::Running { stage, percent };
            cx.notify();
        }
        true
    }
}
