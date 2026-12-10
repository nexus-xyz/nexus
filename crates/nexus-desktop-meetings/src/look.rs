//! What the recording pill says, from the capture's snapshot. Plain rules, no GPUI.

use std::time::Instant;

use nexus_client::meetings::StopReason;
use nexus_desktop_ui::format::elapsed_clock;

use crate::capture::{Ending, Failure, State, System, SystemOff};
use crate::session::Snapshot;
use crate::start;

/// What the pill shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    /// An auto-start's countdown: Stop cancels it.
    Countdown { title: String, left: u64 },
    /// A capture runs: the red dot, the title, the time, Stop, and a line about system audio when it is not on.
    Recording {
        title: String,
        clock: String,
        note: Option<&'static str>,
    },
    /// The last turns go out and the meeting ends.
    Stopping { title: String },
    /// Over: what happened, and Close.
    Over { text: String, failed: bool },
}

pub const WAITING_FOR_MIC: &str = "Waiting for the microphone…";
pub const UNSUPPORTED: &str = "Microphone only: call audio needs macOS 14.2 or later.";
pub const REFUSED: &str = "Microphone only. To add call audio, allow Nexus in System Settings › Privacy & Security › System Audio Recording Only.";
pub const QUIET: &str =
    "No call audio yet. If others speak and this stays, allow Nexus in System Audio Recording Only.";
pub const LOST: &str = "Call audio stopped. Your microphone still records.";

/// The line about system audio, when there is something to say.
pub fn system_note(system: System) -> Option<&'static str> {
    match system {
        System::Opening | System::On => None,
        System::Quiet => Some(QUIET),
        System::Off(SystemOff::Unsupported) => Some(UNSUPPORTED),
        System::Off(SystemOff::Refused) => Some(REFUSED),
        System::Off(SystemOff::Died | SystemOff::Lost) => Some(LOST),
    }
}

/// What a failure says.
pub fn failure_text(failure: &Failure) -> String {
    match failure {
        Failure::Disabled => "Meetings are off.".into(),
        Failure::PolicyOff => "Your organization turned meetings off.".into(),
        Failure::CaptureOpen => "You already take notes in another meeting.".into(),
        Failure::OtherRecorder(name) => format!("{name} is taking notes"),
        Failure::MicRefused => "Nexus can't use the microphone.".into(),
        Failure::NoMicrophone => "No microphone found. Connect one, then try again.".into(),
        Failure::SpeechLost => "Notes stopped: the connection was lost. What was sent is kept.".into(),
        Failure::Unreachable => "Nexus couldn't start the notes. Try again.".into(),
    }
}

/// What an ending says.
pub fn ending_text(ending: Ending) -> &'static str {
    match ending {
        Ending::Stopped(StopReason::Stopped) => "Notes stopped. Nexus writes the summary next.",
        Ending::Stopped(StopReason::Silence) => "Notes stopped after 10 quiet minutes.",
        Ending::Stopped(StopReason::MaxLength) => "Notes stopped at the 4-hour limit.",
        Ending::ByGateway => "This meeting no longer records.",
        Ending::Quit => "Notes stopped when Nexus quit.",
    }
}

/// The pill for `snapshot` at `now`; none when idle.
pub fn look(snapshot: &Snapshot, now: Instant) -> Option<Look> {
    let clock = || elapsed_clock(snapshot.since.map_or_else(Default::default, |since| now - since));
    Some(match &snapshot.state {
        State::Idle => return None,
        State::AskingPermission { meeting, .. } => Look::Recording {
            title: meeting
                .as_ref()
                .map_or_else(String::new, |meeting| meeting.title.clone()),
            clock: clock(),
            note: Some(WAITING_FOR_MIC),
        },
        State::Recording { meeting, system } => Look::Recording {
            title: meeting.title.clone(),
            clock: clock(),
            note: system_note(*system),
        },
        State::Stopping { meeting, .. } => Look::Stopping {
            title: meeting.title.clone(),
        },
        State::Ended { ending, .. } => Look::Over {
            text: ending_text(*ending).into(),
            failed: false,
        },
        State::Failed { failure } => Look::Over {
            text: failure_text(failure),
            failed: true,
        },
    })
}

/// The countdown's pill, `elapsed` into it; none once it ran out.
pub fn countdown(title: &str, elapsed: std::time::Duration) -> Option<Look> {
    start::seconds_left(elapsed).map(|left| Look::Countdown {
        title: title.into(),
        left,
    })
}

/// The text beside the menu-bar item while a capture runs.
pub fn menu_bar_title(look: &Look) -> Option<String> {
    match look {
        Look::Recording { clock, .. } => Some(format!("● {clock}")),
        Look::Countdown { left, .. } => Some(format!("● {left}")),
        Look::Stopping { .. } | Look::Over { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::capture::{Started, Then};

    fn snapshot(state: State) -> Snapshot {
        Snapshot {
            state,
            since: Some(Instant::now()),
            unsent: 0,
        }
    }

    fn daily() -> Started {
        Started {
            id: "mtg_0123456789ab".into(),
            title: "Daily".into(),
        }
    }

    #[test]
    fn a_recording_pill_shows_the_title_and_the_time() {
        let shown = snapshot(State::Recording {
            meeting: daily(),
            system: System::On,
        });
        let at = shown.since.expect("started") + Duration::from_secs(125);
        assert_eq!(
            look(&shown, at),
            Some(Look::Recording {
                title: "Daily".into(),
                clock: "2m 05s".into(),
                note: None
            })
        );
    }

    #[test]
    fn every_system_audio_state_says_what_the_person_can_do() {
        assert_eq!(system_note(System::Opening), None);
        assert_eq!(system_note(System::Quiet), Some(QUIET));
        assert_eq!(system_note(System::Off(SystemOff::Unsupported)), Some(UNSUPPORTED));
        assert_eq!(system_note(System::Off(SystemOff::Refused)), Some(REFUSED));
        assert_eq!(system_note(System::Off(SystemOff::Died)), Some(LOST));
    }

    #[test]
    fn a_capture_shows_a_pill_in_every_state_but_idle() {
        let now = Instant::now();
        assert_eq!(look(&snapshot(State::Idle), now), None);
        let asking = State::AskingPermission {
            meeting: None,
            system: System::Opening,
        };
        assert!(matches!(
            look(&snapshot(asking), now),
            Some(Look::Recording {
                note: Some(WAITING_FOR_MIC),
                ..
            })
        ));
        let stopping = State::Stopping {
            meeting: daily(),
            then: Then::Ended(Ending::Quit),
        };
        assert_eq!(
            look(&snapshot(stopping), now),
            Some(Look::Stopping { title: "Daily".into() })
        );
        let other = State::Failed {
            failure: Failure::OtherRecorder("Ana".into()),
        };
        assert_eq!(
            look(&snapshot(other), now),
            Some(Look::Over {
                text: "Ana is taking notes".into(),
                failed: true
            })
        );
    }

    #[test]
    fn the_countdown_and_the_menu_bar_follow_the_pill() {
        let pill = countdown("Daily", Duration::from_millis(1200)).expect("running");
        assert_eq!(menu_bar_title(&pill), Some("● 4".into()));
        assert_eq!(countdown("Daily", Duration::from_secs(5)), None);
        let recording = Look::Recording {
            title: "Daily".into(),
            clock: "8s".into(),
            note: None,
        };
        assert_eq!(menu_bar_title(&recording), Some("● 8s".into()));
        assert_eq!(menu_bar_title(&Look::Stopping { title: "Daily".into() }), None);
    }
}
