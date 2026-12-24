//! What "Write it" drafts a commit message or a pull request's text from.

use futures::future::join_all;
use nexus_protocol::workspace::{Against, ChangeStatus};
use nexus_workbench::draft::{BRANCH_COMMITS, Context, DIFF_CAP, Kind, STYLE_SUBJECTS, TEMPLATE_CAP};
use nexus_workbench::git::{PR_TEMPLATES, cut_at};
use serde_json::Value;

use super::changes::{MOST, cut_patch, write_file};
use super::files::Named;
use super::{CoreWorkspace, Got, Miss, json, picked, said};

impl CoreWorkspace {
    /// `wb_draft_context`. The protocol does not tell a new file that git tracks from one it does not, and a commit
    /// takes both, so each comes with its lines, after the files that were there before.
    pub(super) async fn draft_context(&self, repo: Option<&str>, args: &Value) -> Got<Value> {
        let kind: Kind = serde_json::from_value(args["kind"].clone()).map_err(|_| Miss::Elsewhere)?;
        let repo = repo.filter(|_| kind == Kind::Commit);
        let git = self.git(repo).await?;
        let (against, base) = match (kind, git.base_branch) {
            (Kind::Commit, _) => (Against::Head, None),
            (Kind::PullRequest, Some(base)) => (Against::Base, Some(base)),
            (Kind::PullRequest, None) => return said("This branch has no base to compare with."),
        };
        let files = picked(args)?;
        if files.is_some() && kind == Kind::PullRequest {
            // The protocol does not tell a file's committed lines from its later ones, and the computer can.
            return Err(Miss::Elsewhere);
        }
        // The files that others take room from can come late.
        let most = if files.is_some() { MOST } else { DIFF_CAP };
        let (mut diffs, more) = self.diffs(against, repo, most).await?;
        if let Some(files) = files {
            diffs.retain(|diff| {
                let paths = [Some(&diff.file.path), diff.file.from.as_ref()];
                paths.into_iter().flatten().any(|path| files.contains(path))
            });
        }
        diffs.sort_by_key(|file| file.file.status == ChangeStatus::Added);
        let mut diff = String::new();
        for file in &diffs {
            write_file(&mut diff, file);
        }
        let cut = cut_patch(&mut diff, DIFF_CAP) || more || diffs.iter().any(|file| file.too_large);

        // The branch's own commits are the first of the list.
        let own = base.as_ref().and(git.base).map_or(0, |base| base.ahead as usize);
        let mut subjects: Vec<String> = git.commits.into_iter().map(|commit| commit.subject).collect();
        let rest = subjects.split_off(own.min(subjects.len()));
        subjects.truncate(BRANCH_COMMITS);
        subjects.reverse();
        if diff.is_empty() && subjects.is_empty() {
            return match &base {
                None => said("Nothing to commit."),
                Some(base) => said(format!(
                    "Nothing to describe yet: this branch has no changes against {base}."
                )),
            };
        }
        json(Context {
            kind,
            branch: git.branch,
            template: match &base {
                Some(_) => self.template().await,
                None => None,
            },
            base,
            subjects: rest.into_iter().take(STYLE_SUBJECTS).collect(),
            commits: subjects,
            diff,
            cut,
            untracked: Vec::new(),
        })
    }

    /// The repository's pull request template, when the session's folder has one.
    async fn template(&self) -> Option<String> {
        let read = join_all(PR_TEMPLATES.iter().map(|name| self.first_page(Named::inside(name)))).await;
        let mut template = read.into_iter().flatten().find(|text| !text.trim().is_empty())?;
        cut_at(&mut template, TEMPLATE_CAP);
        Some(template)
    }
}
