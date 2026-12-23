//! What Settings is drawn with, for Desktop and the browser app: the frame ([`frame`]), the pieces of a page ([`kit`]),
//! what happened to a change ([`change`]), the map of every page and setting ([`map`]) with its search ([`search`]), and the settings that need only the app's saved choices ([`theme_cards`],
//! [`show_replies`], [`motion`], [`chat_width`], [`language`]).
//!
//! Moved from `apps/desktop` and `nexus-desktop-pages` (`apps/desktop/ARCHITECTURE.md`, step 8), which name these pieces
//! at their old paths. Nothing here holds state or saves: the window that shows a setting does.

pub mod assistant;
pub mod change;
pub mod chat_width;
pub mod frame;
pub mod kit;
pub mod language;
pub mod map;
pub mod motion;
pub mod search;
pub mod show_replies;
pub mod theme_cards;

use nexus_desktop_ui::{palette, tokens};
