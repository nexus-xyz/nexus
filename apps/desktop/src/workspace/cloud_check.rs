//! Cloud picked for a project on this computer keeps the project. A cloud session starts by cloning a GitHub
//! repository, so the project needs one Cloud can reach: the folder's own GitHub remote, else its Gateway project's
//! first repository (a project's folder holds all its repositories and has no remote of its own). While GitHub's list
//! of the person's repositories is read, the project chip turns its ring and Send waits. The project menu opens only
//! when the project can't run in the cloud, and its first line says why (`render_project_menu`).
//!
//! A list GitHub cut short can't say a repository is missing from it, and a read that failed says nothing about the
//! repository: neither blocks the start, whose own refusal names what is wrong.

use gpui_kit::*;
use nexus_desktop_new_session::chips::ChipMark;

use super::cloud_view::{CloudUi, GithubRead};
use crate::cloud::CloudRepo;

/// A check of the repository Cloud starts from: the name the person sees for what they picked, for its words.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CloudCheck {
    pub name: SharedString,
}

/// What GitHub's list says of the repository.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Verdict {
    /// The list is still read.
    Checking,
    /// In the list, or the list was cut short and can't say.
    Ready,
    /// The whole list is read, and the repository is not in it.
    Unseen,
    /// GitHub did not answer.
    Unread,
}

pub(super) fn verdict(repo: &CloudRepo, read: &GithubRead) -> Verdict {
    match read {
        None => Verdict::Checking,
        Some(Err(_)) => Verdict::Unread,
        Some(Ok(list)) => {
            let key = super::repo_groups::cloud_repo_key(repo);
            let seen = key.is_some()
                && list
                    .repos
                    .iter()
                    .any(|listed| super::repo_groups::cloud_repo_key(listed) == key);
            if seen || !list.complete {
                Verdict::Ready
            } else {
                Verdict::Unseen
            }
        }
    }
}

pub(super) fn checking_line(name: &str) -> String {
    format!("Checking that {name} can run in the cloud…")
}

/// The project menu's first line when the folder has no GitHub repository to clone.
pub(super) fn no_repository_line(name: &str) -> String {
    format!("{name} isn't on GitHub, so Cloud has nothing to clone. Pick a repository, or run on this computer.")
}

/// The project menu's first line when GitHub's whole list does not have the repository.
pub(super) fn unseen_line(repo: &str) -> String {
    format!("Nexus can't see {repo} on GitHub. Pick a repository it can reach, or run on this computer.")
}

pub(super) fn unread_line(name: &str) -> String {
    format!("Couldn't reach GitHub to check {name}. It will still try to start.")
}

/// What settling the check asks of the window.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Settled {
    /// Still checking, or nothing to check.
    Nothing,
    /// The check is answered: the note a waiting Send left, if it is this one, goes.
    Answered { waited: SharedString },
    /// Cloud can't reach the repository: the project menu opens, its first line saying why.
    OpenMenu,
}

impl CloudUi {
    /// The check's verdict now. None when nothing is checked: Cloud is not picked, there is no project (`plain`), the
    /// repository was picked from GitHub's list, or no one is signed in to read the list (`reads`).
    pub(super) fn check_verdict(&self, plain: bool, reads: bool) -> Option<Verdict> {
        self.check.as_ref()?;
        if !self.on || plain || !reads {
            return None;
        }
        Some(verdict(self.repo.as_ref()?, &self.repos))
    }

    /// Why Send waits for the check, or can't go on: None once the check says nothing against it.
    pub(super) fn check_blocker(&self, plain: bool, reads: bool) -> Option<SharedString> {
        let name = &self.check.as_ref()?.name;
        match self.check_verdict(plain, reads)? {
            Verdict::Checking => Some(checking_line(name).into()),
            Verdict::Unseen => Some(unseen_line(&self.repo.as_ref()?.name).into()),
            Verdict::Ready | Verdict::Unread => None,
        }
    }

    /// The project chip's mark and hover while the check runs or found something (`WhereLook::project_mark`).
    pub(super) fn check_mark(&self, plain: bool, reads: bool) -> Option<(ChipMark, SharedString)> {
        let name = &self.check.as_ref()?.name;
        match self.check_verdict(plain, reads)? {
            Verdict::Checking => Some((ChipMark::Checking, checking_line(name).into())),
            Verdict::Unseen => Some((ChipMark::Attention, unseen_line(&self.repo.as_ref()?.name).into())),
            Verdict::Unread => Some((ChipMark::Attention, unread_line(name).into())),
            Verdict::Ready => None,
        }
    }

    /// The check began, or GitHub's list landed. A repository Cloud can reach ends the check; an unread list keeps the
    /// chip's alert, as the start still goes; one Cloud can't reach gets the menu's reason.
    pub(super) fn settle_check(&mut self, plain: bool, reads: bool) -> Settled {
        let Some(verdict) = self.check_verdict(plain, reads) else {
            return Settled::Nothing;
        };
        let name = self.check.as_ref().map(|check| check.name.clone()).unwrap_or_default();
        match verdict {
            Verdict::Checking => Settled::Nothing,
            Verdict::Ready | Verdict::Unread => {
                if verdict == Verdict::Ready {
                    self.check = None;
                }
                Settled::Answered {
                    waited: checking_line(&name).into(),
                }
            }
            Verdict::Unseen => {
                self.menu_reason = self.repo.as_ref().map(|repo| unseen_line(&repo.name).into());
                Settled::OpenMenu
            }
        }
    }
}

#[cfg(test)]
#[path = "cloud_check_tests.rs"]
mod tests;
