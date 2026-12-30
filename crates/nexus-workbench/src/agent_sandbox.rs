//! The hook an app installs to sandbox agent launches, shared terminals and probes. A probe uses the same folder policy as a session,
//! with every session's secrets folder closed on Linux and macOS. A hook error stops the command.

use std::borrow::Cow;
use std::io;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Instant;

use crate::event::{NoticeKind, SessionAgent};
use crate::own_sandbox;
use crate::process::Spawn;

/// The code of a launch that the agent sandbox stopped, in the `error` event: an app has its own words for it.
pub const UNAVAILABLE: &str = "agent_sandbox_unavailable";

/// Why a hook could not start an agent in the sandbox, for the person. The session's `error` event has [`UNAVAILABLE`].
#[derive(Debug)]
pub struct Unavailable(pub String);

impl std::fmt::Display for Unavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unavailable {}

/// The policy selected for an agent launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Exempt,
    Desktop,
}

/// The sandboxes of one run of an agent's process: the Nexus one, and the agent's own ([`own_sandbox`]).
#[derive(Default)]
pub(crate) struct Run {
    /// The Nexus sandbox's policy for it. None until its launch.
    pub(crate) policy: Option<Policy>,
    /// The agent said that its own sandbox did not start.
    warned: bool,
    /// The session said so.
    said: bool,
}

pub enum Use<'a> {
    Agent(Policy, &'a mut Option<&'static str>),
    Probe(Policy, Instant, ProbeEnd),
    Terminal,
}

/// The sandboxed command, or `None` to start the command as it is.
pub type Wrap = fn(&Spawn, SessionAgent, Option<&str>, Use<'_>) -> io::Result<Option<Spawn>>;

type Classify = fn(SessionAgent) -> Policy;
static HOOK: OnceLock<(Wrap, Classify)> = OnceLock::new();

/// Sets the hook for this process. Only the first call counts.
pub fn install(wrap: Wrap, classify: Classify) {
    if HOOK.set((wrap, classify)).is_ok() {
        nexus_local_agents::probe::install(wrap_probe_command);
    }
}

pub(crate) fn installed() -> bool {
    HOOK.get().is_some()
}

pub(crate) fn policy(agent: SessionAgent) -> Policy {
    HOOK.get().map_or(Policy::Exempt, |(_, classify)| classify(agent))
}

#[cfg(any(unix, test))]
pub(crate) fn wrapped<'a>(spawn: &'a Spawn, agent: SessionAgent, thread: Option<&str>) -> io::Result<Cow<'a, Spawn>> {
    wrap_launch(spawn, agent, thread, policy(agent), &mut None)
}

fn wrap_launch<'a>(
    spawn: &'a Spawn,
    agent: SessionAgent,
    thread: Option<&str>,
    policy: Policy,
    notice: &mut Option<&'static str>,
) -> io::Result<Cow<'a, Spawn>> {
    Ok(wrap(spawn, agent, thread, Use::Agent(policy, notice))?.map_or(Cow::Borrowed(spawn), Cow::Owned))
}

pub(crate) async fn prepare_launch<'a>(
    spawn: &'a Spawn,
    agent: SessionAgent,
    thread: &str,
    policy: Policy,
) -> io::Result<(Cow<'a, Spawn>, Option<&'static str>)> {
    if cfg!(target_os = "macos") && agent == SessionAgent::Claude && policy == Policy::Desktop {
        let spawn = spawn.clone();
        let thread = thread.to_owned();
        let (start, notice) = nexus_task::spawn_blocking(move || {
            let mut notice = None;
            let start = wrap_launch(&spawn, agent, Some(&thread), policy, &mut notice)?;
            Ok::<_, io::Error>((start.into_owned(), notice))
        })
        .await
        .map_err(io::Error::other)??;
        return Ok((Cow::Owned(start), notice));
    }
    let mut notice = None;
    let start = wrap_launch(spawn, agent, Some(thread), policy, &mut notice)?;
    Ok((start, notice))
}

pub(crate) fn shared_terminal_available(platform: &str, policy: Policy) -> bool {
    platform != "windows" || policy != Policy::Desktop
}

pub(crate) fn terminal(spawn: &Spawn, agent: SessionAgent, thread: &str) -> io::Result<Option<Spawn>> {
    wrap(spawn, agent, Some(thread), Use::Terminal)
}

fn wrap(spawn: &Spawn, agent: SessionAgent, thread: Option<&str>, purpose: Use<'_>) -> io::Result<Option<Spawn>> {
    HOOK.get()
        .map_or(Ok(None), |(wrap, _)| wrap(spawn, agent, thread, purpose))
}

pub(crate) fn allow_nexus(policy: Policy, target: SessionAgent) -> Result<(), crate::linked::OrchError> {
    if policy == Policy::Desktop && target == SessionAgent::Nexus {
        return Err(crate::linked::OrchError::new(
            crate::linked::OrchCode::Sandboxed,
            "Nexus agents are not available from this session while the agent sandbox is on. Use another agent, or ask the person to act in the Nexus session.",
        ));
    }
    Ok(())
}

impl crate::Workbench {
    pub(crate) fn record_claude_sandbox_notice(&self, thread: &str, text: &str) -> crate::Result<()> {
        if !self.store().has_claude_sandbox_notice(thread)? {
            self.append(thread, NoticeKind::ClaudeSandboxDisabled.notice(text))?;
        }
        Ok(())
    }

    /// The agent said that its own sandbox did not start.
    pub(crate) fn own_sandbox_off(&self, thread: &str, live: &crate::Live) {
        live.state().sandbox.warned = true;
        self.check_own_sandbox(thread, live, None);
    }

    /// Says in the session that the agent's own sandbox is off, if it is. Claude Code tells it by itself. For Codex,
    /// Nexus tries at its start, and again when the person leaves the mode without a sandbox (`mode`, the new one).
    pub(crate) fn check_own_sandbox(
        &self,
        thread: &str,
        live: &crate::Live,
        mode: Option<crate::event::PermissionMode>,
    ) {
        let agent = live.agent;
        let asks_for_one = match agent {
            SessionAgent::Claude => live.state().sandbox.warned,
            SessionAgent::Codex => {
                let mode = mode.or_else(|| Some(self.record(thread).ok()?.summary.permission_mode));
                mode.is_some_and(|mode| mode != crate::event::PermissionMode::BypassPermissions)
            }
            _ => false,
        };
        if !asks_for_one {
            return;
        }
        let protected = live.state().sandbox.policy == Some(Policy::Desktop);
        let (workbench, thread) = (self.clone(), thread.to_owned());
        // It starts a process or two: neither the launch nor the agent's next line waits for them.
        nexus_task::spawn_blocking(move || {
            let host = &workbench.inner.host;
            let starts = host.own_sandbox_starts(protected);
            let Some(live) = workbench.live(&thread) else {
                return;
            };
            {
                let heard = &mut live.state().sandbox;
                // Codex's warning counts only where Nexus could not try. Claude Code warns again only after a change.
                let off = agent == SessionAgent::Claude || starts.map_or(heard.warned, |starts| !starts);
                if !off || (heard.said && agent != SessionAgent::Claude) {
                    return;
                }
                heard.said = true;
            }
            let why = own_sandbox::why(protected, starts, own_sandbox::missing(agent, &host.tool_path()));
            if let Err(error) = workbench.append(
                &thread,
                crate::event::WbEvent::notice(own_sandbox::notice(agent, protected, &why)),
            ) {
                eprintln!("nexus-workbench: saying that an agent's own sandbox is off: {error}");
            }
        });
    }

    pub(crate) fn allow_nexus(
        &self,
        caller: &crate::store::ThreadRecord,
        target: SessionAgent,
    ) -> Result<(), crate::linked::OrchError> {
        allow_nexus(self.sandbox_policy(&caller.summary.id, caller.summary.agent), target)
    }

    pub(crate) fn sandbox_policy(&self, thread: &str, agent: SessionAgent) -> Policy {
        let Some((_, classify)) = HOOK.get() else {
            return Policy::Exempt;
        };
        self.live(thread)
            .and_then(|live| live.state().sandbox.policy)
            .unwrap_or_else(|| classify(agent))
    }
}

pub use crate::own_sandbox::system_fix;
pub use nexus_local_agents::probe::{Child as ProbeChild, End as ProbeEnd, remaining as probe_remaining};

/// Give Desktop probes jobs even when the sandbox switch is off.
#[cfg(windows)]
pub fn install_windows_probe_jobs() {
    struct Job(nexus_process_tree::Job);

    impl nexus_local_agents::probe::WindowsJob for Job {
        fn allow_survivors(&self) -> io::Result<()> {
            self.0.allow_survivors()
        }

        fn end(&self) -> io::Result<()> {
            self.0.end()
        }
    }

    nexus_local_agents::probe::install_windows_job(nexus_process_tree::Job::suspend, |pid| {
        Ok(Box::new(Job(nexus_process_tree::Job::attach_suspended(pid)?)))
    });
}

pub(crate) fn wrap_probe(
    spawn: &Spawn,
    agent: SessionAgent,
    policy: Policy,
    deadline: Instant,
    end: ProbeEnd,
) -> io::Result<Option<Spawn>> {
    wrap(spawn, agent, None, Use::Probe(policy, deadline, end))
}

/// Prepares an account command before the caller decides how to handle process errors.
pub async fn prepare_probe(
    spawn: &Spawn,
    agent: SessionAgent,
    deadline: Instant,
    end: ProbeEnd,
) -> io::Result<Cow<'_, Spawn>> {
    if !installed() {
        return Ok(Cow::Borrowed(spawn));
    }
    let spawn = spawn.clone();
    nexus_local_agents::probe::prepare_async(deadline, move || {
        wrap_probe(&spawn, agent, policy(agent), deadline, end).map(|protected| protected.unwrap_or(spawn))
    })
    .await
    .map(Cow::Owned)
}

/// Starts an agent check or account command with piped input and output.
pub async fn spawn_probe(
    spawn: &Spawn,
    agent: SessionAgent,
    deadline: Instant,
    end: ProbeEnd,
) -> io::Result<ProbeChild> {
    let prepared = prepare_probe(spawn, agent, deadline, end).await?;
    spawn_prepared_probe(&prepared, deadline, end)
}

pub fn spawn_prepared_probe(spawn: &Spawn, deadline: Instant, end: ProbeEnd) -> io::Result<ProbeChild> {
    let command = crate::process::prepare(spawn)?;
    nexus_local_agents::probe::spawn(&mut command.into(), deadline, end)
}

/// `Ok(None)` keeps the original command when the host's sandbox policy permits it.
fn wrap_probe_command(
    agent: nexus_agents::Agent,
    command: &Command,
    inherit_env: bool,
    deadline: Instant,
    end: ProbeEnd,
) -> io::Result<Option<Command>> {
    let mut environment = std::collections::HashMap::new();
    let entries = inherit_env
        .then(std::env::vars_os)
        .into_iter()
        .flatten()
        .map(|(key, value)| (key, Some(value)))
        .chain(
            command
                .get_envs()
                .map(|(key, value)| (key.to_owned(), value.map(ToOwned::to_owned))),
        );
    for (key, value) in entries {
        let key = as_text(&key, || "an environment variable name".into())?;
        if cfg!(windows) {
            environment.retain(|name: &String, _| !name.eq_ignore_ascii_case(&key));
        }
        if let Some(value) = value {
            environment.insert(key.clone(), as_text(&value, || format!("the value of {key}"))?);
        } else {
            environment.remove(&key);
        }
    }
    let spawn = Spawn {
        program: command.get_program().into(),
        args: command
            .get_args()
            .enumerate()
            .map(|(index, arg)| as_text(arg, || format!("argument {}", index + 1)))
            .collect::<io::Result<_>>()?,
        cwd: command.get_current_dir().map_or_else(
            || {
                std::env::current_dir().map_err(|error| {
                    io::Error::new(
                        error.kind(),
                        "Nexus could not find the current folder. Open the project folder again and retry.",
                    )
                })
            },
            |cwd| Ok(cwd.into()),
        )?,
        env: environment,
    };
    let agent = SessionAgent::try_from(agent).map_err(|agent| {
        io::Error::other(format!(
            "This Nexus build does not support {}.",
            agent.entry().identity.name
        ))
    })?;
    let Some(protected) = wrap_probe(&spawn, agent, policy(agent), deadline, end)? else {
        return Ok(None);
    };
    let mut command = crate::process::command(&protected.program);
    command
        .args(protected.args)
        .current_dir(protected.cwd)
        .env_clear()
        .envs(protected.env);
    Ok(Some(command))
}

fn as_text(value: &std::ffi::OsStr, item: impl FnOnce() -> String) -> io::Result<String> {
    value.to_str().map(str::to_owned).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "Nexus cannot pass {} to the sandbox. Use a value encoded as UTF-8.",
                item()
            ),
        )
    })
}

#[cfg(test)]
mod routes_tests;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const SESSION_PROGRAM: &str = "agent-sandbox-hook-test";
    #[cfg(unix)]
    const PROBE_PROGRAM: &str = "agent-sandbox-probe-test";
    #[cfg(unix)]
    const INFO_FOLDER: &str = "agent-sandbox-info-test";

    #[cfg(unix)]
    const CLOUD_MARKER: &str = "NEXUS_TEST_CLOUD_APPROVAL_STARTED";

    /// Tests run at the same time, so each waits until the first has set the launch hook and the probe hook.
    pub(crate) fn install_fixture() {
        static INSTALLED: std::sync::Once = std::sync::Once::new();
        INSTALLED.call_once(|| {
            install(
                |spawn, agent, thread, _| match spawn.program.file_name().and_then(|name| name.to_str()) {
                    #[cfg(all(unix, feature = "muse"))]
                    Some("unwrapped-muse-fixture") => crate::muse::launch_tests::sandbox_fixture(spawn, agent, thread),
                    Some(SESSION_PROGRAM) => {
                        assert_eq!(agent, SessionAgent::Claude);
                        if thread == Some("blocked-session") {
                            return Err(io::Error::other("cannot prepare sandbox"));
                        }
                        let mut spawn = spawn.clone();
                        spawn.args.push(thread.expect("session id").to_string());
                        Ok(Some(spawn))
                    }
                    #[cfg(unix)]
                    Some(PROBE_PROGRAM) => {
                        assert_eq!(thread, None, "a probe must leave all session secrets closed");
                        if spawn.env.contains_key("BLOCK_PROBE") {
                            return Err(io::Error::other("cannot prepare sandbox"));
                        }
                        assert_eq!(agent, SessionAgent::Claude);
                        let mut spawn = spawn.clone();
                        spawn.env.insert("SANDBOXED".into(), "1".into());
                        Ok(Some(spawn))
                    }
                    #[cfg(unix)]
                    _ if spawn
                        .program
                        .parent()
                        .is_some_and(|folder| folder.ends_with(INFO_FOLDER)) =>
                    {
                        if spawn.program.with_extension("blocked").exists() {
                            return Err(io::Error::other("cannot prepare sandbox"));
                        }
                        let mut spawn = spawn.clone();
                        spawn.env.insert("SANDBOXED".into(), "1".into());
                        Ok(Some(spawn))
                    }
                    #[cfg(unix)]
                    _ if spawn.env.contains_key(CLOUD_MARKER) => Err(io::Error::other("cannot prepare sandbox")),
                    _ => Ok(None),
                },
                |_| Policy::Exempt,
            );
        });
    }

    #[test]
    fn the_agent_hook_receives_the_session_id_and_can_stop_the_launch() {
        install_fixture();
        let spawn = Spawn {
            program: SESSION_PROGRAM.into(),
            args: Vec::new(),
            env: Default::default(),
            cwd: std::env::temp_dir(),
        };
        let wrapped_spawn = wrapped(&spawn, SessionAgent::Claude, Some("session-id")).expect("wrapped spawn");
        assert_eq!(wrapped_spawn.args, ["session-id"]);
        let error = wrapped(&spawn, SessionAgent::Claude, Some("blocked-session")).expect_err("blocked launch");
        assert_eq!(error.to_string(), "cannot prepare sandbox");
    }

    #[cfg(unix)]
    #[test]
    fn cloud_approval_refuses_to_start_without_its_sandbox() {
        use crate::cloud_approval::{self, End, Event, Request};
        use futures::StreamExt;

        if let Some(marker) = std::env::var_os(CLOUD_MARKER) {
            std::fs::write(marker, "started").expect("record that the fixture started");
            return;
        }
        install_fixture();
        let folder = tempfile::tempdir().expect("temporary folder");
        let marker = folder.path().join("started");
        let (approval, events) = cloud_approval::start(Request {
            program: std::env::current_exe().expect("test executable"),
            program_args: vec![
                "--exact".into(),
                "agent_sandbox::tests::cloud_approval_refuses_to_start_without_its_sandbox".into(),
            ],
            env: [(CLOUD_MARKER.into(), marker.to_string_lossy().into_owned())].into(),
            cwd: folder.path().into(),
            deadline: std::time::Duration::from_secs(5),
        });
        let got: Vec<Event> = futures::executor::block_on(events.collect());
        drop(approval);
        assert_eq!(
            got,
            vec![Event::Ended(End::NotStarted("cannot prepare sandbox".into()))]
        );
        assert!(!marker.exists(), "approval ran outside the sandbox");
    }

    #[cfg(unix)]
    fn probe_fixture() -> (tempfile::TempDir, std::path::PathBuf) {
        install_fixture();
        let folder = tempfile::tempdir().expect("temporary project");
        let program = folder.path().join(PROBE_PROGRAM);
        crate::process::write_fake_script(
            &program,
            r#"#!/bin/sh
printf 'started' > "$0.started"
test "$SANDBOXED" = 1 && test "$FIXTURE_PROFILE" = own || exit 1
if [ "$1" = --version ]; then
    printf '9.9.9\n'
else
    printf '{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"max"}\n'
fi
"#,
        );
        (folder, program)
    }

    #[cfg(unix)]
    #[test]
    fn discovery_reads_version_and_login_from_the_sandbox() {
        let (folder, program) = probe_fixture();
        let env = [("FIXTURE_PROFILE".into(), "own".into())].into();
        let found = nexus_local_agents::local_with(nexus_agents::Agent::Claude, Some(&program), &env, folder.path());
        assert_eq!(found.version.as_deref(), Some("9.9.9"));
        assert_eq!(found.login, Some(nexus_local_agents::Login::Plan));
    }

    #[cfg(unix)]
    #[test]
    fn agent_info_checks_the_version_in_the_sandbox_and_retries_after_its_error() {
        install_fixture();
        let root = tempfile::tempdir().expect("temporary home");
        let folder = root.path().join(INFO_FOLDER);
        std::fs::create_dir(&folder).expect("agent folder");
        let program = folder.join("claude");
        crate::process::write_fake_script(
            &program,
            "#!/bin/sh\nprintf started > \"$0.started\"\ntest \"$SANDBOXED\" = 1 && printf '9.9.9\\n'\n",
        );
        let env = [
            ("HOME".into(), root.path().display().to_string()),
            ("PATH".into(), folder.display().to_string()),
        ]
        .into();
        let info = || crate::agent_launch::agent_info(SessionAgent::Claude, &env, root.path());

        let blocked = program.with_extension("blocked");
        std::fs::write(&blocked, "").expect("block the sandbox");
        let refused = info();
        assert_eq!(refused.path.as_deref(), program.to_str());
        assert_eq!(refused.version, None);
        assert_eq!(refused.problem.as_deref(), Some("cannot prepare sandbox"));
        assert!(!program.with_extension("started").exists());

        std::fs::remove_file(&blocked).expect("restore the sandbox");
        let found = info();
        assert_eq!(found.version.as_deref(), Some("9.9.9"));
        assert_eq!(found.problem, None);
    }

    #[cfg(unix)]
    #[test]
    fn login_check_reports_sandbox_failure_without_starting_the_agent() {
        let (folder, program) = probe_fixture();
        let env = [("BLOCK_PROBE".into(), "1".into())].into();
        let error = nexus_local_agents::check_login(nexus_agents::Agent::Claude, &program, &env, folder.path())
            .expect_err("sandbox preparation failed");
        assert_eq!(error, "cannot prepare sandbox");
        assert!(!program.with_extension("started").exists());
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn a_sandbox_error_stops_version_model_skill_and_capability_probes() {
        let (folder, program) = probe_fixture();
        let env = [("BLOCK_PROBE".into(), "1".into())].into();
        let claude = nexus_agents::Agent::Claude;
        let found = nexus_local_agents::local_with(claude, Some(&program), &env, folder.path());
        assert_eq!(found.problem.as_deref(), Some("cannot prepare sandbox"));
        let models = nexus_local_agents::agents::local(claude)
            .models(&program, "", None, Some(&env))
            .await;
        assert_eq!(
            models.expect_err("model probe blocked").to_string(),
            "cannot prepare sandbox"
        );
        let spec = Spawn {
            program: program.clone(),
            args: Vec::new(),
            env,
            cwd: folder.path().into(),
        };
        let skills = crate::code_skills::probe(crate::harness::SkillProbe::Claude, spec.clone()).await;
        assert!(
            skills
                .expect_err("skills probe blocked")
                .contains("cannot prepare sandbox")
        );
        let capability = crate::harness::acp_http::check_http(SessionAgent::Antigravity, &spec).await;
        assert_eq!(capability.err().as_deref(), Some("cannot prepare sandbox"));
        assert!(!program.with_extension("started").exists());
    }
    #[cfg(all(unix, feature = "grok"))]
    #[test]
    fn grok_inspection_distinguishes_sandbox_errors_from_unavailable_readings() {
        use nexus_local_agents::grok::{CheckError, check_subscription_within};
        let (folder, program) = probe_fixture();
        let env = [("BLOCK_PROBE".into(), "1".into())].into();
        let deadline = std::time::Duration::from_secs(1);
        let sandbox = check_subscription_within(&program, folder.path(), &env, deadline);
        assert!(matches!(sandbox, Err(CheckError::Sandbox(error)) if error.to_string() == "cannot prepare sandbox"));
        let unavailable = check_subscription_within(&folder.path().join("missing"), folder.path(), &env, deadline);
        assert!(matches!(unavailable, Err(CheckError::Unverified(_))));
        assert!(!program.with_extension("started").exists());
    }
}
