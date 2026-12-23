//! Resume: what lets the messages go that wait for the person.
//!
//! A turn that the person stopped or that failed holds what waits behind it, in every session. So does the end of the
//! agent, and a restart. Resume shows over the message box while nothing runs. It sends the first of them with
//! `sendNow`, and the others follow.

/// The place in `held` of the message that Resume sends. `held` says of each message that waits, the next one first,
/// whether it is held. None: Resume does not show. At the plan's limit, the limit's own Continue goes on with them.
pub fn resume(held: impl IntoIterator<Item = bool>, working: bool, limited: bool) -> Option<usize> {
    if working || limited {
        return None;
    }
    held.into_iter().position(|held| held)
}
