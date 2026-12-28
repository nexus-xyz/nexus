//! View models: what an app shows, worked out from the core protocol's rows and what the person chose. An app's views
//! draw them and never sort, group or label on their own, so the desktop and the browser app read the same.
//!
//! [`sidebar::Sidebar`] is the list of sessions. Its rules are plain functions that Desktop's own sidebar calls too:
//! [`lists`] (order, drops and the first five), [`families`] (linked sessions), [`sections`] and [`find`].
//! [`limit::LimitBar`] is the bar of a session that its plan's usage limit stopped.
//! [`waiting::resume`] is what lets the messages go that wait for the person.
//!
//! [`session::SessionView`] is one session: its state in words and the replies that stream, held back by "Show replies".
//! It follows a [`nexus_session_store::SessionStore`].
//!
//! [`tool_words`] is what a tool call is called in a transcript, and [`steps`] how its steps fold into cards.
//!
//! [`patch::text`] is one file's changes as a git patch, which diff views read.
//!
//! No UI toolkit and no I/O. `fixtures/` holds the rules as JSON: README.md there describes the format.

pub mod families;
pub mod find;
pub mod limit;
pub mod lists;
pub mod patch;
mod row;
pub mod sections;
pub mod session;
pub mod sidebar;
pub mod steps;
pub mod tool_words;
pub mod waiting;

pub use row::millis;
