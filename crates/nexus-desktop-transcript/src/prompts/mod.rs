//! What a session asks the person, and the cards that take the answer: a permission ([`permission`], with the requests
//! that wait in [`queue`] and its keys in [`keys`]), questions ([`question`]) and a plan ([`plan`]).
//!
//! The cards hold no state and send nothing: an app gives them what to show and does what a click says. Desktop's
//! session page and the browser app draw them.

pub mod keys;
pub mod permission;
pub mod plan;
pub mod question;
pub mod queue;
pub mod words;
