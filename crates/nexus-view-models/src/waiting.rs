//! Resume: what lets the messages go that wait for the person.
//!
//! A turn that the person stopped or that failed holds what waits behind it, in every session. So does the end of the
//! agent, and a restart. Resume shows over the message box while nothing runs. It sends the first of them with
//! `sendNow`, and the others follow.

use nexus_protocol::session::HeldBy;

/// Whether Resume lets a message that waits go. It leaves the one that a person holds, and one with a holder that this
/// version does not know: a person can still send it now. An older server does not say who holds it, and all go.
pub fn goes_with_resume(held: bool, held_by: Option<&HeldBy>) -> bool {
    held && matches!(held_by, None | Some(HeldBy::Engine))
}

/// The place in `held` of the message that Resume sends. `held` says of each message that waits, the next one first,
/// whether it is held and [goes with Resume](goes_with_resume). None: Resume does not show. At the plan's limit, the limit's own Continue goes on with them.
pub fn resume(held: impl IntoIterator<Item = bool>, working: bool, limited: bool) -> Option<usize> {
    if working || limited {
        return None;
    }
    held.into_iter().position(|held| held)
}
