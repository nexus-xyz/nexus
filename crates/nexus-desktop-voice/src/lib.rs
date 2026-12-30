//! Voice in the composer, in the Assistant and in Code sessions, as the web builds it
//! (the web kit's `voice-call.ts`, `voice-ears.ts`, and the web app's voice components).
//!
//! A hands-free call with Nexus that lives in the composer. The composer keeps its mic for dictation; "Voice" (or
//! ⇧⌘V) starts a call. During the call the box says the call's state in place of its placeholder, the mic button mutes,
//! and End call ends it. Each turn the person speaks is a normal message in the thread; Nexus says the answer with the
//! Gateway's voice, or the Mac's own. The person can talk over it, by voice or with Space, mute, type and send with
//! Enter, or end the call with Esc. The end-of-call card lands in the thread. Voice never approves a write.
//!
//! - `call.rs`: the call's ten states and its turns, without GPUI.
//! - `live.rs`: the call behind a composer, which runs `call.rs`. `composer.rs`: what the composer shows of it, as
//!   plain rules; `composer_view.rs` draws it; `in_composer.rs` is what each composer calls. `dots.rs`: the End call pill's dots; `motion.rs`: their maths.
//! - `cards.rs`: how voice answers a card, behind "Answer cards by voice": its risk, its read-back, the words.
//! - `spoken.rs`: what Nexus says for an answer, the echo filter, and the end-of-call card.
//! - `ears.rs`: the microphone and the speech service, dictation's path. `ask.rs`: a turn's ask.
//! - `microphone.rs`: the call's microphone, with the Mac's echo cancellation (`voice_io.rs`) where it can.
//! - `sentences.rs`: the answer cut into sentences as it streams. `reveal.rs`: when each spoken word shows.
//! - `gateway_voice.rs`: the Gateway's voice (ElevenLabs), a sentence at a time. `speaker.rs`: the system voice it
//!   falls back on. `latency.rs`: how long a turn waits for its first sound, for the debug log.
//! - `summary.rs`: the end-of-call card in the thread.
//! - `stream.rs`: an answer said as it streams, the Assistant's and every relayed turn's: one cut, one budget.
//! - `notes.rs`: what a relayed call says besides the answers: the rest of a brief on "say more" (`asides.rs`), the
//!   agent's step on "status", and spoken progress notes (`progress.rs`, `call_notes.rs`).
//! - `relay.rs`: a Code session's call: each spoken turn goes to the session's agent, and its answer is said as it
//!   streams. A side chat's call relays the same way. `chat_relay.rs`: the main chat's and the panel's.

mod asides;
mod ask;
pub mod call;
pub mod cards;
pub mod chat_relay;
pub mod composer;
pub mod composer_view;
pub mod dots;
pub mod ears;
/// Stand-ins for the app's tests too: `cfg(test)` is set only for this crate's own tests.
#[cfg(any(test, feature = "test-support"))]
pub mod fakes;
pub mod gateway_voice;
pub mod in_composer;
mod latency;
pub mod live;
pub mod mic;
pub mod mic_view;
mod microphone;
pub mod motion;
mod notes;
pub mod progress;
pub mod relay;
pub mod reveal;
mod sentences;
pub mod speaker;
pub mod spoken;
pub mod stream;
mod summary;
#[cfg(target_os = "macos")]
mod voice_io;

pub use ears::Hearing;
pub use live::{Senses, VoiceCall, VoiceEvent};
pub use spoken::VoiceSummary;
pub use summary::card as summary_card;
