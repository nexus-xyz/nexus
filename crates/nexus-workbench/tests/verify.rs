//! The rules of `nexus_workbench::verify`. A few examples show behavior a person can read. One property test runs
//! random event sequences and checks every rule after each event.

use std::time::Duration;

use nexus_workbench::verify::{Attempt, CheckId, Effect, Event, Machine, Outcome, Reason, Running, Standing, Waiting};
use proptest::prelude::*;

const LIMIT: Duration = Duration::from_secs(60);

fn id(n: u8) -> String {
    format!("a{n}")
}

/// Three attempts of one fan-out, each with its branch at `c0`.
fn fan_out() -> Machine {
    let mut machine = Machine::new(LIMIT);
    for n in 0..3 {
        machine.apply(
            0,
            Event::Track {
                attempt: id(n),
                group: "g".into(),
                head: "c0".into(),
            },
        );
    }
    machine
}

fn request(machine: &mut Machine, now: i64, n: u8) -> Vec<Effect> {
    machine.apply(now, Event::Request { attempt: id(n) })
}

fn finish(machine: &mut Machine, now: i64, check: CheckId, outcome: Outcome) -> Vec<Effect> {
    machine.apply(now, Event::Finished { check, outcome })
}

fn keep(machine: &mut Machine, n: u8, confirmed: bool) -> Vec<Effect> {
    machine.apply(
        0,
        Event::Keep {
            attempt: id(n),
            confirmed,
        },
    )
}

#[test]
fn keep_names_why_it_asks() {
    let mut machine = fan_out();
    assert_eq!(machine.keep_reason("a0"), Some(Reason::NeverChecked));
    request(&mut machine, 0, 0);
    assert_eq!(machine.keep_reason("a0"), Some(Reason::Checking));
    finish(&mut machine, 1, 1, Outcome::Passed);
    assert_eq!(machine.keep_reason("a0"), None);
    machine.apply(
        2,
        Event::HeadMoved {
            attempt: id(0),
            head: "c1".into(),
        },
    );
    assert_eq!(machine.keep_reason("a0"), Some(Reason::Stale));
    request(&mut machine, 3, 0);
    finish(&mut machine, 4, 2, Outcome::Failed);
    assert_eq!(machine.keep_reason("a0"), Some(Reason::NotPassed));
}

#[test]
fn keep_asks_unless_the_attempt_has_a_fresh_pass_or_the_person_confirms() {
    let mut machine = fan_out();
    let ask = Effect::Ask {
        attempt: id(0),
        reason: Reason::NeverChecked,
    };
    assert_eq!(keep(&mut machine, 0, false), vec![ask]);
    assert_eq!(keep(&mut machine, 0, true), vec![Effect::Merge { attempt: id(0) }]);

    let mut machine = fan_out();
    request(&mut machine, 0, 1);
    finish(&mut machine, 1, 1, Outcome::Passed);
    assert_eq!(keep(&mut machine, 1, false), vec![Effect::Merge { attempt: id(1) }]);
}

#[test]
fn a_check_runs_on_the_commit_the_branch_had_when_it_started() {
    let mut machine = fan_out();
    request(&mut machine, 0, 0);
    request(&mut machine, 0, 1);
    machine.apply(
        1,
        Event::HeadMoved {
            attempt: id(1),
            head: "c1".into(),
        },
    );
    let next = finish(&mut machine, 2, 1, Outcome::Passed);
    assert!(matches!(next.as_slice(), [Effect::Run { commit, .. }] if commit == "c1"));
}

#[test]
fn a_check_past_its_limit_ends_as_could_not_run_and_the_next_one_starts() {
    let mut machine = fan_out();
    request(&mut machine, 0, 0);
    request(&mut machine, 0, 1);
    let effects = machine.apply(LIMIT.as_millis() as i64, Event::Tick);
    assert!(matches!(
        effects.as_slice(),
        [Effect::Stop { check: 1 }, Effect::Run { check: 2, .. }]
    ));
    let outcome = machine
        .attempt("a0")
        .and_then(|a| a.verdict.as_ref())
        .map(|v| v.outcome);
    assert_eq!(outcome, Some(Outcome::CouldNotRun));
}

#[test]
fn a_merge_discards_the_siblings_and_stops_their_checks() {
    let mut machine = fan_out();
    request(&mut machine, 0, 1);
    request(&mut machine, 0, 2);
    request(&mut machine, 0, 0);
    finish(&mut machine, 1, 1, Outcome::Passed);
    // a2 runs now, and a0 waits.
    keep(&mut machine, 1, false);
    let effects = machine.apply(2, Event::Merged { attempt: id(1) });
    assert!(effects.contains(&Effect::Stop { check: 2 }));
    assert!(machine.running().is_none());
    assert_eq!(machine.waiting().count(), 0);
    let standing = |n: u8| machine.attempt(&id(n)).map(|a| a.standing);
    assert_eq!(standing(1), Some(Standing::Kept));
    assert_eq!(standing(0), Some(Standing::Discarded));
    assert_eq!(standing(2), Some(Standing::Discarded));
}

#[test]
fn a_failed_merge_leaves_the_siblings_open() {
    let mut machine = fan_out();
    keep(&mut machine, 0, true);
    machine.apply(1, Event::MergeFailed { attempt: id(0) });
    let open = machine.attempts().filter(|(_, a)| a.standing == Standing::Open).count();
    assert_eq!(open, 3);
}

fn outcome() -> impl Strategy<Value = Outcome> {
    prop_oneof![
        Just(Outcome::Passed),
        Just(Outcome::Failed),
        Just(Outcome::CouldNotRun),
        Just(Outcome::Stopped),
    ]
}

/// Few names, so events hit the same attempts, groups and commits often.
fn event() -> impl Strategy<Value = Event> {
    let attempt = || (0u8..4).prop_map(id);
    prop_oneof![
        2 => (attempt(), 0u8..2, 0u8..3).prop_map(|(attempt, group, head)| Event::Track {
            attempt,
            group: format!("g{group}"),
            head: format!("c{head}"),
        }),
        3 => attempt().prop_map(|attempt| Event::Request { attempt }),
        2 => (attempt(), 0u8..3).prop_map(|(attempt, head)| Event::HeadMoved {
            attempt,
            head: format!("c{head}"),
        }),
        3 => (1u64..8, outcome()).prop_map(|(check, outcome)| Event::Finished { check, outcome }),
        1 => attempt().prop_map(|attempt| Event::StopCheck { attempt }),
        2 => (attempt(), any::<bool>()).prop_map(|(attempt, confirmed)| Event::Keep { attempt, confirmed }),
        1 => attempt().prop_map(|attempt| Event::Merged { attempt }),
        1 => attempt().prop_map(|attempt| Event::MergeFailed { attempt }),
        1 => attempt().prop_map(|attempt| Event::Discard { attempt }),
        1 => Just(Event::Tick),
    ]
}

/// What holds in every state the machine can reach.
fn invariants(machine: &Machine) -> Result<(), TestCaseError> {
    let waiting: Vec<&Waiting> = machine.waiting().collect();
    prop_assert!(
        waiting.windows(2).all(|pair| pair[0].check < pair[1].check),
        "waiting checks are in request order: {waiting:?}"
    );
    let mut names: Vec<&str> = waiting.iter().map(|wait| wait.attempt.as_str()).collect();
    names.extend(machine.running().map(|run: &Running| run.attempt.as_str()));
    let total = names.len();
    names.sort_unstable();
    names.dedup();
    prop_assert_eq!(names.len(), total, "an attempt has one check at a time");
    for name in &names {
        let standing = machine.attempt(name).map(|attempt| attempt.standing);
        prop_assert_eq!(standing, Some(Standing::Open), "only an open attempt has a check");
    }
    if let Some(run) = machine.running() {
        prop_assert!(waiting.iter().all(|wait| wait.check > run.check));
    }
    for (name, attempt) in machine.attempts() {
        let same_group = || machine.attempts().filter(|(_, other)| other.group == attempt.group);
        let held = same_group()
            .filter(|(_, other)| matches!(other.standing, Standing::Merging | Standing::Kept))
            .count();
        prop_assert!(held <= 1, "{name}: one attempt of a group is kept");
        if attempt.standing == Standing::Kept {
            prop_assert!(
                same_group().all(|(other, a)| other == name || a.standing == Standing::Discarded),
                "{name}: its siblings are discarded"
            );
        }
    }
    Ok(())
}

/// What one event may and may not change.
fn transition(
    before: &Machine,
    after: &Machine,
    event: &Event,
    effects: &[Effect],
    now: i64,
) -> Result<(), TestCaseError> {
    for (name, old) in before.attempts() {
        let new = after.attempt(name);
        prop_assert!(new.is_some(), "{name} stays tracked");
        let Some(new) = new else { continue };
        if matches!(old.standing, Standing::Discarded | Standing::Kept) {
            prop_assert_eq!(new.standing, old.standing, "{} keeps its standing", name);
        }
        if let (Some(old), Some(new)) = (&old.verdict, &new.verdict) {
            prop_assert!(new.check >= old.check, "{name}: an older result replaced a newer one");
        }
        prop_assert!(old.verdict.is_none() || new.verdict.is_some(), "{name} keeps a verdict");
    }
    for effect in effects {
        if let Effect::Merge { attempt } = effect {
            let confirmed = matches!(event, Event::Keep { confirmed: true, .. });
            prop_assert!(
                confirmed || before.keep_reason(attempt).is_none(),
                "Keep on {attempt} merged without a fresh pass or an answer"
            );
        }
    }
    if let Event::HeadMoved { attempt, head } = event
        && let Some(verdict) = before.attempt(attempt).and_then(|a| a.verdict.as_ref())
        && verdict.commit != *head
    {
        prop_assert!(
            !after.attempt(attempt).is_some_and(Attempt::fresh_pass),
            "a pass on {} still counts after the branch moved to {head}",
            verdict.commit
        );
    }
    // Time may end the running check in the same step, so only a result that arrives in time must change nothing.
    if let Event::Finished { check, .. } = event
        && before
            .running()
            .is_none_or(|run| run.check != *check && now < run.deadline)
    {
        let old: Vec<_> = before.attempts().collect();
        let new: Vec<_> = after.attempts().collect();
        prop_assert_eq!(old, new, "a result for a check that is not running changed an attempt");
    }
    if let Some(run) = before.running()
        && now >= run.deadline
    {
        prop_assert!(
            after.running().is_none_or(|now_running| now_running.check != run.check),
            "check {} ran past its limit",
            run.check
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn every_rule_holds_after_every_event(steps in prop::collection::vec((0i64..40_000, event()), 1..80)) {
        let mut machine = Machine::new(LIMIT);
        let mut now = 0;
        let mut last_started = 0;
        for (elapsed, event) in steps {
            now += elapsed;
            let before = machine.clone();
            let effects = machine.apply(now, event.clone());
            invariants(&machine)?;
            transition(&before, &machine, &event, &effects, now)?;
            for effect in &effects {
                if let Effect::Run { check, .. } = effect {
                    prop_assert!(*check > last_started, "check {check} started out of order");
                    last_started = *check;
                }
            }
        }
    }
}
