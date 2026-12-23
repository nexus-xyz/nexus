//! What the Assistant's conversation is drawn with, for Desktop and the browser app.
//!
//! - `thread`: Nexus's and the person's bubbles, the header, the time lines and the small lines under a reply.
//! - `thread_brief`: the morning brief at the top of the thread.
//! - `thread_cards`: the first open, the Connect card and the approval card.
//! - `thread_composer`: the model's chip and picker, the `@` and `/` menus and their chips.
//! - `thread_links`: quick replies, the live step line and the session card.
//! - `thread_message`: one message of a reply, and the answer while it is written.
//! - `thread_watch`: the card of a watch that Nexus proposes.
//! - `pills`: the pill buttons of the cards.
//!
//! The rules, the words and the conversation's state are `nexus-assistant`'s. The page that shows the conversation is
//! the host: it holds the state, makes the calls and passes what a click does.

pub mod pills;
pub mod thread;
pub mod thread_brief;
pub mod thread_cards;
pub mod thread_composer;
pub mod thread_links;
pub mod thread_message;
pub mod thread_watch;
