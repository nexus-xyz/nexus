//! The hook an app installs to sandbox agent launches and probes. A probe uses the same folder policy as a session,
//! with every session's secrets folder closed. A hook error stops the command.

use std::borrow::Cow;
use std::io;
use std::process::Command;
use std::sync::OnceLock;

use crate::event::SessionAgent;
use crate::process::Spawn;

/// The sandboxed command for an agent and session, or `None` to start the command as it is.
pub type Wrap = fn(&Spawn, SessionAgent, Option<&str>) -> io::Result<Option<Spawn>>;

static WRAP: OnceLock<Wrap> = OnceLock::new();

/// Sets the hook for this process. Only the first call counts.
pub fn install(wrap: Wrap) {
    if WRAP.set(wrap).is_ok() {
        nexus_local_agents::probe::install(wrap_probe_command);
    }
}

/// The command that starts `spawn` for `agent`: the hook's, or `spawn` itself.
pub(crate) fn wrapped<'a>(spawn: &'a Spawn, agent: SessionAgent, thread: Option<&str>) -> io::Result<Cow<'a, Spawn>> {
    let Some(wrap) = WRAP.get() else {
        return Ok(Cow::Borrowed(spawn));
    };
    Ok(wrap(spawn, agent, thread)?.map_or(Cow::Borrowed(spawn), Cow::Owned))
}

/// Starts a short-lived agent probe with piped input and output.
pub(crate) fn spawn_probe(spawn: &Spawn, agent: SessionAgent) -> io::Result<tokio::process::Child> {
    crate::process::spawn(wrapped(spawn, agent, None)?.as_ref())
}

fn wrap_probe_command(agent: nexus_agents::Agent, command: &Command, inherit_env: bool) -> io::Result<Option<Command>> {
    let mut env = if inherit_env {
        std::env::vars_os()
            .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
            .collect()
    } else {
        std::collections::HashMap::new()
    };
    for (key, value) in command.get_envs() {
        let key = as_text(key)?;
        if cfg!(windows) {
            env.retain(|name, _| !name.eq_ignore_ascii_case(&key));
        }
        if let Some(value) = value {
            env.insert(key, as_text(value)?);
        } else {
            env.remove(&key);
        }
    }
    let spawn = Spawn {
        program: command.get_program().into(),
        args: command.get_args().map(as_text).collect::<io::Result<_>>()?,
        cwd: command
            .get_current_dir()
            .map_or_else(std::env::current_dir, |cwd| Ok(cwd.into()))?,
        env,
    };
    let agent = SessionAgent::try_from(agent).map_err(|agent| {
        io::Error::other(format!(
            "This Nexus build does not support {}.",
            agent.entry().identity.name
        ))
    })?;
    let Cow::Owned(protected) = wrapped(&spawn, agent, None)? else {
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

fn as_text(value: &std::ffi::OsStr) -> io::Result<String> {
    value.to_str().map(str::to_owned).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Nexus cannot check this agent inside the sandbox with its current launch settings.",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION_PROGRAM: &str = "agent-sandbox-hook-test";
    #[cfg(unix)]
    const PROBE_PROGRAM: &str = "agent-sandbox-probe-test";

    fn install_fixture() {
        install(
            |spawn, agent, thread| match spawn.program.file_name().and_then(|name| name.to_str()) {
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
                    assert_eq!(agent, SessionAgent::Claude);
                    assert_eq!(thread, None, "a probe must leave all session secrets closed");
                    if spawn.env.contains_key("BLOCK_PROBE") {
                        return Err(io::Error::other("cannot prepare sandbox"));
                    }
                    let mut spawn = spawn.clone();
                    spawn.env.insert("SANDBOXED".into(), "1".into());
                    Ok(Some(spawn))
                }
                _ => Ok(None),
            },
        );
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
    fn probe_fixture() -> (tempfile::TempDir, std::path::PathBuf) {
        install_fixture();
        let folder = tempfile::tempdir().expect("temporary project");
        let program = folder.path().join(PROBE_PROGRAM);
        crate::process::write_fake_script(
            &program,
            r#"#!/bin/sh
printf 'started' > probe-started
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
    fn login_check_reports_sandbox_failure_without_starting_the_agent() {
        let (folder, program) = probe_fixture();
        let env = [("BLOCK_PROBE".into(), "1".into())].into();
        let error = nexus_local_agents::check_login(nexus_agents::Agent::Claude, &program, &env, folder.path())
            .expect_err("sandbox preparation failed");
        assert_eq!(error, "cannot prepare sandbox");
        assert!(!folder.path().join("probe-started").exists());
    }
}
