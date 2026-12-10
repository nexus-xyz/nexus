//! Meeting capture in Nexus Desktop: the person's microphone and the Mac's system audio, as two text streams, while a
//! pill shows it records. No bot joins the call, and no audio is kept: each stream goes straight to the speech service
//! with a short-lived meeting token from the Gateway, and only finished turns, as text, go to the Gateway.
//!
//! Everything here is hidden unless the Gateway says meetings are on for the person (`GET /v1/meetings/status`).
//!
//! - `capture.rs`: the capture's state machine. `session.rs`: one capture run with its effects.
//! - `turns.rs`: the turns waiting for the Gateway, in memory. `transcript.rs`: speech messages read as turns.
//! - `limits.rs`: when a capture stops by itself. `start.rs`: how one begins (notice, countdown, ask).
//! - `calendar.rs`: the event that starts now, its series, and the meeting it creates.
//! - `api.rs`: the Gateway behind a trait. `fake.rs`: a fake Gateway that answers the contract, for tests.
//! - `streams.rs`: the two streams behind a trait. `live.rs`: the real ones. `system_audio.rs`: the system audio
//!   stream's state. `tap.rs`: the Core Audio process tap, the only unsafe code (macOS 14.2 and later).
//! - `look.rs`: what the pill says. `pill.rs`: the pill. `notice.rs`: the sheet that says to tell the participants.

pub mod api;
pub mod calendar;
pub mod capture;
#[cfg(any(test, feature = "test-support"))]
pub mod fake;
pub mod limits;
pub mod live;
pub mod look;
pub mod notice;
pub mod pill;
pub mod session;
pub mod start;
pub mod streams;
pub mod system_audio;
#[cfg(target_os = "macos")]
mod tap;
mod transcript;
pub mod turns;

pub use api::{Gateway, MeetingsApi};
pub use notice::{NoticeEvent, NoticeSheet};
pub use pill::{MeetingPill, PillEvent, Shown};
pub use session::{Capture, Plan, Snapshot};
