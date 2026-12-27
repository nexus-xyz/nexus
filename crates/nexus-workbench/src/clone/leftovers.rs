//! What the host does not keep of a setup script's changes to a clone's git folder, and what it says about it.
//!
//! An install adds git hooks and git settings in many projects (husky, pre-commit, lefthook, Git LFS). The host takes
//! them out ([`super::take_out_planted_config`], [`super::take_out_planted_hooks`]) and the setup goes on: whoever wants
//! them runs the command that adds them in the session.

use super::index::Filtered;

/// Whether `entry` names a part of the git folder that no tool adds to a clone. Without it, the folder may not be
/// whole, so its setup fails.
pub(super) fn breaks_the_clone(entry: &str) -> bool {
    entry.starts_with("link .git/") && entry != "link .git/hooks"
}

/// What the setup's log says about the entries that were `not_kept`, and about files that need a filter.
pub(super) fn note(not_kept: &[String], files: &Filtered) -> String {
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
    if files.put_back {
        note.push_str(
            " Files that need a git filter, such as Git LFS files, are in the form that git stores until then.",
        );
    }
    if files.left {
        note.push_str(" Files that need a git filter and were changed before the setup stay as they are.");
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
pub(super) mod tests;
