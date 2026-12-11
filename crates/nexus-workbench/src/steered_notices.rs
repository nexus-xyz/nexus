use std::collections::VecDeque;
use std::time::Instant;

use crate::linked::results::OWED_GRACE;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NoticeKind {
    Other,
    Watch,
}

#[derive(Clone, Copy)]
pub(super) enum TurnCause<'a> {
    Ordinary,
    Own,
    Notice(NoticeKind),
    QueuedNotice(Option<&'a str>),
}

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
}

#[derive(Default)]
pub(super) struct SteeredNotices(VecDeque<Notice>);

impl SteeredNotices {
    pub(super) fn push(&mut self, text: String, kind: NoticeKind, now: Instant) {
        self.0.push_back(Notice {
            text,
            kind,
            deadline: Some(now + OWED_GRACE),
            receipt: Receipt::LinedUp,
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

    pub(super) fn taken(&mut self, texts: &[String], turn_open: bool) {
        for text in texts {
            let Some(index) = self
                .0
                .iter()
                .position(|notice| notice.receipt == Receipt::Sent && notice.text.trim() == text.trim())
            else {
                continue;
            };
            if turn_open {
                self.0.remove(index);
            } else {
                // Claude can replay the notice before it emits anything that opens the next turn.
                self.0[index].receipt = Receipt::BetweenTurns;
            }
        }
    }

    pub(super) fn follow_up(&mut self) -> Option<NoticeKind> {
        let index = self
            .0
            .iter()
            .position(|notice| notice.receipt == Receipt::BetweenTurns)?;
        self.0.remove(index).map(|notice| notice.kind)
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
            if notice.deadline.take_if(|deadline| *deadline <= now).is_none() {
                return true;
            }
            expired = true;
            // A late watch reply can still be owed after its hold released the first result.
            notice.kind == NoticeKind::Watch
        });
        expired
    }
}

impl crate::Workbench {
    pub(super) fn record_watch_turn(
        &self,
        thread: &str,
        live: &crate::Live,
        turn: Option<&crate::Turn>,
    ) -> crate::Result<()> {
        if let Some(turn) = turn.filter(|turn| turn.watch_turn && !turn.person) {
            self.append_from(
                thread,
                live,
                crate::event::WbEvent::WatchTurn {
                    turn_id: turn.id.clone(),
                },
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gap_receipt_holds_until_its_own_turn_and_an_open_turn_receipt_releases_it() {
        let mut notices = SteeredNotices::default();
        let now = Instant::now();
        for text in ["first", "second"] {
            notices.push(text.into(), NoticeKind::Watch, now);
            notices.sent(text);
        }
        assert!(notices.follow_up().is_none(), "an unrelated own turn spends no hold");

        notices.taken(&["first".into()], false);
        assert!(notices.holds());
        assert!(notices.follow_up() == Some(NoticeKind::Watch));
        assert!(notices.holds(), "the second notice is still unread");

        notices.taken(&["second".into()], true);
        assert!(!notices.holds());
        assert!(notices.follow_up().is_none());
    }

    #[test]
    fn a_refusal_releases_only_the_matching_notice() {
        let mut notices = SteeredNotices::default();
        let now = Instant::now();
        for (text, kind) in [("first", NoticeKind::Watch), ("second", NoticeKind::Other)] {
            notices.push(text.into(), kind, now);
            notices.sent(text);
        }
        assert!(notices.queued("second") == Some(NoticeKind::Other));
        assert!(notices.holds());
        assert!(notices.queued("first") == Some(NoticeKind::Watch));
        assert!(!notices.holds());
    }

    #[test]
    fn expiry_releases_the_hold_and_keeps_the_watchs_identity() {
        let mut notices = SteeredNotices::default();
        let now = Instant::now();
        notices.push("watch".into(), NoticeKind::Watch, now);
        notices.sent("watch");
        assert!(!notices.expire(now));
        assert!(notices.expire(now + OWED_GRACE));
        assert!(!notices.expire(now + OWED_GRACE));
        assert!(!notices.holds());
        notices.taken(&["watch".into()], false);
        assert!(notices.follow_up() == Some(NoticeKind::Watch));
    }
}
