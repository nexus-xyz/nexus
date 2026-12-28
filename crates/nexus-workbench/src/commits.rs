//! What the words of a commit or a pull request are drafted from.

use std::path::Path;

use crate::{Result, commit_files, draft, git};

/// [`crate::Workbench::draft_context`]'s reading, in `dir`.
pub(crate) fn draft_context_in(
    dir: &Path,
    kind: draft::Kind,
    made_from: Option<String>,
    files: Option<Vec<String>>,
) -> Result<draft::Context> {
    let branch = git::checked_out(dir);
    let (picked, mut untracked) = match (&files, kind) {
        (Some(files), draft::Kind::Commit) => {
            let (diff, cut, untracked) = commit_files::patch(dir, files, draft::DIFF_CAP)?;
            (Some((diff, cut)), untracked)
        }
        // The new ones among them are in the diff.
        (Some(_), draft::Kind::PullRequest) => (None, vec![]),
        (None, _) => (None, git::untracked_files(dir)?),
    };
    untracked.truncate(draft::UNTRACKED_NAMES);
    let mut context = draft::Context {
        kind,
        branch: branch.clone(),
        base: None,
        subjects: vec![],
        commits: vec![],
        template: None,
        diff: String::new(),
        cut: false,
        untracked,
    };
    match kind {
        draft::Kind::Commit => {
            context.subjects = git::subjects(dir, "HEAD", draft::STYLE_SUBJECTS);
            // A repository with no commit yet has no HEAD to compare with: its files are all untracked.
            if let Some(picked) = picked {
                (context.diff, context.cut) = picked;
            } else if !context.subjects.is_empty() {
                (context.diff, context.cut) = git::patch_since(dir, "HEAD", draft::DIFF_CAP)?;
            }
            if context.diff.is_empty() && context.untracked.is_empty() {
                return Err("Nothing to commit.".into());
            }
        }
        draft::Kind::PullRequest => {
            let base = branch
                .as_deref()
                .and_then(|branch| git::base_ref(dir, branch))
                .or(made_from)
                .ok_or_else(|| "This branch has no base to compare with.".to_string())?;
            let start = git::merge_base(dir, &base, "HEAD")?;
            context.commits = git::subjects(dir, &format!("{start}..HEAD"), draft::BRANCH_COMMITS);
            context.commits.reverse();
            context.subjects = git::subjects(dir, &base, draft::STYLE_SUBJECTS);
            (context.diff, context.cut) = match files {
                Some(files) => commit_files::branch_patch(dir, &start, &files, draft::DIFF_CAP)?,
                None => git::patch_since(dir, &start, draft::DIFF_CAP)?,
            };
            context.template = git::pull_request_template(dir, draft::TEMPLATE_CAP);
            if context.diff.is_empty() && context.untracked.is_empty() && context.commits.is_empty() {
                return Err(format!(
                    "Nothing to describe yet: this branch has no changes against {base}."
                ));
            }
            context.base = Some(base);
        }
    }
    Ok(context)
}
