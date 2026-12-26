//! What the host does not keep of a setup script's changes to a clone's git folder, and what it says about it.
//!
//! An install adds git hooks and git settings in many projects (husky, pre-commit, lefthook, Git LFS). The host takes
//! them out ([`super::take_out_planted_config`], [`super::take_out_planted_hooks`]) and the setup goes on: whoever wants
//! them runs the command that adds them in the session.

use std::path::Path;
use std::time::Duration;

use super::git_command;
use crate::git;

/// How long git may take to compare the files that have a filter, or to write them. They can be large.
const FILES_WITHIN: Duration = Duration::from_secs(120);

/// The tracked files that git reads and writes through a filter (`filter=lfs` in `.gitattributes`).
const FILTERED: [&str; 4] = ["--", ":/", ":(exclude,attr:!filter)", ":(exclude,attr:-filter)"];

/// Whether `entry` names a part of the git folder that no tool adds to a clone. Without it, the folder may not be
/// whole, so its setup fails.
pub(super) fn breaks_the_clone(entry: &str) -> bool {
    entry.starts_with("link .git/") && entry != "link .git/hooks"
}

/// Puts each changed file of `dest` that has a filter back in the form that git stores, and answers whether there was
/// one. Without the filter's settings, git shows such a file as changed, and a commit would take its contents as they
/// are. None when git did not do it.
pub(super) fn put_back_as_stored(dest: &Path, path: &str) -> Option<bool> {
    let run = |args: &[&str]| {
        let mut command = git_command(path, false, None);
        // git asks no remote for a file that is missing here.
        command.args(["-c", "protocol.allow=never", "-C"]).arg(dest);
        command.args(args).args(FILTERED);
        git::output_within(command, FILES_WITHIN)
            .ok()
            .flatten()
            .filter(|out| out.success)
    };
    if run(&["ls-files", "--modified"])?.stdout.is_empty() {
        return Some(false);
    }
    run(&["checkout", "--quiet"])?;
    // One that still differs would be committed as it is.
    run(&["ls-files", "--modified"])?.stdout.is_empty().then_some(true)
}

/// What the setup's log says about the entries that were `not_kept`, and about files put back `as_stored`.
pub(super) fn note(not_kept: &[String], as_stored: bool) -> String {
    /// The most entries that are named.
    const NAMED: usize = 10;
    let mut names = not_kept.iter().take(NAMED).cloned().collect::<Vec<_>>().join(", ");
    if not_kept.len() > NAMED {
        names.push_str(&format!(" and {} more", not_kept.len() - NAMED));
    }
    let mut note = format!(
        "Nexus did not keep the git hooks and settings that the setup added ({names}). To use them, run the command \
         that adds them again in the session."
    );
    if as_stored {
        note.push_str(
            " Files that need a git filter, such as Git LFS files, are in the form that git stores until then.",
        );
    }
    note
}

/// `said`, whose first line is how the run went, with `line` below that line.
pub(super) fn below_first_line(said: &str, line: &str) -> String {
    let (went, printed) = said.split_once('\n').unwrap_or((said, ""));
    format!("{went}\n{line}\n{printed}")
}

#[cfg(all(test, unix))]
#[path = "leftovers_tests.rs"]
mod tests;
