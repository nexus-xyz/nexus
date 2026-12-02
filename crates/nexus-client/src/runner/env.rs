//! What a job's script gets: the runner's own environment without its token, plus the job's inputs, and a time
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

/// The runner's own token: the script never sees it.
pub const RUNNER_TOKEN_VAR: &str = "NEXUS_RUNNER_TOKEN";

/// The job's inputs. A script gets these from the job, never from the runner's own environment.
const JOB_VARS: &[&str] = &[
    "NEXUS_CONTRACT",
    "NEXUS_JOB",
    "NEXUS_JOB_ID",
    "NEXUS_MACHINE_ID",
    "NEXUS_MACHINE_SIZE",
    "NEXUS_IMAGE_VERSION",
    "NEXUS_SNAPSHOT_ID",
    "NEXUS_BOOTSTRAP_TOKEN",
    "NEXUS_URL",
];

/// How long the job may run before the runner sends SIGTERM.
pub fn time_limit(job: &Job) -> Duration {
    if job.job == JobKind::Sleep && job.inputs.snapshot_id.is_some() {
        SNAPSHOT_SLEEP_LIMIT
    } else {
        JOB_LIMIT
    }
}

/// The script's environment: the runner's own (so `AWS_PROFILE`, `GOOGLE_APPLICATION_CREDENTIALS` and the like just
/// work, as on a CI runner), without `NEXUS_RUNNER_TOKEN`, plus the job's inputs, which win over a same-named
/// inherited value. An input that does not apply to the job is not set, and an inherited value of its name is dropped
/// too (a sleep never sees a bootstrap token). Without a `PATH` or `HOME` the script gets a plain default.
pub fn job_env(job: &Job, inherited: impl IntoIterator<Item = (String, String)>) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = inherited
        .into_iter()
        .filter(|(name, _)| name != RUNNER_TOKEN_VAR && !JOB_VARS.contains(&name.as_str()))
        .collect();
    for (name, default) in [("PATH", DEFAULT_PATH), ("HOME", "/")] {
        match env.iter_mut().find(|(have, _)| have == name) {
            Some((_, value)) if value.is_empty() => *value = default.to_string(),
            Some(_) => {}
            None => env.push((name.to_string(), default.to_string())),
        }
    }
    env.extend([
        ("NEXUS_CONTRACT".to_string(), CONTRACT.to_string()),
        ("NEXUS_JOB".to_string(), job.job.as_str().to_string()),
        ("NEXUS_JOB_ID".to_string(), job.job_id.clone()),
        ("NEXUS_MACHINE_ID".to_string(), job.machine_id.clone()),
    ]);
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

    fn inherited() -> Vec<(String, String)> {
        [
            ("PATH", "/opt/bin"),
            ("HOME", "/home/run"),
            ("AWS_PROFILE", "prod"),
            ("NEXUS_RUNNER_TOKEN", "nxr_secret"),
            ("NEXUS_JOB", "stale"),
            ("NEXUS_SNAPSHOT_ID", "stale-snap"),
            ("NEXUS_BOOTSTRAP_TOKEN", "stale-token"),
        ]
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .to_vec()
    }

    fn get<'a>(env: &'a [(String, String)], name: &str) -> Option<&'a str> {
        env.iter()
            .find(|(have, _)| have == name)
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn the_script_inherits_the_runners_environment_without_the_runner_token() {
        let env = job_env(&job(JobKind::Start, full()), inherited());
        assert_eq!(get(&env, "AWS_PROFILE"), Some("prod"));
        assert_eq!(get(&env, "PATH"), Some("/opt/bin"));
        assert_eq!(get(&env, "HOME"), Some("/home/run"));
        assert_eq!(get(&env, "NEXUS_RUNNER_TOKEN"), None);
    }

    #[test]
    fn the_jobs_inputs_override_inherited_values_of_the_same_name() {
        let env = job_env(&job(JobKind::Start, full()), inherited());
        assert_eq!(get(&env, "NEXUS_JOB"), Some("start"));
        assert_eq!(get(&env, "NEXUS_SNAPSHOT_ID"), Some("snap-1"));
        assert_eq!(get(&env, "NEXUS_BOOTSTRAP_TOKEN"), Some("boot"));
        assert_eq!(get(&env, "NEXUS_MACHINE_SIZE"), Some("small"));
        assert_eq!(get(&env, "NEXUS_URL"), Some("https://gw.example"));
        assert_eq!(env.iter().filter(|(name, _)| name == "NEXUS_JOB").count(), 1);
    }

    #[test]
    fn an_input_that_does_not_apply_is_not_set_even_when_inherited() {
        let sleep = job_env(&job(JobKind::Sleep, full()), inherited());
        assert_eq!(get(&sleep, "NEXUS_SNAPSHOT_ID"), Some("snap-1"));
        assert_eq!(get(&sleep, "NEXUS_BOOTSTRAP_TOKEN"), None);
        assert_eq!(get(&sleep, "NEXUS_MACHINE_SIZE"), None);
        let delete = job_env(&job(JobKind::Delete, full()), inherited());
        assert_eq!(get(&delete, "NEXUS_SNAPSHOT_ID"), None);
        let start = job_env(&job(JobKind::Start, Inputs::default()), inherited());
        assert_eq!(get(&start, "NEXUS_SNAPSHOT_ID"), None);
        assert_eq!(get(&start, "NEXUS_BOOTSTRAP_TOKEN"), None);
    }

    #[test]
    fn path_and_home_fall_back_to_plain_defaults() {
        let env = job_env(
            &job(JobKind::Delete, Inputs::default()),
            [("PATH".to_string(), String::new())],
        );
        assert_eq!(get(&env, "PATH"), Some(DEFAULT_PATH));
        assert_eq!(get(&env, "HOME"), Some("/"));
    }

    #[test]
    fn only_a_sleep_that_saves_gets_ten_minutes() {
        assert_eq!(time_limit(&job(JobKind::Start, full())), JOB_LIMIT);
        assert_eq!(time_limit(&job(JobKind::Sleep, full())), SNAPSHOT_SLEEP_LIMIT);
        assert_eq!(time_limit(&job(JobKind::Sleep, Inputs::default())), JOB_LIMIT);
        assert_eq!(time_limit(&job(JobKind::Delete, full())), JOB_LIMIT);
    }
}
