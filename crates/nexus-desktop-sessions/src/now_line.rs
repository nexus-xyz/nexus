//! The now line's words, at their old path (`nexus-desktop-transcript`), and what a session being made says.

pub use nexus_desktop_transcript::now_line::*;

use crate::code_run::NewSession;

/// What a session that is being made does, as the now line says it, from what it was asked to make: a pull request's
/// checkout, a worktree and its base, a cloud machine, or the session alone.
pub fn start_words(new: &NewSession, cloud: bool) -> String {
    match (new.review, new.worktree, cloud) {
        (Some(number), _, _) => format!("Checking out pull request #{number}…"),
        (None, true, _) => {
            let base = new.base.as_deref().unwrap_or("main");
            format!(
                "Creating a worktree from {}…",
                base.strip_prefix("origin/").unwrap_or(base)
            )
        }
        (None, false, true) => "Starting the cloud machine…".into(),
        (None, false, false) => "Starting the session…".into(),
    }
}

#[cfg(test)]
mod tests;
