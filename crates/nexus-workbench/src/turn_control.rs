//! Gateway's Stop for one input, and its fence, in a session Gateway owns (`bot_turns`).
//!
//! - [`Workbench::interrupt_input`] (`wb_interrupt` with `messageId`) acts on that input's turn only: it stops the
//!   turn when it runs, takes the input out of the queue when it waits, and cancels it for good when the host never
//!   had it, so a later delivery of it is refused. A turn after it is untouched, and no halt is set.
//! - [`Workbench::fence_thread`] (`wb_thread_fence`) closes the session for good: no send reaches it, its resume
//!   included; its waiting inputs are cancelled, its running turn stops, and a cut turn gets its last end.
//!
//! Both answer only for a session Gateway owns, and only to Gateway's own stream (`gateway_owned`). The methods
//! live in `gateway_owned`; this module keeps their answers.

/// A send to, or a resume of, a session Gateway fenced.
pub const FENCED_REFUSAL: &str = "fenced: Gateway closed this bot's conversation: it takes no more input.";

/// `wb_interrupt` with `messageId`: what became of that input.
pub const INTERRUPTED: &str = "interrupted";
pub const NOT_STARTED: &str = "not_started";
pub const ENDED: &str = "ended";
