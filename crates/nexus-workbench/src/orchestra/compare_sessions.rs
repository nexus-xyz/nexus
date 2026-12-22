//! `compare_sessions`: the judge of a fan-out. Part 5 of #2010. An agent asks a judge of another vendor to recommend
//! one of the attempts it started.
//!
//! The judge only reads: the attempts' diffs and Nexus's verdicts ([`crate::verify_judge`]). It runs no test and merges
//! nothing. The answer names the recommended attempt and a short reason. The person still chooses "Keep this one".
//! The recommendation holds only while every attempt is at the commit the judge read: when one moves, the compare card
//! and `verification_status` stop showing it.
//!
//! Like `verify_sessions` it is listed only while `NEXUS_VERIFY_FAN_OUT` is on, and Claude Code asks before each call:
//! it starts a session of another agent, on that agent's own account. The call can take minutes, so the server streams
//! its answer with keep-alives.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::Workbench;
use crate::linked::{OrchCode, OrchError};
use crate::verify_run::REFUSED;

use super::tools::{bad, result};

pub const NAME: &str = "compare_sessions";

const MAX_ATTEMPTS: usize = 16;

pub(super) fn definition() -> Value {
    json!({
        "name": NAME,
        "title": "Judge the attempts of a fan-out",
        "description": format!(
            "Asks a judge to recommend one of the attempts this session started on one task. The judge is an agent \
             of another vendor than every attempt's: it reads the diffs and Nexus's check verdicts, runs nothing and \
             merges nothing. The answer is recommended (a session id), reason and judge. The person still chooses \
             which attempt to keep. The recommendation holds only while every attempt is at the commit the judge \
             read. With no agent of another vendor available the answer is the error no_other_vendor, and no judge \
             runs. 2 to {MAX_ATTEMPTS} attempts. It can take minutes. It works only while NEXUS_VERIFY_FAN_OUT is on."
        ),
        "inputSchema": {
            "type": "object",
            "properties": {
                "session_ids": {"type": "array", "items": {"type": "string", "minLength": 1}, "minItems": 2,
                    "maxItems": MAX_ATTEMPTS, "description": "The attempts, subsessions this session started."}
            },
            "required": ["session_ids"],
            "additionalProperties": false
        },
        "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false}
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    session_ids: Vec<String>,
}

/// The attempts in a well-formed call: 2 to 16 distinct, non-empty ids.
fn parse(arguments: Option<&Value>) -> Result<Vec<String>, OrchError> {
    let input = arguments.and_then(|value| serde_json::from_value::<Input>(value.clone()).ok());
    let ids = input.map(|input| input.session_ids).filter(|ids| {
        (2..=MAX_ATTEMPTS).contains(&ids.len())
            && ids.iter().all(|id| !id.is_empty())
            && ids.iter().enumerate().all(|(ix, id)| !ids[..ix].contains(id))
    });
    ids.ok_or_else(|| bad("Give 2 to 16 different session_ids."))
}

/// What `compare_sessions` checks before it starts a judge: a call that is well formed, from a session that may start
/// sessions, on attempts it started. Err: the error result to answer with.
pub fn admit(
    workbench: &Workbench,
    caller: &str,
    arguments: Option<&Value>,
    enabled: bool,
) -> Result<(String, Vec<String>), Value> {
    let ids = parse(arguments).map_err(|error| result(Err(error)))?;
    if !enabled {
        return Err(result(Err(OrchError::new(OrchCode::Off, REFUSED))));
    }
    let parent = workbench
        .orchestrating_parent(caller)
        .and_then(|parent| workbench.check_plan_mutation(&parent, "judge attempts").map(|_| parent))
        .map_err(|error| result(Err(error)))?;
    for id in &ids {
        super::verify_sessions::started(workbench, &parent.summary.id, id).map_err(|error| result(Err(error)))?;
    }
    Ok((parent.summary.id, ids))
}

/// Runs the judge and answers.
pub async fn run(workbench: Workbench, parent: String, ids: Vec<String>) -> Value {
    result(workbench.judge_attempts(&parent, &ids).await.map(|judged| {
        json!({
            "recommended": judged.attempt,
            "reason": judged.reason,
            "judge": judged.judge,
            "fresh": true,
        })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_names_two_to_sixteen_different_attempts() {
        let ids = |list: Value| parse(Some(&json!({ "session_ids": list }))).ok();
        assert_eq!(ids(json!(["a", "b"])), Some(vec!["a".to_string(), "b".to_string()]));
        assert_eq!(ids(json!(["a"])), None);
        assert_eq!(ids(json!(["a", "a"])), None);
        assert_eq!(ids(json!(["a", ""])), None);
        assert_eq!(ids(json!((0..17).map(|n| n.to_string()).collect::<Vec<_>>())), None);
        assert!(parse(Some(&json!({ "session_ids": ["a", "b"], "extra": 1 }))).is_err());
        assert!(parse(None).is_err());
    }
}
