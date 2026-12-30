//! Silent watched commands. A watched command that never exits, such as a deadlocked test, sends no exit notice, so
//! its session waits forever. Once it has printed nothing for [`WATCH_SILENCE`], the session gets one notice that the
//! command may be hung, with its last line of output. The notice takes a wake-up slot only when the budget has room;
//! without room it is not sent.

use std::time::Duration;

use super::super::Output;
use super::{Terminals, notice_name};
use crate::agent_login::strip_ansi;
use crate::event::{self, SilentNotice, WbEvent};
use crate::steered_notices::NoticeKind;
use crate::{WatchNoticeLimit, Workbench};

/// How long a running watched command prints nothing before its session is told it may be hung.
pub const WATCH_SILENCE: Duration = Duration::from_secs(15 * 60);

/// How many of a command's last bytes are searched for its last line.
const TAIL_BYTES: usize = 4 * 1024;

/// A silent watched command whose session gets a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Silent {
    pub(crate) thread: String,
    pub(crate) id: String,
    /// The name the agent saw, cleaned for a sentence; its id when it had none.
    pub(crate) name: String,
    /// Its last line of output, cleaned as its name is. None: no line, or private output.
    pub(crate) last: Option<String>,
}

impl Silent {
    /// The notice's kind: what an app reads instead of its words.
    fn kind(&self, silent_for: Duration, delivered: bool) -> event::NoticeKind {
        event::NoticeKind::Silent(SilentNotice {
            id: self.id.clone(),
            name: if self.name == self.id {
                String::new()
            } else {
                self.name.clone()
            },
            minutes: silent_for.as_secs() / 60,
            last: self.last.clone(),
            delivered,
        })
    }
}

/// The notice for a silent watched command.
pub(crate) fn silence_notice(silent: &Silent, silent_for: Duration) -> String {
    let minutes = silent_for.as_secs() / 60;
    let name = if silent.name == silent.id {
        silent.id.clone()
    } else {
        format!("\"{}\" ({})", silent.name, silent.id)
    };
    let mut text = format!("No output from {name} for {minutes} min.");
    if let Some(last) = &silent.last {
        text.push_str(&format!(" Last line: \"{last}\"."));
        if prompts(last) {
            text.push_str(" It may be waiting for input.");
        }
    }
    text.push_str(" If it's hung, stop it with terminal_stop. If not, check it with terminal_read.");
    text
}

/// Whether a line of output looks like a prompt or a pager waiting for a key.
fn prompts(line: &str) -> bool {
    const ENDS: [&str; 7] = [":", "?", "(END)", "[y/N]", "[Y/n]", "(y/n)", ">"];
    let line = line.trim();
    ENDS.iter().any(|end| line.ends_with(end))
}

/// The last line a command printed that is not blank, without terminal escapes and cleaned as its name is
/// ([`notice_name`]). Only its last [`TAIL_BYTES`] are read.
fn last_line(output: &Output) -> Option<String> {
    let skip = output.bytes.len().saturating_sub(TAIL_BYTES);
    let tail: Vec<u8> = output.bytes.iter().skip(skip).copied().collect();
    let tail = String::from_utf8_lossy(&tail);
    tail.split('\n')
        .rev()
        .map(|line| notice_name(&strip_ansi(line)))
        .find(|line| !line.is_empty())
}

/// What follows the notice in the row for one the agent could not take.
const NOT_TOLD: &str = " The agent was not told: ";

/// A silent watched command's notice, read back from its transcript row: by its kind, or for a row logged before it
/// had one, by its words ([`event::notice::legacy`]). None for any other row.
pub fn silent_notice(row: &WbEvent) -> Option<SilentNotice> {
    match row.notice_kind()? {
        event::NoticeKind::Silent(notice) => Some(notice),
        _ => None,
    }
}

impl Terminals {
    /// The running watched commands of `scope` silent for at least `silent_for` and not named yet. Each is named once:
    /// it is marked told, and a slot of its session's budget is taken for it. A command whose session has no room is
    /// marked told too, and left out.
    pub(crate) fn silent_watched(&self, scope: &str, silent_for: Duration, limit: WatchNoticeLimit) -> Vec<Silent> {
        let mut registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let mut found = Vec::new();
        for entry in &registry.entries {
            if entry.scope != scope {
                continue;
            }
            let mut state = entry.state();
            let watch = &state.watch;
            let silent = state
                .idle_ms()
                .is_some_and(|idle| idle >= silent_for.as_millis() as u64);
            if !watch.requested || watch.done || watch.quiet_told || state.keep_running || state.info.interactive {
                continue;
            }
            if !silent {
                continue;
            }
            state.watch.quiet_told = true;
            let name = match notice_name(&state.info.for_agent().name).as_str() {
                "" => state.info.id.clone(),
                name => name.to_string(),
            };
            // The agent cannot read a private command's output, so its notice does not quote it.
            let last = (!state.info.private).then(|| last_line(&state.output)).flatten();
            found.push(Silent {
                thread: entry.thread.clone(),
                id: state.info.id.clone(),
                name,
                last,
            });
        }
        found.retain(|silent| {
            let room = registry.watch_budget.has_room(&silent.thread, limit);
            if room {
                registry.watch_budget.try_take(&silent.thread, limit);
            }
            room
        });
        found
    }
}

impl Workbench {
    /// Tells each session whose watched command has printed nothing for `silent_for` that it may be hung, once per
    /// command. Called at each sweep with [`WATCH_SILENCE`].
    pub fn sweep_hung_watches(&self, silent_for: Duration) {
        let scope = self.config().scope.clone();
        let limit = self.watch_notice_limit();
        for silent in self.inner.terminals.silent_watched(&scope, silent_for, limit) {
            if !self.has_thread(&silent.thread) {
                continue;
            }
            let text = silence_notice(&silent, silent_for);
            let row = Some(silent.kind(silent_for, true));
            if let Err(error) = self.deliver_notice(&silent.thread, &text, NoticeKind::Watch, row) {
                eprintln!(
                    "nexus-workbench: {}: the silence notice of watched command {} was not sent: {error}",
                    silent.thread, silent.id
                );
                self.note_watch(
                    &silent.thread,
                    silent
                        .kind(silent_for, false)
                        .notice(format!("{text}{NOT_TOLD}{error}")),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn silent(name: &str, last: Option<&str>) -> Silent {
        Silent {
            thread: "t".into(),
            id: "cmd-1".into(),
            name: name.into(),
            last: last.map(Into::into),
        }
    }

    #[test]
    fn the_notice_quotes_the_last_line_and_says_when_it_may_wait_for_input() {
        assert_eq!(
            silence_notice(&silent("cargo test", Some("Continue? [y/N]")), WATCH_SILENCE),
            "No output from \"cargo test\" (cmd-1) for 15 min. Last line: \"Continue? [y/N]\". It may be waiting for \
             input. If it's hung, stop it with terminal_stop. If not, check it with terminal_read."
        );
        assert_eq!(
            silence_notice(&silent("cargo test", Some("Compiling nexus")), WATCH_SILENCE),
            "No output from \"cargo test\" (cmd-1) for 15 min. Last line: \"Compiling nexus\". If it's hung, stop it \
             with terminal_stop. If not, check it with terminal_read."
        );
        assert_eq!(
            silence_notice(&silent("cmd-1", None), WATCH_SILENCE),
            "No output from cmd-1 for 15 min. If it's hung, stop it with terminal_stop. If not, check it with \
             terminal_read.",
            "no name and no line"
        );
    }

    #[test]
    fn a_prompt_or_a_pager_looks_like_it_waits_for_input() {
        for line in [
            "Password:",
            "Overwrite? ",
            "(END)",
            "Proceed [y/N]",
            "Go on [Y/n]",
            "ok (y/n)",
            ">>> ",
        ] {
            assert!(prompts(line), "{line}");
        }
        for line in ["Compiling nexus v0.1.0", "test a ... ok", "50%"] {
            assert!(!prompts(line), "{line}");
        }
    }

    #[test]
    fn the_last_line_is_the_last_one_printed_that_is_not_blank() {
        let mut output = Output::default();
        output.push(b"first\r\n\x1b[1mContinue? \"y\"\x1b[0m\r\n  \r\n");
        assert_eq!(last_line(&output).as_deref(), Some("Continue? 'y'"));
        assert_eq!(last_line(&Output::default()), None);
    }

    #[test]
    fn the_app_reads_the_notice_back_by_its_kind() {
        let notice = silent("cargo test", Some("Continue? [y/N]"));
        let row = notice.kind(WATCH_SILENCE, false).notice("Reworded.");
        assert_eq!(
            silent_notice(&row),
            Some(SilentNotice {
                id: "cmd-1".into(),
                name: "cargo test".into(),
                minutes: 15,
                last: Some("Continue? [y/N]".into()),
                delivered: false,
            })
        );
        let unnamed = silent("cmd-1", None).kind(WATCH_SILENCE, true);
        assert!(matches!(unnamed, event::NoticeKind::Silent(SilentNotice { ref name, .. }) if name.is_empty()));
        assert_eq!(silent_notice(&WbEvent::notice("Compacted the conversation.")), None);
    }
}
