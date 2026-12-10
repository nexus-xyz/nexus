use super::*;
use Effect::*;

fn daily() -> Started {
    Started {
        id: "mtg_0123456789ab".into(),
        title: "Daily".into(),
    }
}

fn creating() -> State {
    State::AskingPermission {
        meeting: None,
        system: System::Opening,
    }
}

fn asking() -> State {
    State::AskingPermission {
        meeting: Some(daily()),
        system: System::Opening,
    }
}

fn recording(system: System) -> State {
    State::Recording {
        meeting: daily(),
        system,
    }
}

fn stopping(then: Then) -> State {
    State::Stopping { meeting: daily(), then }
}

fn ended(ending: Ending) -> State {
    State::Ended {
        meeting: daily(),
        ending,
    }
}

fn failed(failure: Failure) -> State {
    State::Failed { failure }
}

/// `step` from `from` with `event`: the state it lands in, and the effects.
fn go(from: State, event: Event) -> (State, Vec<Effect>) {
    let mut state = from;
    let effects = step(&mut state, event);
    (state, effects)
}

const ID: &str = "mtg_0123456789ab";

// One test per transition.

#[test]
fn idle_start_asks_permission_and_creates_the_meeting() {
    assert_eq!(go(State::Idle, Event::Start), (creating(), vec![Create]));
}

#[test]
fn ended_or_failed_start_begins_a_new_capture() {
    assert_eq!(go(ended(Ending::Quit), Event::Start), (creating(), vec![Create]));
    assert_eq!(
        go(failed(Failure::SpeechLost), Event::Start),
        (creating(), vec![Create])
    );
}

#[test]
fn created_opens_both_streams() {
    assert_eq!(
        go(creating(), Event::Created(daily())),
        (asking(), vec![OpenStreams(ID.into())])
    );
}

#[test]
fn created_after_a_stop_ends_the_unwanted_meeting() {
    assert_eq!(
        go(State::Idle, Event::Created(daily())),
        (State::Idle, vec![EndUnwanted(ID.into())])
    );
}

#[test]
fn a_refused_create_fails() {
    for failure in [
        Failure::Disabled,
        Failure::PolicyOff,
        Failure::CaptureOpen,
        Failure::OtherRecorder("Ana".into()),
        Failure::Unreachable,
    ] {
        assert_eq!(
            go(creating(), Event::CreateFailed(failure.clone())),
            (failed(failure), vec![])
        );
    }
}

#[test]
fn the_microphone_opening_starts_recording_and_notifies() {
    assert_eq!(
        go(asking(), Event::MicOpened),
        (recording(System::Opening), vec![Notify(Note::Recording)])
    );
}

#[test]
fn a_refused_microphone_ends_the_meeting_and_fails() {
    assert_eq!(
        go(asking(), Event::MicFailed(Failure::MicRefused)),
        (
            stopping(Then::Failed(Failure::MicRefused)),
            vec![CloseStreams, End(ID.into(), StopReason::Stopped)]
        )
    );
}

#[test]
fn a_lost_speech_connection_or_a_refused_token_mid_meeting_ends_it_and_fails() {
    // A token that expires opens a new one inside the stream (`live.rs`); only one that does not come back arrives here.
    assert_eq!(
        go(recording(System::On), Event::MicFailed(Failure::SpeechLost)),
        (
            stopping(Then::Failed(Failure::SpeechLost)),
            vec![CloseStreams, End(ID.into(), StopReason::Stopped)]
        )
    );
}

#[test]
fn system_audio_changes_while_asking_permission_are_kept() {
    let refused = System::Off(SystemOff::Refused);
    assert_eq!(
        go(asking(), Event::System(refused)),
        (
            State::AskingPermission {
                meeting: Some(daily()),
                system: refused
            },
            vec![]
        )
    );
    // Before the create answered too.
    let unsupported = System::Off(SystemOff::Unsupported);
    assert_eq!(
        go(creating(), Event::System(unsupported)),
        (
            State::AskingPermission {
                meeting: None,
                system: unsupported
            },
            vec![]
        )
    );
}

#[test]
fn system_audio_turning_on_or_quiet_while_recording_changes_nothing_else() {
    assert_eq!(
        go(recording(System::Opening), Event::System(System::On)),
        (recording(System::On), vec![])
    );
    assert_eq!(
        go(recording(System::On), Event::System(System::Quiet)),
        (recording(System::Quiet), vec![])
    );
}

#[test]
fn the_tap_dying_mid_meeting_keeps_the_microphone_and_notifies_once() {
    let died = System::Off(SystemOff::Died);
    assert_eq!(
        go(recording(System::On), Event::System(died)),
        (recording(died), vec![Notify(Note::SystemAudioLost)])
    );
    // Already off: no second notification.
    let lost = System::Off(SystemOff::Lost);
    assert_eq!(go(recording(died), Event::System(lost)), (recording(lost), vec![]));
}

#[test]
fn a_refused_system_audio_permission_records_the_microphone_only() {
    let refused = System::Off(SystemOff::Refused);
    let (state, effects) = go(asking(), Event::System(refused));
    assert!(effects.is_empty());
    assert_eq!(
        go(state, Event::MicOpened),
        (recording(refused), vec![Notify(Note::Recording)])
    );
}

#[test]
fn stop_while_recording_closes_the_streams_and_ends() {
    for reason in [StopReason::Stopped, StopReason::Silence, StopReason::MaxLength] {
        assert_eq!(
            go(recording(System::On), Event::Stop(reason)),
            (
                stopping(Then::Ended(Ending::Stopped(reason))),
                vec![CloseStreams, End(ID.into(), reason)]
            )
        );
    }
}

#[test]
fn stop_while_asking_permission_ends_the_created_meeting() {
    assert_eq!(
        go(asking(), Event::Stop(StopReason::Stopped)),
        (
            stopping(Then::Ended(Ending::Stopped(StopReason::Stopped))),
            vec![CloseStreams, End(ID.into(), StopReason::Stopped)]
        )
    );
}

#[test]
fn stop_before_the_create_answered_goes_back_to_idle() {
    assert_eq!(go(creating(), Event::Stop(StopReason::Stopped)), (State::Idle, vec![]));
}

#[test]
fn the_gateway_saying_not_recording_stops_at_once() {
    assert_eq!(
        go(recording(System::On), Event::NotRecording),
        (ended(Ending::ByGateway), vec![CloseStreams])
    );
    assert_eq!(
        go(asking(), Event::NotRecording),
        (ended(Ending::ByGateway), vec![CloseStreams])
    );
}

#[test]
fn the_end_answering_lands_where_the_stop_said() {
    let stopped = Ending::Stopped(StopReason::Stopped);
    assert_eq!(
        go(stopping(Then::Ended(stopped)), Event::EndAnswered),
        (ended(stopped), vec![])
    );
    assert_eq!(
        go(stopping(Then::Failed(Failure::MicRefused)), Event::EndAnswered),
        (failed(Failure::MicRefused), vec![])
    );
}

#[test]
fn quitting_while_recording_ends_with_a_short_deadline() {
    for from in [
        asking(),
        recording(System::On),
        stopping(Then::Ended(Ending::Stopped(StopReason::Stopped))),
    ] {
        assert_eq!(
            go(from, Event::Quit),
            (ended(Ending::Quit), vec![CloseStreams, EndBeforeQuit(ID.into())])
        );
    }
}

#[test]
fn quitting_before_the_create_answered_leaves_nothing_to_end() {
    assert_eq!(go(creating(), Event::Quit), (State::Idle, vec![]));
}

#[test]
fn dismiss_clears_an_ended_or_failed_capture() {
    assert_eq!(go(ended(Ending::ByGateway), Event::Dismiss), (State::Idle, vec![]));
    assert_eq!(go(failed(Failure::NoMicrophone), Event::Dismiss), (State::Idle, vec![]));
}

#[test]
fn the_next_launch_starts_idle_and_resumes_nothing() {
    let state = State::at_launch();
    assert_eq!(state, State::Idle);
    assert!(!state.captures());
}

// Every pair that is not a transition above leaves the state as it is.

fn every_state() -> Vec<State> {
    vec![
        State::Idle,
        creating(),
        asking(),
        recording(System::On),
        stopping(Then::Ended(Ending::Stopped(StopReason::Stopped))),
        ended(Ending::Quit),
        failed(Failure::SpeechLost),
    ]
}

fn every_event() -> Vec<Event> {
    vec![
        Event::Start,
        Event::Created(daily()),
        Event::CreateFailed(Failure::Unreachable),
        Event::MicOpened,
        Event::MicFailed(Failure::MicRefused),
        Event::System(System::On),
        Event::Stop(StopReason::Stopped),
        Event::NotRecording,
        Event::EndAnswered,
        Event::Quit,
        Event::Dismiss,
    ]
}

/// The pairs the tests above cover, by state index and event index in [`every_state`] and [`every_event`].
fn moves(state: usize, event: usize) -> bool {
    let (idle, creating, asking, recording, stopping, ended, failed) = (0, 1, 2, 3, 4, 5, 6);
    match event {
        0 => [idle, ended, failed].contains(&state),
        1 => [idle, creating].contains(&state),
        2 => state == creating,
        3 => state == asking,
        4 => [asking, recording].contains(&state),
        // The sample recording state already has system audio on: the same value changes nothing.
        5 => [creating, asking].contains(&state),
        6 => [creating, asking, recording].contains(&state),
        7 => [asking, recording].contains(&state),
        8 => state == stopping,
        9 => [creating, asking, recording, stopping].contains(&state),
        10 => [ended, failed].contains(&state),
        _ => unreachable!("every_event has 11 events"),
    }
}

#[test]
fn every_other_pair_leaves_the_state_and_does_nothing() {
    for (si, state) in every_state().into_iter().enumerate() {
        for (ei, event) in every_event().into_iter().enumerate() {
            let (next, effects) = go(state.clone(), event.clone());
            if moves(si, ei) {
                assert!(
                    next != state || !effects.is_empty(),
                    "{state:?} + {event:?} should move"
                );
            } else {
                assert_eq!((next, effects), (state.clone(), vec![]), "{state:?} + {event:?}");
            }
        }
    }
}

#[test]
fn a_capture_runs_from_asking_permission_until_it_ended() {
    let runs: Vec<bool> = every_state().iter().map(State::captures).collect();
    assert_eq!(runs, [false, true, true, true, true, false, false]);
    assert_eq!(creating().meeting(), None);
    assert_eq!(ended(Ending::Quit).meeting(), Some(&daily()));
}
