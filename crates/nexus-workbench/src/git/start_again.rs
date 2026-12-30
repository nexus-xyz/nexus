//! The branch of a new session's worktree, also when an earlier start of the same session stopped halfway.
//!
//! A stop between the branch and the session's record leaves a branch that nothing names, and the next start of that
//! session asks for the same one. The branch's own reflog says who made it: Nexus makes it as [`MAKER`] with the
//! session's id as the email. git writes that entry with the branch, and deletes it with the branch, so a person's
//! branch never has it.
//!
//! What an earlier start left is used again only when nobody worked in it. Else it stays as it is, and the session
//! gets the next free name (`-2`, `-3`…). When another has the name, a name that Nexus made up gets the next free one
//! too: it ends in four digits of the session's id, and two sessions can share them. One that a person chose is
//! refused, as git does.

use std::path::Path;

use super::{git, git_with, has_branch, lost_work};

const MAKER: &str = "Nexus";

/// Makes the branch `name` from `base` for `session`, and returns its name. `chosen`: a person chose the name. The
/// caller holds the repository's [`super::worktree_lock`].
pub(super) fn make_branch(repo: &Path, name: &str, chosen: bool, base: &str, session: &str) -> Result<String, String> {
    let maker = [("GIT_COMMITTER_NAME", MAKER), ("GIT_COMMITTER_EMAIL", session)];
    let make = |flags: &[&str], name: &str| {
        let args = [&["branch", "--create-reflog"], flags, &["--", name, base]].concat();
        git_with(repo, &args, &maker).map(drop)
    };
    if !has_branch(repo, name) || (chosen && !made_for(repo, name, session)) {
        return make(&[], name).map(|()| name.to_owned());
    }
    let mut taken = name.to_owned();
    for n in 2.. {
        if made_for(repo, &taken, session) && unused(repo, &taken, session) && make(&["--force"], &taken).is_ok() {
            break;
        }
        taken = format!("{name}-{n}");
        if !has_branch(repo, &taken) {
            make(&[], &taken)?;
            break;
        }
    }
    Ok(taken)
}

/// Who moved `branch`, by its reflog: the last one first.
fn movers(repo: &Path, branch: &str) -> Vec<String> {
    let head = format!("refs/heads/{branch}");
    let log = git(repo, &["reflog", "show", "--format=%gn %ge", &head, "--"]).unwrap_or_default();
    log.lines().map(str::to_owned).collect()
}

/// Whether Nexus made `branch` for `session`.
fn made_for(repo: &Path, branch: &str, session: &str) -> bool {
    movers(repo, branch).last() == Some(&format!("{MAKER} {session}"))
}

/// Whether nobody worked on `branch`, which was made for `session`: only Nexus moved it, and its worktree, which this
/// removes, held nothing but the commit's files.
fn unused(repo: &Path, branch: &str, session: &str) -> bool {
    let maker = format!("{MAKER} {session}");
    if movers(repo, branch).iter().any(|mover| *mover != maker) {
        return false;
    }
    let Ok(listed) = git(repo, &["worktree", "list", "--porcelain"]) else {
        return false;
    };
    let head = format!("branch refs/heads/{branch}");
    let places = listed
        .split("\n\n")
        .filter(|place| place.lines().any(|line| line == head));
    places
        .filter_map(|place| place.lines().next()?.strip_prefix("worktree "))
        .all(|dir| {
            let path = Path::new(dir);
            let ignored = ["ls-files", "--others", "--ignored", "--exclude-standard", "--directory"];
            let clean = !path.exists()
                || (lost_work(path, Some(branch)).is_ok_and(|lost| lost.uncommitted + lost.unpushed == 0)
                    && git(path, &ignored).is_ok_and(|files| files.is_empty()));
            // Without `--force`: git looks once more, and refuses a worktree that it did not finish.
            clean && git(repo, &["worktree", "remove", "--", dir]).is_ok()
        })
}
