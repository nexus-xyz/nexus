//! The cards that the app writes in a session's log: a voice call's end and a purchase's receipt. A change of
//! organization ends the call, and its card goes at that moment. The background service takes a card only while it
//! shows the session, so it hears of the new organization once the cards are written.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;

/// How long a sign-in waits for the cards on their way.
const LIMIT: Duration = Duration::from_secs(2);

/// How many cards are on their way.
#[derive(Clone)]
pub(super) struct Cards(Arc<watch::Sender<usize>>);

impl Default for Cards {
    fn default() -> Cards {
        Cards(Arc::new(watch::Sender::new(0)))
    }
}

/// One card on its way, until this drops.
pub(super) struct Writing(Cards);

impl Drop for Writing {
    fn drop(&mut self) {
        self.0.0.send_modify(|cards| *cards -= 1);
    }
}

impl Cards {
    pub(super) fn begin(&self) -> Writing {
        self.0.send_modify(|cards| *cards += 1);
        Writing(self.clone())
    }

    /// Until every card is written, for at most [`LIMIT`].
    pub(super) async fn written(&self) {
        let mut cards = self.0.subscribe();
        let _ = tokio::time::timeout(LIMIT, cards.wait_for(|cards| *cards == 0)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::{Cards, LIMIT};

    #[tokio::test]
    async fn a_sign_in_waits_for_the_cards_and_never_longer_than_the_limit() {
        let cards = Cards::default();
        cards.written().await;

        let (first, second) = (cards.begin(), cards.begin());
        let waits = nexus_task::spawn({
            let cards = cards.clone();
            async move { cards.written().await }
        });
        drop(first);
        tokio::task::yield_now().await;
        assert!(!waits.is_finished(), "the second card is still on its way");
        drop(second);
        waits.await.expect("written");

        let _stuck = cards.begin();
        let limit = LIMIT * 3;
        tokio::time::timeout(limit, cards.written()).await.expect("it goes on");
    }
}
