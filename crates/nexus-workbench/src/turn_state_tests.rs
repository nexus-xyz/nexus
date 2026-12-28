use super::*;

fn turn(phase: TurnPhase) -> TurnFacts {
    TurnFacts {
        phase,
        waits: false,
        editing: false,
        in_line: phase == TurnPhase::Waiting,
        on_its_way: phase == TurnPhase::Waiting,
    }
}

fn waiting() -> TurnFacts {
    TurnFacts {
        waits: true,
        in_line: false,
        on_its_way: false,
        ..turn(TurnPhase::Waiting)
    }
}

/// A run whose agent said hello, with `turns`.
fn run(turns: &[TurnFacts]) -> Facts {
    Facts {
        initialized: true,
        turns: turns.to_vec(),
        anything_in_line: turns.iter().any(|turn| turn.in_line),
        ..Facts::default()
    }
}

/// The earlier states win, and no state that can happen breaks a rule.
#[test]
fn each_state_is_named_from_its_flags_and_breaks_no_rule() {
    use TurnPhase::{Active, InterruptRequested, ResultReady, Waiting};
    let busy = run(&[turn(Active), waiting()]);
    let cases = [
        (Facts::default(), TurnState::Starting),
        (run(&[]), TurnState::Idle),
        (run(&[turn(Waiting), waiting()]), TurnState::Sending),
        (busy.clone(), TurnState::Working),
        (run(&[turn(InterruptRequested)]), TurnState::Interrupting),
        (run(&[turn(ResultReady)]), TurnState::Finishing),
        // A turn the agent runs next, for a message it refused to take into this one.
        (run(&[turn(Active), turn(Active), waiting()]), TurnState::Working),
        (
            Facts {
                paused: true,
                ..run(&[waiting(), waiting()])
            },
            TurnState::Paused,
        ),
        (
            Facts {
                settling: true,
                releasing: true,
                release_queued: true,
                ..run(&[turn(Waiting)])
            },
            TurnState::Finishing,
        ),
        (
            Facts {
                question_open: true,
                ..busy.clone()
            },
            TurnState::Asking,
        ),
        (
            Facts {
                question_open: true,
                stopping: true,
                cut_short: true,
                ..busy.clone()
            },
            TurnState::Stopping,
        ),
        (
            Facts {
                stopping: true,
                reaped: true,
                ..busy
            },
            TurnState::Exited,
        ),
        (
            // The clean-up took the queue. The flags of the last turn stay as they were.
            Facts {
                done: true,
                paused: true,
                releasing: true,
                ..run(&[])
            },
            TurnState::Ended,
        ),
    ];
    for (facts, state) in cases {
        assert_eq!(turn_state(&facts), state);
        assert_eq!(broken_rules(&facts), [], "{state:?}");
    }
}

#[test]
fn each_impossible_combination_is_named() {
    use TurnPhase::{Active, Waiting};
    let cases = [
        (
            Facts {
                paused: true,
                ..run(&[turn(Active)])
            },
            Broken::PausedInATurn,
        ),
        (
            Facts {
                paused: true,
                ..run(&[])
            },
            Broken::PausedWithNothing,
        ),
        (run(&[waiting()]), Broken::WaitsForNobody),
        (run(&[turn(Active), waiting(), turn(Active)]), Broken::OutOfOrder),
        (
            run(&[TurnFacts {
                in_line: false,
                ..turn(Waiting)
            }]),
            Broken::MessageNotInLine,
        ),
        (
            run(&[
                turn(Active),
                TurnFacts {
                    on_its_way: true,
                    ..waiting()
                },
            ]),
            Broken::MessageTwice,
        ),
        (
            run(&[TurnFacts {
                editing: true,
                ..turn(Active)
            }]),
            Broken::RewritesAGivenMessage,
        ),
        (
            Facts {
                interrupt_for_first: Some(false),
                ..run(&[turn(Waiting)])
            },
            Broken::InterruptForAnotherTurn,
        ),
        (
            Facts {
                releasing: true,
                ..run(&[turn(Active)])
            },
            Broken::ReleasesNothing,
        ),
        (
            Facts {
                release_queued: true,
                ..run(&[turn(Waiting)])
            },
            Broken::ReleasesFromTheQueueOnly,
        ),
        (
            Facts {
                cut_short: true,
                ..run(&[])
            },
            Broken::CutShortWithoutAStop,
        ),
        (
            Facts {
                done: true,
                ..run(&[waiting()])
            },
            Broken::MessageAfterTheEnd,
        ),
        (
            Facts {
                done: true,
                question_open: true,
                ..run(&[])
            },
            Broken::QuestionAfterTheEnd,
        ),
    ];
    for (facts, rule) in cases {
        assert_eq!(broken_rules(&facts), [rule]);
    }
}

#[test]
fn a_kind_is_logged_once() {
    let logged = AtomicU32::new(0);
    assert!(first_time(&logged, Broken::OutOfOrder));
    assert!(first_time(&logged, Broken::PausedInATurn));
    assert!(!first_time(&logged, Broken::OutOfOrder));
}
