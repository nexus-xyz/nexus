use std::collections::VecDeque;
use std::time::Instant;

use crate::linked::results::OWED_GRACE;

/// The origin of a notice delivered to the agent.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NoticeKind {
    Other,
    Watch,
}

/// What requested a turn before any input reaches the agent.
#[derive(Clone, Copy)]
pub(super) enum TurnCause<'a> {
    Ordinary,
    Own,
    Notice(NoticeKind),
    QueuedNotice(&'a str),
}

/// How far the notice reached in the agent input stream.
#[derive(PartialEq, Eq)]
enum Receipt {
    LinedUp,
    Sent,
    BetweenTurns,
}

struct Notice {
    text: String,
    kind: NoticeKind,
    deadline: Option<Instant>,
    receipt: Receipt,
    steered_turn: String,
}

/// Input awaiting a receipt or the turn that will answer it.
#[derive(Default)]
pub(super) struct SteeredNotices(VecDeque<Notice>);

impl SteeredNotices {
    pub(super) fn push(&mut self, text: String, kind: NoticeKind, steered_turn: String, now: Instant) {
        self.0.push_back(Notice {
            text,
            kind,
            deadline: Some(now + OWED_GRACE),
            receipt: Receipt::LinedUp,
            steered_turn,
        });
    }

    pub(super) fn sent(&mut self, text: &str) {
        if let Some(notice) = self
            .0
            .iter_mut()
            .find(|notice| notice.receipt == Receipt::LinedUp && notice.text == text)
        {
            notice.receipt = Receipt::Sent;
        }
    }

    pub(super) fn taken(&mut self, texts: &[String], turn: Option<&crate::Turn>) -> bool {
        let mut watch_turn = false;
        for text in texts {
            let Some(index) = self
                .0
                .iter()
                .position(|notice| notice.receipt == Receipt::Sent && notice.text.trim() == text.trim())
            else {
                continue;
            };
            if let Some(turn) = turn {
                let notice = &self.0[index];
                watch_turn |= turn.spontaneous && turn.id != notice.steered_turn && notice.kind == NoticeKind::Watch;
                self.0.remove(index);
            } else {
                // Claude can replay the notice before it emits anything that opens the next turn.
                self.0[index].receipt = Receipt::BetweenTurns;
            }
        }
        watch_turn
    }

    pub(super) fn opened(&mut self, cause: TurnCause<'_>) -> bool {
        let mut followed_watch = false;
        self.0.retain(|notice| {
            if notice.receipt != Receipt::BetweenTurns {
                return true;
            }
            followed_watch |= matches!(cause, TurnCause::Own) && notice.kind == NoticeKind::Watch;
            false
        });
        match cause {
            TurnCause::Ordinary => false,
            TurnCause::Own => followed_watch,
            TurnCause::Notice(kind) => kind == NoticeKind::Watch,
            TurnCause::QueuedNotice(text) => self.queued(text) == Some(NoticeKind::Watch),
        }
    }

    pub(super) fn queued(&mut self, text: &str) -> Option<NoticeKind> {
        let index = self
            .0
            .iter()
            .position(|notice| notice.receipt == Receipt::Sent && notice.text == text)?;
        self.0.remove(index).map(|notice| notice.kind)
    }

    pub(super) fn holds(&self) -> bool {
        let now = Instant::now();
        self.0
            .iter()
            .any(|notice| notice.deadline.is_some_and(|deadline| deadline > now))
    }

    pub(super) fn expire(&mut self, now: Instant) -> bool {
        let mut expired = false;
        self.0.retain_mut(|notice| {
            expired |= notice.deadline.take_if(|deadline| *deadline <= now).is_some();
            // An unread watch may still start a later owed turn after its hold expires.
            notice.deadline.is_some() || (notice.kind == NoticeKind::Watch && notice.receipt == Receipt::Sent)
        });
        expired
    }
}

impl crate::Workbench {
    /// Reserve a turn for an input the agent could not take during its current turn.
    pub(super) fn reserve_turn(
        &self,
        id: &str,
        live: &crate::Live,
        queued: crate::driver::QueuedTurn,
    ) -> crate::Result<()> {
        use crate::driver::QueuedTurn;
        let (person, cause) = match &queued {
            QueuedTurn::Person => (true, TurnCause::Ordinary),
            QueuedTurn::Notice(text) => (false, TurnCause::QueuedNotice(text)),
        };
        self.begin_turn_if(id, live, false, None, None, person, |_| true, cause)?;
        Ok(())
    }

    pub(super) fn begin_own_turn(&self, thread_id: &str, live: &crate::Live) -> crate::Result<()> {
        self.begin_automatic_turn(thread_id, live, TurnCause::Own)
    }

    pub(super) fn begin_automatic_turn(
        &self,
        thread_id: &str,
        live: &crate::Live,
        cause: TurnCause<'_>,
    ) -> crate::Result<()> {
        if self.open_automatic_turn(thread_id, live, cause)? {
            self.wake_turn_began(live);
            self.own_turn_begun(thread_id);
        }
        Ok(())
    }

    pub(super) fn open_automatic_turn(
        &self,
        thread_id: &str,
        live: &crate::Live,
        cause: TurnCause<'_>,
    ) -> crate::Result<bool> {
        if !live.state().turns.is_empty() {
            return Ok(false);
        }
        self.begin_turn_if(
            thread_id,
            live,
            false,
            None,
            None,
            false,
            |state| state.turns.is_empty(),
            cause,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gap_receipt_holds_until_its_own_turn() {
        let mut notices = SteeredNotices::default();
        let now = Instant::now();
        for text in ["first", "second"] {
            notices.push(text.into(), NoticeKind::Watch, "turn".into(), now);
            notices.sent(text);
        }
        assert!(!notices.opened(TurnCause::Own), "an unrelated own turn spends no hold");

        notices.taken(&["first".into()], None);
        assert!(notices.holds());
        assert!(notices.opened(TurnCause::Own));
        assert!(notices.holds(), "the second notice is still unread");

        assert!(notices.queued("second") == Some(NoticeKind::Watch));
        assert!(!notices.holds());
        assert!(!notices.opened(TurnCause::Own));
    }

    #[test]
    fn a_refusal_releases_only_the_matching_notice() {
        let mut notices = SteeredNotices::default();
        let now = Instant::now();
        for (text, kind) in [("first", NoticeKind::Watch), ("second", NoticeKind::Other)] {
            notices.push(text.into(), kind, "turn".into(), now);
            notices.sent(text);
        }
        assert!(notices.queued("second") == Some(NoticeKind::Other));
        assert!(notices.holds());
        assert!(notices.queued("first") == Some(NoticeKind::Watch));
        assert!(!notices.holds());
    }

    #[test]
    fn an_intervening_turn_spends_gap_receipts_without_claiming_the_watch() {
        let mut notices = SteeredNotices::default();
        let now = Instant::now();
        for text in ["first", "second"] {
            notices.push(text.into(), NoticeKind::Watch, "turn".into(), now);
            notices.sent(text);
            notices.taken(&[text.into()], None);
        }
        assert!(!notices.opened(TurnCause::Ordinary));
        assert!(!notices.opened(TurnCause::Own));
        assert!(!notices.holds());
    }

    #[test]
    fn one_own_turn_can_take_every_receipt_in_its_gap() {
        let mut notices = SteeredNotices::default();
        let now = Instant::now();
        for text in ["first", "second"] {
            notices.push(text.into(), NoticeKind::Watch, "turn".into(), now);
            notices.sent(text);
        }
        notices.taken(&["first".into(), "second".into()], None);
        assert!(notices.opened(TurnCause::Own));
        assert!(!notices.opened(TurnCause::Own));
        assert!(!notices.holds());
    }

    #[test]
    fn expiry_releases_the_hold_and_keeps_the_watchs_identity() {
        let mut notices = SteeredNotices::default();
        let now = Instant::now();
        notices.push("watch".into(), NoticeKind::Watch, "turn".into(), now);
        notices.sent("watch");
        assert!(!notices.expire(now));
        assert!(notices.expire(now + OWED_GRACE));
        assert!(!notices.expire(now + OWED_GRACE));
        assert!(!notices.holds());
        notices.taken(&["watch".into()], None);
        assert!(notices.opened(TurnCause::Own));
    }
}
