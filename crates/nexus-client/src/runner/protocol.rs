//! The messages between the machine runner and Gateway: JSON text frames on one WebSocket, each an object with a
//! `type`. Field names are camelCase.
//!
//! Gateway sends `job`. The runner sends `hello` once per connection, then `accepted`, `log` and `done` for each job.
//! Within contract version 1 a change only adds optional fields or new message types, so every reader ignores
//! fields and types it does not know ([`FromGateway::Unknown`]).

use std::fmt;

use serde::{Deserialize, Serialize};

/// The contract version: `NEXUS_CONTRACT` in the script's environment and `contract` in the messages.
pub const CONTRACT: u32 = 1;

/// The path of the runner's WebSocket on Gateway. The token goes in `Authorization: Bearer`, never in the path.
pub const CONNECT_PATH: &str = "/v1/cloud/runners/connect";

/// Exit code: the job asks for a retry later (`EX_TEMPFAIL`): out of capacity, quota or rate limit. A timeout counts as it.
pub const EXIT_TRY_LATER: i32 = 75;
/// Exit code: the script does not understand the job (an unknown job, or a missing input).
pub const EXIT_UNSUPPORTED: i32 = 64;

/// How much of a job's output Gateway gets: the last 64 KB.
pub const LOG_TAIL_BYTES: usize = 64 * 1024;

/// `rejected.reason`: every slot is busy. Gateway gives the job to another runner at once.
pub const REJECT_AT_CAPACITY: &str = "at_capacity";

/// What replaces the bootstrap token in anything sent or logged.
pub const REDACTED: &str = "[redacted]";

/// What a job does to a machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobKind {
    Start,
    Sleep,
    Delete,
}

impl JobKind {
    /// The value of `NEXUS_JOB`.
    pub fn as_str(self) -> &'static str {
        match self {
            JobKind::Start => "start",
            JobKind::Sleep => "sleep",
            JobKind::Delete => "delete",
        }
    }
}

/// The inputs of a job, as the script reads them in its environment. Each applies to some jobs only.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inputs {
    /// start: one of Nexus Cloud's size names (`NEXUS_MACHINE_SIZE`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_size: Option<String>,
    /// start: the Nexus image release to boot (`NEXUS_IMAGE_VERSION`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_version: Option<String>,
    /// start and sleep: a saved copy to start from, or to save to (`NEXUS_SNAPSHOT_ID`). Mostly unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<String>,
    /// start: the short-lived, single-use token for the machine (`NEXUS_BOOTSTRAP_TOKEN`). A secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bootstrap_token: Option<String>,
    /// start: Gateway's address for the machine (`NEXUS_URL`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl fmt::Debug for Inputs {
    /// Never prints the bootstrap token.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Inputs")
            .field("machine_size", &self.machine_size)
            .field("image_version", &self.image_version)
            .field("snapshot_id", &self.snapshot_id)
            .field("bootstrap_token", &self.bootstrap_token.as_ref().map(|_| REDACTED))
            .field("url", &self.url)
            .finish()
    }
}

/// A job: run the dispatch script once with these inputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    /// Unique per job. The same job can arrive twice with the same id (`NEXUS_JOB_ID`).
    pub job_id: String,
    pub job: JobKind,
    /// Gateway's id for the machine (`NEXUS_MACHINE_ID`).
    pub machine_id: String,
    /// 1 the first time; raised each time Gateway sends the job again.
    #[serde(default = "first_attempt")]
    pub attempt: u32,
    /// When Gateway stops waiting for the job (RFC 3339). The runner enforces its own limits ([`crate::runner::env::time_limit`]);
    /// this is for the logs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<String>,
    /// The contract this job follows. Missing: 1.
    #[serde(default = "contract")]
    pub contract: u32,
    #[serde(default)]
    pub inputs: Inputs,
}

fn first_attempt() -> u32 {
    1
}

fn contract() -> u32 {
    CONTRACT
}

/// What Gateway sends. One job per message: the size gap to `Unknown` costs nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum FromGateway {
    Job(Job),
    /// Any other message: a newer Gateway's, ignored.
    #[serde(other)]
    Unknown,
}

/// A job the runner is running now, listed in `hello` so Gateway does not send it again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub job_id: String,
    pub attempt: u32,
}

/// Which stream a log line came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stream {
    Stdout,
    Stderr,
}

/// The script's `nexus-result` line. Every field is optional; unknown fields are dropped.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobResult {
    /// The cloud's own id for the machine (for example `i-0abc…`).
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// `out_of_capacity`, `quota_exceeded`, `rate_limited`, `image_not_found`, `invalid_size` or `permission_denied`.
    /// Kept as text: a later contract adds codes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// One sentence for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// After a sleep: `kept` or `lost`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<String>,
}

/// What the runner sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum FromRunner {
    /// First on every connection.
    #[serde(rename_all = "camelCase")]
    Hello {
        contract: u32,
        /// The runner's release, for Gateway to refuse one that is too old.
        version: String,
        name: String,
        concurrency: u32,
        /// The jobs still running here, after a reconnect.
        running: Vec<Running>,
    },
    /// The runner took the job. Sent within 10 seconds, or Gateway gives the job to another runner.
    #[serde(rename_all = "camelCase")]
    Accepted { job_id: String, attempt: u32 },
    /// The runner did not take the job and did not run it. Gateway sends it to another runner.
    #[serde(rename_all = "camelCase")]
    Rejected {
        job_id: String,
        attempt: u32,
        /// Why: [`REJECT_AT_CAPACITY`]. Kept as text: a later contract adds reasons.
        reason: String,
    },
    /// One line of the script's output, with the bootstrap token removed. At most [`LOG_TAIL_BYTES`] per job; `done` has the tail.
    #[serde(rename_all = "camelCase")]
    Log {
        job_id: String,
        attempt: u32,
        stream: Stream,
        line: String,
    },
    /// The script is over (or was killed).
    #[serde(rename_all = "camelCase")]
    Done {
        job_id: String,
        attempt: u32,
        /// The script's exit code; 75 after a timeout; 128 plus the signal when a signal ended it.
        exit_code: i32,
        /// The job hit its time limit and was killed.
        timed_out: bool,
        /// The `nexus-result` line, if the script printed one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<JobResult>,
        /// The last 64 KB of output, with the bootstrap token removed.
        log: String,
        /// The output was longer than `log`.
        log_truncated: bool,
    },
}

/// What Gateway does with a finished job (by exit code).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Retry later; the session shows "waiting for capacity".
    TryLater,
    /// The script is out of date.
    Unsupported,
    Failed,
}

impl Outcome {
    pub fn of(exit_code: i32) -> Outcome {
        match exit_code {
            0 => Outcome::Done,
            EXIT_TRY_LATER => Outcome::TryLater,
            EXIT_UNSUPPORTED => Outcome::Unsupported,
            _ => Outcome::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_job_reads_with_defaults_and_unknown_fields() {
        let message: FromGateway = serde_json::from_value(json!({
            "type": "job", "jobId": "j1", "job": "start", "machineId": "cm_1",
            "inputs": { "machineSize": "small", "bootstrapToken": "t0k", "later": 1 },
            "later": true
        }))
        .expect("ok");
        let FromGateway::Job(job) = message else {
            panic!("not a job")
        };
        assert_eq!((job.attempt, job.contract, job.job), (1, CONTRACT, JobKind::Start));
        assert_eq!(job.inputs.machine_size.as_deref(), Some("small"));
        assert_eq!(job.inputs.snapshot_id, None);
    }

    #[test]
    fn a_message_of_a_later_type_is_unknown() {
        let message: FromGateway = serde_json::from_value(json!({ "type": "cancel", "jobId": "j1" })).expect("ok");
        assert_eq!(message, FromGateway::Unknown);
    }

    #[test]
    fn the_runner_messages_have_these_shapes() {
        let done = FromRunner::Done {
            job_id: "j1".into(),
            attempt: 2,
            exit_code: 75,
            timed_out: true,
            result: Some(JobResult {
                reference: Some("i-0abc".into()),
                ..JobResult::default()
            }),
            log: "x".into(),
            log_truncated: false,
        };
        assert_eq!(
            serde_json::to_value(&done).expect("ok"),
            json!({ "type": "done", "jobId": "j1", "attempt": 2, "exitCode": 75, "timedOut": true,
                    "result": { "ref": "i-0abc" }, "log": "x", "logTruncated": false })
        );
        let hello = FromRunner::Hello {
            contract: 1,
            version: "1.2.3".into(),
            name: "box".into(),
            concurrency: 8,
            running: vec![Running {
                job_id: "j9".into(),
                attempt: 1,
            }],
        };
        assert_eq!(
            serde_json::to_value(&hello).expect("ok"),
            json!({ "type": "hello", "contract": 1, "version": "1.2.3", "name": "box", "concurrency": 8,
                    "running": [{ "jobId": "j9", "attempt": 1 }] })
        );
    }

    #[test]
    fn a_rejection_has_this_shape() {
        let rejected = FromRunner::Rejected {
            job_id: "j1".into(),
            attempt: 1,
            reason: REJECT_AT_CAPACITY.into(),
        };
        assert_eq!(
            serde_json::to_value(&rejected).expect("json"),
            json!({ "type": "rejected", "jobId": "j1", "attempt": 1, "reason": "at_capacity" })
        );
    }

    #[test]
    fn debug_never_shows_the_bootstrap_token() {
        let inputs = Inputs {
            bootstrap_token: Some("super-secret".into()),
            ..Inputs::default()
        };
        assert!(!format!("{inputs:?}").contains("super-secret"));
    }

    #[test]
    fn exit_codes_map_to_outcomes() {
        assert_eq!(Outcome::of(0), Outcome::Done);
        assert_eq!(Outcome::of(75), Outcome::TryLater);
        assert_eq!(Outcome::of(64), Outcome::Unsupported);
        assert_eq!(Outcome::of(1), Outcome::Failed);
        assert_eq!(Outcome::of(137), Outcome::Failed);
    }
}
