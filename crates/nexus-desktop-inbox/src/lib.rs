//! The Inbox, which every app draws the same way: Gateway's notifications as rows, their words, order and groups
//! (`rules.rs`), what is read so far (`state.rs`), and the page (`view.rs`). The app does the reading and the writing,
//! adds the rows only it knows (Desktop's Code sessions) and opens what a row is about.

pub mod rules;
pub mod state;
pub mod view;
