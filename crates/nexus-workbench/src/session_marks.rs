//! What a running agent's session waits for and its turn, kept while its events are logged.
//!
//! An app that opens a session, and every change of a row in the list, asks for both. The log has them too, but a
//! search there reads the whole session.

use nexus_protocol::turns::Turn;

use crate::event::{NoticeKind, WbEvent};
use crate::session_rows::turn_of;
use crate::sign_in_prompt::Waits;

/// What one run of an agent logged. A run starts with no open prompt: the end of the run before it closed them all, but
/// a sign-in's ([`Marks::goes_on`]).
#[derive(Default)]
pub(crate) struct Marks {
    /// The prompts that wait, oldest first: each one's id, and the seq of the event that opened it.
    prompts: Vec<(String, i64)>,
    /// The turn under way. The outer None: this run started or ended no turn yet.
    turn: Option<Option<Turn>>,
    /// Its start waits for the person's sign-in, on a prompt that is one of `prompts`.
    pub(crate) sign_in: Option<Waits>,
}

impl Marks {
    /// Every event of the session comes here once, in the order of the log. `seq` and `at`: as the log has them.
    pub(crate) fn event(&mut self, seq: i64, at: i64, event: &WbEvent) {
        match event {
            WbEvent::Approval { request_id, .. }
            | WbEvent::Notice {
                kind: Some(NoticeKind::SignInWait { request_id, .. }),
                ..
            } => self.prompts.push((request_id.clone(), seq)),
            WbEvent::ApprovalResolved { request_id, .. } => self.prompts.retain(|(id, _)| id != request_id),
            WbEvent::TurnStart { .. } | WbEvent::TurnEnd { .. } => self.turn = Some(turn_of(at, event)),
            _ => {}
        }
    }

    /// This run waits on the prompt that event `seq` opened in a run before it ([`crate::sign_in_prompt`]).
    pub(crate) fn goes_on(&mut self, request_id: String, seq: i64) {
        self.prompts.push((request_id, seq));
    }

    /// The seqs of the events that opened the prompts that wait, oldest first.
    pub(crate) fn prompts(&self) -> Vec<i64> {
        self.prompts.iter().map(|(_, seq)| *seq).collect()
    }

    pub(crate) fn turn(&self) -> Option<Option<Turn>> {
        self.turn.clone()
    }
}
