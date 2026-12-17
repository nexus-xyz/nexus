//! Match provider receipts and settle their inputs.

use std::collections::VecDeque;

use crate::event::WbEvent;
use crate::{Live, LiveState, Result, SteerSource, Workbench, steered_notices};

impl Workbench {
    pub(super) fn confirm_text_input(&self, thread_id: &str, live: &Live, texts: Vec<String>) -> Result<()> {
        let (read, person_steered) = {
            let mut state = live.state();
            let LiveState {
                turns,
                steered_notices,
                unread,
                paused,
                linked_steers,
                steering,
                unreserved_steers,
                ..
            } = &mut *state;
            let turn = if *paused { None } else { turns.front_mut() };
            let (reads, notices) = split_text_receipt(unread, texts);
            let watch_turn = steered_notices.taken(&notices, turn.as_deref());
            let mut person_steered = false;
            let read = reads
                .into_iter()
                .map(|seq| {
                    person_steered |= steering.remove(&seq) == Some(SteerSource::Person);
                    (seq, linked_steers.contains_key(&seq))
                })
                .collect::<Vec<_>>();
            unreserved_steers.taken(&notices, &read);
            if let Some(turn) = turn {
                turn.watch_turn |= watch_turn;
                if !read.is_empty() {
                    turn.watch_turn = false;
                    turn.spontaneous = false;
                }
            }
            (read, person_steered)
        };
        for (seq, linked) in read {
            // A receipt can arrive before the steer request's reply.
            if linked {
                self.answer_linked_steer(thread_id, live, seq, true)?;
            }
            self.append_from(thread_id, live, WbEvent::Read { seq })?;
            self.read_logged(thread_id, seq);
        }
        // A message sent into a turn that ended first (the person stopped it, or it had no step left): the
        // agent answers it in a turn of its own. That turn answers the person, so it begins as theirs, and a
        // stop's halt does not end it (`linked::halts`). A spend trip still does (`own_turn_begun`).
        if person_steered && live.state().turns.is_empty() {
            if self.person_turn_begins(thread_id) {
                self.arm_live_result_resume(thread_id, live);
            }
            self.begin_automatic_turn(thread_id, live, steered_notices::TurnCause::Ordinary)?;
            if let Some(turn) = live.state().turns.front_mut() {
                turn.person = true;
            }
        }
        Ok(())
    }
}

/// Match the oldest unread message in a text echo and consecutive matches in a joined echo.
/// Drop older messages the agent skipped, such as slash commands it handled itself.
/// An image-only message matches an echo with no text.
/// Pass only text left after matching messages to the notice trackers.
fn split_text_receipt(unread: &mut VecDeque<(i64, String)>, mut texts: Vec<String>) -> (Vec<i64>, Vec<String>) {
    let holds = |text: &str| match text.trim() {
        "" => texts.iter().all(|t| t.trim().is_empty()),
        text => texts.iter().any(|t| t.trim() == text),
    };
    let Some(first) = unread.iter().position(|(_, text)| holds(text)) else {
        return (vec![], texts);
    };
    let mut end = first + 1;
    while texts.len() > 1 && end < unread.len() && holds(&unread[end].1) {
        end += 1;
    }
    let reads: Vec<_> = unread
        .drain(..end)
        .skip(first)
        .map(|(seq, text)| {
            texts.retain(|echo| echo.trim() != text.trim());
            seq
        })
        .collect();
    (reads, texts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_echo_confirms_the_message_it_holds() {
        let read = |unread: &mut VecDeque<_>, parts: &[&str]| {
            split_text_receipt(unread, parts.iter().map(|part| part.to_string()).collect()).0
        };
        let mut unread: VecDeque<(i64, String)> = [(3, "fix it".into()), (5, "yes".into()), (7, "yes".into())].into();
        // Each echo confirms one message, oldest first, even when two say the same.
        assert_eq!(read(&mut unread, &["fix it"]), [3]);
        assert_eq!(read(&mut unread, &["yes"]), [5]);
        assert_eq!(read(&mut unread, &["yes"]), [7]);
        assert!(unread.is_empty());
        // An echo of nothing we sent confirms nothing.
        let mut unread: VecDeque<(i64, String)> = [(2, "a".into())].into();
        assert!(read(&mut unread, &["something else"]).is_empty());
        assert_eq!(unread.len(), 1);
        // Codex joins a message into the one before: one echo, both read.
        let mut unread: VecDeque<(i64, String)> = [(2, "one".into()), (4, "two".into()), (6, "three".into())].into();
        assert_eq!(read(&mut unread, &["one", "two"]), [2, 4]);
        // One the agent skipped without an echo leaves unconfirmed.
        let mut unread: VecDeque<(i64, String)> = [(2, "/compact".into()), (4, "go on".into())].into();
        assert_eq!(read(&mut unread, &["go on"]), [4]);
        assert!(unread.is_empty());
        // A message of only images matches an echo with no text.
        let mut unread: VecDeque<(i64, String)> = [(2, String::new()), (4, "and this".into())].into();
        assert_eq!(read(&mut unread, &[]), [2]);
    }
}
