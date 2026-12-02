//! What a job's script gets: an environment of the job's inputs and nothing else but a PATH and a HOME, and a time
//! limit.

use std::time::Duration;

use super::protocol::{CONTRACT, Job, JobKind};

/// Start, sleep and delete each get 5 minutes.
pub const JOB_LIMIT: Duration = Duration::from_secs(5 * 60);
/// A sleep that saves a snapshot gets 10.
pub const SNAPSHOT_SLEEP_LIMIT: Duration = Duration::from_secs(10 * 60);
/// After SIGTERM, a job gets this long before SIGKILL.
pub const KILL_GRACE: Duration = Duration::from_secs(10);

const DEFAULT_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

/// How long the job may run before the runner sends SIGTERM.
pub fn time_limit(job: &Job) -> Duration {
    if job.job == JobKind::Sleep && job.inputs.snapshot_id.is_some() {
        SNAPSHOT_SLEEP_LIMIT
    } else {
        JOB_LIMIT
    }
}

/// The script's whole environment. `path` and `home` are the runner's own, so the script finds the company's cloud
/// tools and their saved sign-in; either missing falls back to a plain default. An input that does not apply to the
/// job is not set, whatever the message holds (a sleep never sees a bootstrap token).
pub fn job_env(job: &Job, path: Option<&str>, home: Option<&str>) -> Vec<(String, String)> {
    let mut env = vec![
        (
            "PATH".to_string(),
            path.filter(|p| !p.is_empty()).unwrap_or(DEFAULT_PATH).to_string(),
        ),
        (
            "HOME".to_string(),
            home.filter(|h| !h.is_empty()).unwrap_or("/").to_string(),
        ),
        ("NEXUS_CONTRACT".to_string(), CONTRACT.to_string()),
        ("NEXUS_JOB".to_string(), job.job.as_str().to_string()),
        ("NEXUS_JOB_ID".to_string(), job.job_id.clone()),
        ("NEXUS_MACHINE_ID".to_string(), job.machine_id.clone()),
    ];
    let mut set = |name: &str, value: &Option<String>| {
        if let Some(value) = value {
            env.push((name.to_string(), value.clone()));
        }
    };
    let inputs = &job.inputs;
    match job.job {
        JobKind::Start => {
            set("NEXUS_MACHINE_SIZE", &inputs.machine_size);
            set("NEXUS_IMAGE_VERSION", &inputs.image_version);
            set("NEXUS_SNAPSHOT_ID", &inputs.snapshot_id);
            set("NEXUS_BOOTSTRAP_TOKEN", &inputs.bootstrap_token);
            set("NEXUS_URL", &inputs.url);
        }
        JobKind::Sleep => set("NEXUS_SNAPSHOT_ID", &inputs.snapshot_id),
        JobKind::Delete => {}
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::protocol::Inputs;

    fn job(kind: JobKind, inputs: Inputs) -> Job {
        Job {
            job_id: "j1".into(),
            job: kind,
            machine_id: "cm_1".into(),
            attempt: 1,
            deadline: None,
            contract: 1,
            inputs,
        }
    }

    fn full() -> Inputs {
        Inputs {
            machine_size: Some("small".into()),
            image_version: Some("2026.12.1".into()),
            snapshot_id: Some("snap-1".into()),
            bootstrap_token: Some("boot".into()),
            url: Some("https://gw.example".into()),
        }
    }

    fn names(env: &[(String, String)]) -> Vec<&str> {
        env.iter().map(|(name, _)| name.as_str()).collect()
    }

    #[test]
    fn start_gets_every_input_and_only_those() {
        let env = job_env(&job(JobKind::Start, full()), Some("/opt/bin"), Some("/home/run"));
        assert_eq!(
            names(&env),
            [
                "PATH",
                "HOME",
                "NEXUS_CONTRACT",
                "NEXUS_JOB",
                "NEXUS_JOB_ID",
                "NEXUS_MACHINE_ID",
                "NEXUS_MACHINE_SIZE",
                "NEXUS_IMAGE_VERSION",
                "NEXUS_SNAPSHOT_ID",
                "NEXUS_BOOTSTRAP_TOKEN",
                "NEXUS_URL"
            ]
        );
        assert!(env.contains(&("PATH".into(), "/opt/bin".into())));
        assert!(env.contains(&("NEXUS_JOB".into(), "start".into())));
    }

    #[test]
    fn sleep_gets_the_snapshot_but_never_the_bootstrap_token() {
        let env = job_env(&job(JobKind::Sleep, full()), None, None);
        let names = names(&env);
        assert!(names.contains(&"NEXUS_SNAPSHOT_ID"));
        assert!(!names.contains(&"NEXUS_BOOTSTRAP_TOKEN") && !names.contains(&"NEXUS_MACHINE_SIZE"));
    }

    #[test]
    fn delete_gets_the_basics_and_an_unset_input_is_not_set() {
        let env = job_env(&job(JobKind::Delete, full()), None, None);
        assert_eq!(names(&env).len(), 6);
        let start = job_env(&job(JobKind::Start, Inputs::default()), None, None);
        assert!(!names(&start).contains(&"NEXUS_SNAPSHOT_ID"));
    }

    #[test]
    fn path_and_home_fall_back_to_plain_defaults() {
        let env = job_env(&job(JobKind::Delete, Inputs::default()), Some(""), None);
        assert!(env.contains(&("PATH".into(), DEFAULT_PATH.into())));
        assert!(env.contains(&("HOME".into(), "/".into())));
    }

    #[test]
    fn only_a_sleep_that_saves_gets_ten_minutes() {
        assert_eq!(time_limit(&job(JobKind::Start, full())), JOB_LIMIT);
        assert_eq!(time_limit(&job(JobKind::Sleep, full())), SNAPSHOT_SLEEP_LIMIT);
        assert_eq!(time_limit(&job(JobKind::Sleep, Inputs::default())), JOB_LIMIT);
        assert_eq!(time_limit(&job(JobKind::Delete, full())), JOB_LIMIT);
    }
}
