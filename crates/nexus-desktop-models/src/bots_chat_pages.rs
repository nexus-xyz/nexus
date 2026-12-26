//! The whole of a bot's chat, not only its newest runs. Part of [`Bots`]. Gateway's session answers its newest runs
//! only ([`SESSION_CARDS`]); when it answers that many, older runs may exist, and the chat asks for them a page at a time
//! through the bot's runs list ([`Bots::load_older`]), as the person scrolls to the top. A new read of the session keeps
//! what the chat holds ([`merge`]), so the older runs stay.

use nexus_client::bot_sessions::RunCard;
use nexus_client::bots;

use super::chat::Chat;
use super::{Bots, BotsEvent, Call, Load};

/// The most runs Gateway's session answers. A session that answers this many may have older runs.
pub const SESSION_CARDS: usize = 50;

/// The runs one older page asks for.
pub const OLDER_PAGE: u32 = 50;

/// Where the chat stands with its older runs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Older {
    /// The run to ask `before` for the next older page. None once nothing older is left.
    pub before: Option<String>,
    /// How many cards older pages brought: they number below the rest, so a page never renumbers what shows.
    pub count: usize,
    pub loading: bool,
    /// The last page failed: the next read of the session lets the chat ask again.
    pub failed: bool,
}

impl Older {
    /// The older state of a chat whose session answered `cards`, newest first.
    pub fn of(cards: &[RunCard]) -> Self {
        Self {
            before: cards
                .last()
                .filter(|_| cards.len() >= SESSION_CARDS)
                .map(|card| card.run.id.clone()),
            ..Default::default()
        }
    }

    /// The chat may ask for an older page now.
    pub fn wanted(&self) -> bool {
        self.before.is_some() && !self.loading && !self.failed
    }
}

/// The cards after a read of the session answered `read`, newest first: those, then each card `held` that is older than
/// the oldest of them. A card newer than that and not in `read` went (taken back) and goes.
pub fn merge(held: &[RunCard], read: Vec<RunCard>) -> Vec<RunCard> {
    let Some(oldest) = read.last().map(order) else {
        return read;
    };
    let older: Vec<RunCard> = held
        .iter()
        .filter(|card| order(card) < oldest && !read.iter().any(|new| new.run.id == card.run.id))
        .cloned()
        .collect();
    read.into_iter().chain(older).collect()
}

/// Where `card` sorts among a bot's runs, as Gateway sorts them: by when it was queued, then by id.
fn order(card: &RunCard) -> (i64, &str) {
    let at = chrono::DateTime::parse_from_rfc3339(&card.run.queued_at).map_or(0, |at| at.timestamp_millis());
    (at, card.run.id.as_str())
}

impl Chat {
    /// Put an older `page` after the cards the chat holds.
    fn take_older(&mut self, page: bots::BotRunPage) {
        let before = self.cards.len();
        for card in page.runs {
            if !self.cards.iter().any(|held| held.run.id == card.run.id) {
                self.cards.push(card);
            }
        }
        let added = self.cards.len() - before;
        self.older.count += added;
        // A Gateway without cursors answers its newest runs again: nothing new, so nothing more to ask.
        self.older.before = page.next_before.filter(|_| page.cursor && added > 0);
    }
}

impl Bots {
    /// Ask for bot `id`'s next older page of runs, when its chat may have one and is not asking already.
    pub fn load_older(&mut self, id: &str, cx: &mut gpui_kit::Context<Self>) {
        let Some(gateway) = self.gateway.clone() else {
            return;
        };
        let Some(Load::Ready(chat)) = self.chats.get_mut(id) else {
            return;
        };
        let Some(before) = chat.older.before.clone().filter(|_| chat.older.wanted()) else {
            return;
        };
        chat.older.loading = true;
        let request = gateway.read(bots::runs(id, Some(OLDER_PAGE), Some(&before)));
        let key = id.to_string();
        self.call(Call::ChatOlder(key.clone()), request, cx, move |this, answer, cx| {
            let Some(Load::Ready(chat)) = this.chats.get_mut(&key) else {
                return;
            };
            chat.older.loading = false;
            match answer {
                Ok(value) => chat.take_older(bots::read_run_page(&value)),
                Err(_) => chat.older.failed = true,
            }
            cx.emit(BotsEvent::Chat(key));
        });
        cx.notify();
    }
}
