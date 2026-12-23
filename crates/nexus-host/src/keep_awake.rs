//! The person's keep-awake calls on a cloud machine ([`nexus_workbench::machine_awake`]):
//!
//! - `host_keep_awake` reads the hold, the answer wait, and the questions that wait for the person. It also reads what
//!   keeps the machine awake now (`holds`: the heartbeat's `running`, with each item's start and session) and the
//!   person's settings from Gateway (`settings`: null from an older Gateway).
//! - `host_keep_awake_set` takes `{ "holdMinutes": n }` to keep the machine awake, `{ "release": true }` to let it
//!   sleep, and `{ "answerWaitMinutes": n | null }` for how long a question to the person counts as work. One call may
//!   carry several; the settings go first. It answers as `host_keep_awake` does, and the host sends a heartbeat at
//!   once. The machine's own answer wait applies only while Gateway sends no settings.
//! - `host_keep_awake_set` also takes a session hold on its own: `{ "session": "<id>", "until": "archived" }` keeps the
//!   machine awake while that session is neither archived nor deleted, at most the machine limit from now, and
//!   `{ "session": "<id>", "release": true }` ends it. `host_keep_awake` lists them as `sessionHolds`:
//!   `[{ "session", "until": "archived", "endsAt" }]`.
//!
//! A host that is not a cloud machine refuses both.

use std::time::Duration;

use nexus_workbench::Workbench;
use nexus_workbench::machine_awake::running::Running;
use nexus_workbench::machine_awake::{
    DEFAULT_ANSWER_WAIT_MINUTES, HeldBy, MAX_ANSWER_WAIT_MINUTES, MAX_HOLD, MachineAwake, Settings,
};
use serde::Deserialize;
use serde_json::{Value, json};

pub const READ_CALL: &str = "host_keep_awake";
pub const SET_CALL: &str = "host_keep_awake_set";

const NOT_CLOUD: &str = "Only a cloud machine keeps itself awake on request.";

/// A `host_keep_awake_set` body.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Change {
    #[serde(default)]
    hold_minutes: Option<u64>,
    #[serde(default)]
    release: bool,
    /// Absent: unchanged. `null`: back to the default.
    #[serde(default, deserialize_with = "present")]
    answer_wait_minutes: Option<Option<u32>>,
    /// A session hold's session: with `until`, it is set; with `release`, it ends.
    #[serde(default)]
    session: Option<String>,
    /// `"archived"`: the session hold lasts until the person archives the session.
    #[serde(default)]
    until: Option<String>,
}

/// A session hold's only `until`.
const UNTIL_ARCHIVED: &str = "archived";

/// A field that is present, `null` included: absent stays None through `default`.
fn present<'de, D: serde::Deserializer<'de>>(value: D) -> Result<Option<Option<u32>>, D::Error> {
    Option::<u32>::deserialize(value).map(Some)
}

/// What `host_keep_awake` answers, with `holds` what keeps the machine awake now.
pub fn read(awake: &MachineAwake, asking: &[(String, i64)], holds: &[Running], now: i64) -> Value {
    let applied = awake.applied_settings();
    json!({
        "hold": awake.hold(now),
        "answerWaitMinutes": awake.settings().answer_wait_minutes,
        "defaultAnswerWaitMinutes": DEFAULT_ANSWER_WAIT_MINUTES,
        "maxAnswerWaitMinutes": MAX_ANSWER_WAIT_MINUTES,
        "maxHoldMinutes": MAX_HOLD.as_secs() / 60,
        "asking": asking
            .iter()
            .map(|(thread, since)| json!({
                "thread": thread,
                "since": since,
                "counts": applied.answer_counts(*since, now),
            }))
            .collect::<Vec<_>>(),
        "holds": holds,
        "sessionHolds": awake
            .session_holds(now)
            .into_iter()
            .map(|held| json!({ "session": held.session, "until": UNTIL_ARCHIVED, "endsAt": held.ends_at }))
            .collect::<Vec<_>>(),
        "settings": awake.cloud_settings(),
    })
}

/// Applies a `host_keep_awake_set` body. `open` says whether a session exists and is not archived: only such a
/// session takes a hold.
pub fn apply(awake: &MachineAwake, args: Value, now: i64, open: impl Fn(&str) -> bool) -> Result<(), String> {
    let change: Change = serde_json::from_value(args).map_err(|error| format!("Not a keep-awake change: {error}."))?;
    if change.release && change.hold_minutes.is_some() {
        return Err("Pass holdMinutes or release, not both.".into());
    }
    if let Some(session) = change.session.as_deref() {
        return apply_session(awake, &change, session, now, open);
    }
    if change.until.is_some() {
        return Err("until goes with session.".into());
    }
    if let Some(minutes) = change.answer_wait_minutes {
        awake.set_settings(Settings::with_answer_wait(minutes)?)?;
    }
    if let Some(minutes) = change.hold_minutes {
        let max = MAX_HOLD.as_secs() / 60;
        if !(1..=max).contains(&minutes) {
            return Err(format!("holdMinutes is a whole number from 1 to {max}."));
        }
        awake.keep_awake(Duration::from_secs(minutes * 60), HeldBy::Person, "", "", now)?;
    }
    if change.release {
        awake.release(now)?;
    }
    Ok(())
}

/// A session hold's change: `{ "session", "until": "archived" }` sets it, `{ "session", "release": true }` ends it.
/// It takes nothing else.
fn apply_session(
    awake: &MachineAwake,
    change: &Change,
    session: &str,
    now: i64,
    open: impl Fn(&str) -> bool,
) -> Result<(), String> {
    if change.hold_minutes.is_some() || change.answer_wait_minutes.is_some() {
        return Err("A session hold takes session with until or release only.".into());
    }
    match (change.until.as_deref(), change.release) {
        (Some(UNTIL_ARCHIVED), false) => {
            if !open(session) {
                return Err("No open session has this id: it is archived, deleted or unknown.".into());
            }
            awake.hold_session(session, now).map(|_| ())
        }
        (None, true) => awake.release_session(session).map(|_| ()),
        _ => Err(format!(
            "Pass session with until \"{UNTIL_ARCHIVED}\", or with release true."
        )),
    }
}

/// The cloud machine's state, or the refusal off one.
pub fn of(workbench: &Workbench) -> Result<std::sync::Arc<MachineAwake>, String> {
    workbench.machine_awake().ok_or_else(|| NOT_CLOUD.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn set(awake: &MachineAwake, args: Value, asking: &[(String, i64)], now: i64) -> Result<Value, String> {
        apply(awake, args, now, |session| session == "s1")?;
        Ok(read(awake, asking, &[], now))
    }

    #[test]
    fn a_session_hold_is_set_until_archived_and_released() {
        let dir = tempfile::tempdir().expect("temp dir");
        let awake = MachineAwake::load(&dir.path().join("keep-awake.json"));
        let held = set(&awake, json!({ "session": "s1", "until": "archived" }), &[], NOW).expect("set");
        assert_eq!(
            held["sessionHolds"],
            json!([{ "session": "s1", "until": "archived", "endsAt": NOW + 12 * 60 * 60_000 }]),
            "the default machine limit is 12 hours"
        );
        assert_eq!(held["hold"], Value::Null, "the machine's own hold is apart");
        let released = set(&awake, json!({ "session": "s1", "release": true }), &[], NOW).expect("set");
        assert_eq!(released["sessionHolds"], json!([]));
        for bad in [
            json!({ "session": "gone", "until": "archived" }),
            json!({ "session": "s1" }),
            json!({ "session": "s1", "until": "tomorrow" }),
            json!({ "session": "s1", "until": "archived", "release": true }),
            json!({ "session": "s1", "until": "archived", "holdMinutes": 60 }),
            json!({ "until": "archived" }),
        ] {
            assert!(set(&awake, bad.clone(), &[], NOW).is_err(), "{bad}");
        }
        assert!(awake.session_holds(NOW).is_empty());
    }

    #[test]
    fn gateways_settings_are_read_and_their_answer_wait_applies() {
        use nexus_workbench::machine_awake::CloudSettings;
        let dir = tempfile::tempdir().expect("temp dir");
        let awake = MachineAwake::load(&dir.path().join("keep-awake.json"));
        let asking = [("s1".to_string(), NOW - 20 * 60_000)];
        assert_eq!(read(&awake, &asking, &[], NOW)["settings"], Value::Null);
        let cloud = CloudSettings {
            answer_wait_minutes: 10,
            ..CloudSettings::default()
        };
        awake.apply_cloud_settings(Some(cloud)).expect("applied");
        let answer = read(&awake, &asking, &[], NOW);
        assert_eq!(answer["settings"]["answerWaitMinutes"], 10);
        assert_eq!(answer["settings"]["keeps"]["agentRequests"], true);
        assert_eq!(answer["settings"]["machineHoldMinutes"], 720);
        assert_eq!(
            answer["answerWaitMinutes"],
            Value::Null,
            "the machine's own stays as set"
        );
        assert_eq!(answer["asking"][0]["counts"], false, "Gateway's 10 minutes apply");
        assert_eq!(answer["holds"], json!([]));
    }

    #[test]
    fn the_person_holds_releases_and_sets_the_answer_wait_in_one_call() {
        let dir = tempfile::tempdir().expect("temp dir");
        let awake = MachineAwake::load(&dir.path().join("keep-awake.json"));
        let asking = [("s1".to_string(), NOW - 20 * 60_000)];
        let held = set(
            &awake,
            json!({ "holdMinutes": 60, "answerWaitMinutes": 15 }),
            &asking,
            NOW,
        )
        .expect("set");
        assert_eq!(held["hold"]["until"], NOW + 60 * 60_000);
        assert_eq!(held["hold"]["by"], "person");
        assert_eq!(held["answerWaitMinutes"], 15);
        assert_eq!(
            held["asking"][0]["counts"], false,
            "asked 20 minutes ago, past a 15 minute wait"
        );
        let released = set(
            &awake,
            json!({ "release": true, "answerWaitMinutes": null }),
            &asking,
            NOW,
        )
        .expect("set");
        assert_eq!(released["hold"], Value::Null);
        assert_eq!(released["answerWaitMinutes"], Value::Null);
        assert_eq!(released["asking"][0]["counts"], true, "the default wait is 60 minutes");
    }

    #[test]
    fn a_change_out_of_range_or_unknown_is_refused() {
        let dir = tempfile::tempdir().expect("temp dir");
        let awake = MachineAwake::load(&dir.path().join("keep-awake.json"));
        for bad in [
            json!({ "holdMinutes": 0 }),
            json!({ "holdMinutes": 481 }),
            json!({ "answerWaitMinutes": 241 }),
            json!({ "holdMinutes": 60, "release": true }),
            json!({ "sleepAfter": 30 }),
        ] {
            assert!(set(&awake, bad.clone(), &[], NOW).is_err(), "{bad}");
        }
        assert_eq!(awake.hold(NOW), None);
    }
}
