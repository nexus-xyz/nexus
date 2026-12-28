//! What a Code session's transcript says once read, apart from how it is drawn: where each sub-agent sits and how
//! deep a block shows when one is focused, whether a message was read, what a restore puts back in the composer and
//! says about the files, how an older page shifts the list, and what "Implement in a new session" asks the runner.

use nexus_workbench::api::UpdateArgs;

pub use nexus_desktop_transcript::reading::*;

use crate::code::{Block, MOVED_ON};
use crate::code_run::Restored;

/// The session whose plan went to a new session ("Implement in a new session", `plan-card.tsx`'s
/// `implementElsewhere`): its id, the plan's request, and the new session's title.
#[derive(Debug, Clone, PartialEq)]
pub struct MovedFrom {
    pub thread: String,
    pub request: String,
    pub title: String,
}

/// How many blocks an older page put above the ones shown (`old`), now read as `new`. The first block shown can take
/// in older events, and the last can grow, so the blocks between them find where `old` sits in `new`.
pub fn older_blocks(old: &[Block], new: &[Block]) -> usize {
    let added = new.len().saturating_sub(old.len());
    let window = old.len().saturating_sub(2).min(4);
    if window == 0 {
        return added;
    }
    let inner = &old[1..1 + window];
    // The match nearest where it would be with nothing appended, in case a block repeats.
    (0..new.len())
        .filter(|&at| new.get(at + 1..at + 1 + window) == Some(inner))
        .min_by_key(|&at| at.abs_diff(added))
        .unwrap_or(added)
}

/// Whether a session on `machine` (None: this computer) offers Run on its shell blocks: this computer's, and a server's
/// or a cloud machine's whose host shares its sessions' commands (`terminal` in its hello), where Run uses that
/// machine's Commands. An older cloud host does not name it, so its sessions keep no Run.
pub fn run_offered(machine: Option<&str>, shares_commands: impl Fn(&str) -> bool) -> bool {
    machine.is_none_or(shares_commands)
}

#[derive(Debug, Clone, PartialEq)]
pub struct RestoredPrompt {
    pub seq: i64,
    pub text: String,
    pub images: Vec<nexus_workbench::event::Image>,
}

/// The first of the person's messages after the turn ending at event `turn` that a restore undoes, to put back in the
/// composer (`edit-prompt.ts`'s `promptAfter`); none from a linked session or already undone.
pub fn prompt_after(blocks: &[Block], turn: i64) -> Option<RestoredPrompt> {
    blocks.iter().find_map(|block| match block {
        Block::User {
            seq,
            text,
            from: None,
            rewound: false,
            image_data,
            ..
        } if *seq > turn && (!text.trim().is_empty() || !image_data.is_empty()) => Some(RestoredPrompt {
            seq: *seq,
            text: text.clone(),
            images: image_data.clone(),
        }),
        _ => None,
    })
}

/// "Restore to here"'s line: what the restore would do to the files (`revert.ts`'s `revertQuestion`).
pub fn restore_question(files: u32) -> String {
    match files {
        0 => "No file will change. The turns after this one stay here, dimmed, and the agent moves on without them."
            .into(),
        1 => "1 file will change back to its version from this turn. The turns after it stay here, dimmed, and the \
              agent moves on without them."
            .into(),
        files => format!(
            "{files} files will change back to their version from this turn. The turns after it stay here, dimmed, \
             and the agent moves on without them."
        ),
    }
}

/// Which files a restore leaves as they are, and why. None: it leaves none.
pub fn restore_leaves(restored: &Restored) -> Option<String> {
    let (count, names) = first_names(&restored.stayed, restored.stayed_count);
    match count {
        0 => None,
        1 => Some(format!(
            "1 file stays as it is, because nothing shows that the agent made it as it is now: {names}"
        )),
        count => Some(format!(
            "{count} files stay as they are, because nothing shows that the agent made them as they are now: {names}"
        )),
    }
}

/// Which files a restore replaces although they changed after the agent's last turn. None: no such file.
pub fn restore_replaces(restored: &Restored) -> Option<String> {
    let (count, names) = first_names(&restored.edited, restored.edited_count.unwrap_or(0));
    match count {
        0 => None,
        1 => Some(format!(
            "1 file changed after the agent's last turn, and restoring replaces that change: {names}"
        )),
        count => Some(format!(
            "{count} files changed after the agent's last turn, and restoring replaces those changes: {names}"
        )),
    }
}

/// What a restore did to files that its confirmation did not name: one can have changed or come since. None: nothing.
pub fn restore_news(asked: &Restored, restored: &Restored) -> Option<String> {
    let replaced = (restored.edited != asked.edited).then(|| restore_replaces(restored));
    let left = (restored.stayed != asked.stayed).then(|| restore_leaves(restored));
    let news: Vec<String> = [replaced, left].into_iter().flatten().flatten().collect();
    (!news.is_empty()).then(|| news.join(". "))
}

/// How many files there are, and the first of them by name. `count`: the server's, which names 200 at most.
fn first_names(paths: &[String], count: u32) -> (u32, String) {
    const SHOWN: usize = 5;
    let shown = &paths[..paths.len().min(SHOWN)];
    let count = count.max(u32::try_from(paths.len()).unwrap_or(u32::MAX));
    let names = shown.join(", ");
    match count as usize - shown.len() {
        0 => (count, names),
        more => (count, format!("{names} and {more} more")),
    }
}

/// The new session's first message (`implementPrompt`): the plan, said to be approved, so the agent starts on it.
pub fn implement_prompt(plan: &str) -> String {
    format!(
        "Implement this plan. It was made and approved in an earlier session.\n\n{}",
        plan.trim()
    )
}

/// What the runner is asked once the new session `id` exists: its title, then the planning session told to stop.
#[derive(Debug)]
pub enum MovedOnCall {
    Title(UpdateArgs),
    Stop {
        thread: String,
        request: String,
        message: String,
    },
}

pub fn moved_on(id: &str, moved: MovedFrom) -> Vec<MovedOnCall> {
    vec![
        MovedOnCall::Title(UpdateArgs {
            thread_id: id.to_string(),
            title: Some(moved.title),
            ..UpdateArgs::default()
        }),
        MovedOnCall::Stop {
            thread: moved.thread,
            request: moved.request,
            message: MOVED_ON.to_string(),
        },
    ]
}

/// A missing session is conclusive only after the overview loads and remote starts settle.
pub fn missing_session(loaded: bool, found: bool, draft: bool, connecting: bool) -> bool {
    loaded && !found && !draft && !connecting
}

#[cfg(test)]
mod run_tests {
    use super::run_offered;

    #[test]
    fn run_shows_here_and_on_a_machine_that_shares_its_commands() {
        let shares = |machine: &str| !machine.ends_with("_old");
        assert!(run_offered(None, shares), "this computer");
        assert!(run_offered(Some("m_server"), shares), "a server's Commands");
        assert!(run_offered(Some("m_cloud"), shares), "a cloud machine's Commands");
        assert!(
            !run_offered(Some("m_server_old"), shares),
            "a server whose host has no shared terminal"
        );
        assert!(
            !run_offered(Some("m_cloud_old"), shares),
            "an older cloud host, which has no shared terminal"
        );
    }
}

#[cfg(test)]
mod missing_tests {
    use super::missing_session;
    #[test]
    fn missing_state_waits_for_sources_and_preserves_drafts_and_existing_sessions() {
        assert!(missing_session(true, false, false, false));
        assert!(!missing_session(false, false, false, false));
        assert!(!missing_session(true, true, false, false));
        assert!(!missing_session(true, false, true, false));
        assert!(!missing_session(true, false, false, true));
    }
}
