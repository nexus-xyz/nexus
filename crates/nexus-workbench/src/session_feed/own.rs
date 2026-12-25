//! The watch of a session on an agent of the person's own. Its log is in the store and the rest is in its process. Both
//! change under the store's lock alone, so one read under it is one moment.

use nexus_protocol::session::{QueuedMessage, StoredEvent};
use nexus_protocol::wire::Seq;

use super::{Feed, Now, SessionFeed};
use crate::Workbench;
use crate::local_acp::History;
use crate::session_asks::Asks;
use crate::session_log::Log as _;
use crate::session_rows::{PageError, PageSize, own, read_page};

enum Next {
    Events(Vec<StoredEvent>),
    /// The app has every event.
    Now(Box<Now>, Vec<QueuedMessage>),
}

impl SessionFeed {
    pub(super) fn next_own(&mut self, workbench: &Workbench, text: bool) -> Result<Feed, PageError> {
        let history = workbench.custom_acp_history();
        let id = &self.thread_id;
        match history.next(id, self.after, !self.live) {
            Ok(Next::Events(events)) => Ok(self.goes_on(events)),
            Ok(Next::Now(now, queue)) => {
                let moved = self.waiting.said != queue;
                self.waiting.said = queue;
                Ok(self.say(*now, moved, Asks::default(), text))
            }
            Err(PageError::Store(_)) if !workbench.has_local_acp_thread(id)? => Ok(Feed::Deleted),
            Err(PageError::Store(_)) if history.thread(id).is_err() => Ok(Feed::Hidden),
            Err(error) => Err(error),
        }
    }
}

impl History<'_> {
    /// As [`Workbench::feed_session`].
    pub fn feed_session(&self, id: &str, after: u64) -> Result<Option<(SessionFeed, Seq)>, PageError> {
        if self.thread(id).is_err() {
            return Ok(None);
        }
        let head = self.with_owner(|store, _, scope| store.custom_log(&scope, id)?.head())?;
        if i64::try_from(after).unwrap_or(i64::MAX) > head {
            return Err(PageError::Ahead(head));
        }
        Ok(Some((SessionFeed::new(id, after, true), Seq(head.unsigned_abs()))))
    }

    fn next(&self, id: &str, after: u64, live: bool) -> Result<Next, PageError> {
        let wb = self.0;
        self.with_owner(|store, _, scope| {
            let log = store.custom_log(&scope, id)?;
            let page = match read_page(&log, after, PageSize::default()) {
                Ok(page) => page,
                Err(error) => return Ok(Err(error)),
            };
            if !page.events.is_empty() {
                return Ok(Ok(Next::Events(page.events)));
            }
            let live = match live {
                true => Some((own::prompts(wb, store, &scope, id)?, own::turn(wb, &log, id)?)),
                false => None,
            };
            let process = wb.inner.custom_processes.of(id);
            let (messages, waits) = process
                .map(|process| (process.texts(), process.queue()))
                .unwrap_or_default();
            let head = page.head.0;
            let queue = waits.into_iter().map(|waits| QueuedMessage {
                turn: waits.turn,
                text: waits.text,
                held: false,
                held_by: None,
                error: None,
            });
            Ok(Ok(Next::Now(Box::new(Now { head, messages, live }), queue.collect())))
        })?
    }
}
