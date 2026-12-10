//! The capture's state machine on this Mac, without audio, network or GPUI. [`step`] takes one event and answers the
//! effects the driver (`session.rs`) runs. Every state meets every event in an arm of its own: a new state or event
//! does not compile until each pair is decided.
//!
//! States: idle, asking permission (the meeting is being created and the streams open, which is when macOS asks for
//! the microphone and the system audio), recording, stopping (the last turns go out and the meeting ends), ended, and
//! failed. The app never starts in any state but idle: a capture the app did not end (it quit, the Mac slept) is ended
//! by the Gateway when its heartbeat stops, and is not resumed.

use nexus_client::meetings::StopReason;

/// The meeting this capture records, once the Gateway created it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Started {
    pub id: String,
    pub title: String,
}

/// The second stream: what the Mac plays, which carries the other people in the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// The tap is opening; macOS may be asking for the permission.
    Opening,
    /// System audio streams.
    On,
    /// The tap delivers only silence: nothing plays, or the permission was refused.
    Quiet,
    /// No system audio for the rest of this capture. The microphone goes on.
    Off(SystemOff),
}

/// Why there is no system audio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemOff {
    /// macOS older than 14.2 has no process taps: microphone only.
    Unsupported,
    /// The tap could not start, which is how a refused permission shows.
    Refused,
    /// The tap stopped delivering audio mid-meeting.
    Died,
    /// Its speech connection broke and did not come back.
    Lost,
}

/// Why a capture could not run, or stopped without the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The Gateway has meetings off (503).
    Disabled,
    /// The organization turned meetings off (403).
    PolicyOff,
    /// This person already captures another meeting (409).
    CaptureOpen,
    /// Another member already captures this event: the name to show.
    OtherRecorder(String),
    /// macOS refused the microphone.
    MicRefused,
    /// No microphone is connected.
    NoMicrophone,
    /// The speech connection broke and did not come back, or no new token came.
    SpeechLost,
    /// The Gateway could not be reached, or answered something else.
    Unreachable,
}

/// How a capture ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The person stopped it, or a limit did.
    Stopped(StopReason),
    /// The Gateway answered that the meeting no longer records.
    ByGateway,
    /// The app quit while it recorded.
    Quit,
}

/// Where a stop goes once the meeting has ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    Ended(Ending),
    Failed(Failure),
}

/// One state of the capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    /// The meeting is created (`meeting` is none until the Gateway answers), then the streams open.
    AskingPermission {
        meeting: Option<Started>,
        system: System,
    },
    Recording {
        meeting: Started,
        system: System,
    },
    /// The streams are closed; the last turns go out and the meeting ends.
    Stopping {
        meeting: Started,
        then: Then,
    },
    Ended {
        meeting: Started,
        ending: Ending,
    },
    Failed {
        failure: Failure,
    },
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The person, the calendar or a series' auto-start asked for a capture.
    Start,
    /// The Gateway created the meeting, and this person records it.
    Created(Started),
    /// The Gateway did not create it.
    CreateFailed(Failure),
    /// The microphone and its speech connection are open.
    MicOpened,
    /// The microphone stream could not open, or broke and did not come back.
    MicFailed(Failure),
    /// The system audio stream changed.
    System(System),
    /// Stop: the person, or a limit.
    Stop(StopReason),
    /// A heartbeat or a post answered 409 `meeting_not_recording`.
    NotRecording,
    /// The end call answered, or gave up.
    EndAnswered,
    /// The app quits.
    Quit,
    /// The person closed the ended or failed capture.
    Dismiss,
}

/// What the driver does after a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Create the meeting.
    Create,
    /// Open both streams for this meeting.
    OpenStreams(String),
    /// Close both streams.
    CloseStreams,
    /// Send the turns heard so far, then end the meeting with this reason.
    End(String, StopReason),
    /// End a meeting created after the person stopped: it never recorded.
    EndUnwanted(String),
    /// The app quits: try one end with a short deadline. The Gateway's heartbeat timeout ends it otherwise.
    EndBeforeQuit(String),
    /// Tell the person, outside the pill, that a capture started (an auto-start) or lost its system audio.
    Notify(Note),
}

/// What a notification says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    Recording,
    SystemAudioLost,
}

impl State {
    /// The state at launch. Whatever the Gateway says it still records, this app does not resume it.
    pub fn at_launch() -> State {
        State::Idle
    }

    /// Whether a capture runs: the pill shows, and nobody records without it.
    pub fn captures(&self) -> bool {
        match self {
            State::AskingPermission { .. } | State::Recording { .. } | State::Stopping { .. } => true,
            State::Idle | State::Ended { .. } | State::Failed { .. } => false,
        }
    }

    /// The meeting being recorded, once created.
    pub fn meeting(&self) -> Option<&Started> {
        match self {
            State::AskingPermission { meeting, .. } => meeting.as_ref(),
            State::Recording { meeting, .. } | State::Stopping { meeting, .. } | State::Ended { meeting, .. } => {
                Some(meeting)
            }
            State::Idle | State::Failed { .. } => None,
        }
    }
}

/// Move `state` on with `event`, and answer the effects to run. An event that does not apply leaves the state as it is
/// and answers no effects.
pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let current = std::mem::replace(state, State::Idle);
    let (next, effects) = transition(current, event);
    *state = next;
    effects
}

fn transition(state: State, event: Event) -> (State, Vec<Effect>) {
    use Effect::*;
    match (state, event) {
        // Start.
        (State::Idle | State::Ended { .. } | State::Failed { .. }, Event::Start) => (
            State::AskingPermission {
                meeting: None,
                system: System::Opening,
            },
            vec![Create],
        ),
        (state @ (State::AskingPermission { .. } | State::Recording { .. } | State::Stopping { .. }), Event::Start) => {
            (state, vec![])
        }

        // The Gateway answers the create.
        (State::AskingPermission { meeting: None, system }, Event::Created(started)) => {
            let id = started.id.clone();
            (
                State::AskingPermission {
                    meeting: Some(started),
                    system,
                },
                vec![OpenStreams(id)],
            )
        }
        // Stopped while the create was on its way: the new meeting never records.
        (State::Idle, Event::Created(started)) => (State::Idle, vec![EndUnwanted(started.id)]),
        (
            state @ (State::AskingPermission { meeting: Some(_), .. }
            | State::Recording { .. }
            | State::Stopping { .. }
            | State::Ended { .. }
            | State::Failed { .. }),
            Event::Created(_),
        ) => (state, vec![]),

        (State::AskingPermission { meeting: None, .. }, Event::CreateFailed(failure)) => {
            (State::Failed { failure }, vec![])
        }
        (
            state @ (State::Idle
            | State::AskingPermission { meeting: Some(_), .. }
            | State::Recording { .. }
            | State::Stopping { .. }
            | State::Ended { .. }
            | State::Failed { .. }),
            Event::CreateFailed(_),
        ) => (state, vec![]),

        // The microphone opens: the capture records.
        (
            State::AskingPermission {
                meeting: Some(meeting),
                system,
            },
            Event::MicOpened,
        ) => (State::Recording { meeting, system }, vec![Notify(Note::Recording)]),
        (
            state @ (State::Idle
            | State::AskingPermission { meeting: None, .. }
            | State::Recording { .. }
            | State::Stopping { .. }
            | State::Ended { .. }
            | State::Failed { .. }),
            Event::MicOpened,
        ) => (state, vec![]),

        // The microphone is refused, missing, or its connection is lost: the meeting ends, and the capture fails.
        (
            State::AskingPermission {
                meeting: Some(meeting), ..
            }
            | State::Recording { meeting, .. },
            Event::MicFailed(failure),
        ) => {
            let id = meeting.id.clone();
            (
                State::Stopping {
                    meeting,
                    then: Then::Failed(failure),
                },
                vec![CloseStreams, End(id, StopReason::Stopped)],
            )
        }
        (
            state @ (State::Idle
            | State::AskingPermission { meeting: None, .. }
            | State::Stopping { .. }
            | State::Ended { .. }
            | State::Failed { .. }),
            Event::MicFailed(_),
        ) => (state, vec![]),

        // The system audio stream changes. The microphone goes on whatever it does.
        (State::AskingPermission { meeting, .. }, Event::System(system)) => {
            (State::AskingPermission { meeting, system }, vec![])
        }
        (
            State::Recording {
                meeting,
                system: before,
            },
            Event::System(system),
        ) => {
            let lost =
                matches!(system, System::Off(SystemOff::Died | SystemOff::Lost)) && !matches!(before, System::Off(_));
            let effects = if lost {
                vec![Notify(Note::SystemAudioLost)]
            } else {
                vec![]
            };
            (State::Recording { meeting, system }, effects)
        }
        (
            state @ (State::Idle | State::Stopping { .. } | State::Ended { .. } | State::Failed { .. }),
            Event::System(_),
        ) => (state, vec![]),

        // Stop.
        (
            State::AskingPermission {
                meeting: Some(meeting), ..
            }
            | State::Recording { meeting, .. },
            Event::Stop(reason),
        ) => {
            let id = meeting.id.clone();
            (
                State::Stopping {
                    meeting,
                    then: Then::Ended(Ending::Stopped(reason)),
                },
                vec![CloseStreams, End(id, reason)],
            )
        }
        // Before the Gateway answered the create: nothing records yet. A meeting it creates later is ended at once.
        (State::AskingPermission { meeting: None, .. }, Event::Stop(_)) => (State::Idle, vec![]),
        (
            state @ (State::Idle | State::Stopping { .. } | State::Ended { .. } | State::Failed { .. }),
            Event::Stop(_),
        ) => (state, vec![]),

        // The Gateway says the meeting no longer records: stop at once. The turns heard so far still go out late.
        (
            State::AskingPermission {
                meeting: Some(meeting), ..
            }
            | State::Recording { meeting, .. },
            Event::NotRecording,
        ) => (
            State::Ended {
                meeting,
                ending: Ending::ByGateway,
            },
            vec![CloseStreams],
        ),
        (
            state @ (State::Idle
            | State::AskingPermission { meeting: None, .. }
            | State::Stopping { .. }
            | State::Ended { .. }
            | State::Failed { .. }),
            Event::NotRecording,
        ) => (state, vec![]),

        // The end answered, or gave up: the Gateway's heartbeat timeout ends a meeting the call did not reach.
        (State::Stopping { meeting, then }, Event::EndAnswered) => match then {
            Then::Ended(ending) => (State::Ended { meeting, ending }, vec![]),
            Then::Failed(failure) => (State::Failed { failure }, vec![]),
        },
        (
            state @ (State::Idle
            | State::AskingPermission { .. }
            | State::Recording { .. }
            | State::Ended { .. }
            | State::Failed { .. }),
            Event::EndAnswered,
        ) => (state, vec![]),

        // Quit.
        (
            State::AskingPermission {
                meeting: Some(meeting), ..
            }
            | State::Recording { meeting, .. }
            | State::Stopping { meeting, .. },
            Event::Quit,
        ) => {
            let id = meeting.id.clone();
            (
                State::Ended {
                    meeting,
                    ending: Ending::Quit,
                },
                vec![CloseStreams, EndBeforeQuit(id)],
            )
        }
        (State::AskingPermission { meeting: None, .. }, Event::Quit) => (State::Idle, vec![]),
        (state @ (State::Idle | State::Ended { .. } | State::Failed { .. }), Event::Quit) => (state, vec![]),

        // Dismiss.
        (State::Ended { .. } | State::Failed { .. }, Event::Dismiss) => (State::Idle, vec![]),
        (
            state @ (State::Idle | State::AskingPermission { .. } | State::Recording { .. } | State::Stopping { .. }),
            Event::Dismiss,
        ) => (state, vec![]),
    }
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
