//! The agents on this computer, as programs that this host starts.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use nexus_client::local_agents;
use nexus_desktop_core::settings_file::SettingsFile;
use nexus_workbench::agent_login::{self, Event, Runner};
use nexus_workbench::event::SessionAgent;
use nexus_workbench::harness::{PlanDepth, PlanProbe, harness};
use nexus_workbench::plans::{PlanUsage, ResetOutcome};
use nexus_workbench::process::Shell;
use nexus_workbench::{accounts, plans, usage};

use super::{Ask, Login, Programs, Reading};
use crate::server::Server;

pub(super) struct Machine;

impl Programs for Machine {
    fn read(&self, server: &Server, agent: SessionAgent, ask: Ask) -> Reading {
        read(server, agent, ask)
    }

    fn own_folder(&self, server: &Server, agent: SessionAgent) -> Option<PathBuf> {
        let env = crate::gateway::plan_env(agent, &shell(server));
        accounts::profile_dir(agent, &home(&env), &|name| env.get(name).cloned())
    }

    fn sign_in(&self, server: &Arc<Server>, login: Login) -> (Runner, UnboundedReceiver<Event>) {
        let server = server.clone();
        Runner::spawn(move || {
            let Start { program, env } = start(&server, login.agent)?;
            agent_login::check_login_storage(login.agent)?;
            Ok(agent_login::Options {
                agent: login.agent,
                program,
                program_args: Vec::new(),
                cwd: login.dir.clone().unwrap_or_else(|| home(&env)),
                env,
                dir: login.dir,
                email: login.email,
                mode: login.mode,
                deadline: agent_login::DEADLINE,
            })
        })
    }

    fn read_login(&self, server: &Server, login: &Login) -> Option<PlanUsage> {
        let Start { program, env } = start(server, login.agent).ok()?;
        let probe = PlanProbe {
            program,
            env,
            account: login.account.clone(),
            dir: login.dir.clone(),
            cwd: None,
        };
        let read = harness(login.agent).read_plan(probe, PlanDepth::Limits)?;
        Some(runtime().ok()?.block_on(read))
    }

    fn sign_out(&self, server: &Server, agent: SessionAgent, account: Option<&str>) -> Result<(), String> {
        let started = start(server, agent);
        let Some(id) = account else {
            let Start { program, env } = started?;
            let home = home(&env);
            return runtime()?.block_on(agent_login::sign_out(agent, program, env, home));
        };
        let root = server.api.workbench().accounts_root()?;
        // An agent that is gone cannot sign the account out. Its folder still goes.
        let (program, env) = started.map_or_else(|_| (None, HashMap::new()), |start| (Some(start.program), start.env));
        agent_login::sign_out_and_remove(&root, agent, id, program, env)
    }

    fn use_reset(
        &self,
        server: &Server,
        agent: SessionAgent,
        account: Option<&str>,
        attempt: &str,
    ) -> Result<ResetOutcome, String> {
        let Start { program, env } = start(server, agent)?;
        let workbench = server.api.workbench();
        let dir = account.map(|id| workbench.account_dir(agent, id)).transpose()?;
        runtime()?.block_on(plans::codex_reset(program, env, dir, attempt))
    }

    fn settings(&self) -> Option<SettingsFile> {
        crate::local::settings().cloned()
    }

    fn has_browser(&self, server: &Server) -> bool {
        let shows = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        server.local.is_some()
            && (cfg!(any(target_os = "macos", windows)) || shows("DISPLAY") || shows("WAYLAND_DISPLAY"))
    }
}

struct Start {
    program: PathBuf,
    /// For the person's own plan: nothing in it bills elsewhere.
    env: HashMap<String, String>,
}

fn start(server: &Server, agent: SessionAgent) -> Result<Start, String> {
    let shell = shell(server);
    let name = agent
        .coding()
        .map_or(agent.as_str(), |coding| coding.entry().identity.name);
    Ok(Start {
        program: crate::gateway::find(agent, &shell).ok_or_else(|| format!("{name} is not installed here."))?,
        env: crate::gateway::plan_env(agent, &shell),
    })
}

fn shell(server: &Server) -> Shell {
    let host = server.tools_host.as_ref();
    host.map_or(Shell::Login, |host| host.shell().clone())
}

fn home(env: &HashMap<String, String>) -> PathBuf {
    let home = env.get("HOME").or_else(|| env.get("USERPROFILE"));
    home.map_or_else(std::env::temp_dir, PathBuf::from)
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    runtime.map_err(|error| error.to_string())
}

/// Asks the agent itself. It gets no prompt, so no model runs.
fn read(server: &Server, agent: SessionAgent, ask: Ask) -> Reading {
    let shell = shell(server);
    let program = crate::gateway::find(agent, &shell);
    let env = crate::gateway::agent_env(&shell);
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    // The app's own service lists the logins that the person made outside Nexus, as the app does.
    let own_computer = server.local.is_some();
    let root = server.api.workbench().accounts_root().ok();
    let coding = agent.coding().expect("only coding agents are read");
    let (local, plans) = std::thread::scope(|threads| {
        let plans = threads.spawn(|| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .ok()?;
            let reads = usage::prepare(
                [agent].into_iter().filter(|agent| harness(*agent).reads_plan_usage()),
                |_| program.clone(),
                |root, agent| {
                    if own_computer {
                        adopt(root, agent, &env);
                    }
                },
                |agent| crate::gateway::plan_env(agent, &shell),
                root.as_deref(),
                ask == Ask::Check,
            );
            let (_, reads) = reads.into_parts();
            let mut plans: Vec<(usize, PlanUsage)> = runtime.block_on(reads.collect());
            plans.sort_by_key(|(index, _)| *index);
            Some(plans.into_iter().map(|(_, plan)| plan).collect::<Vec<_>>())
        });
        let local = local_agents::local_with(coding, program.as_deref(), &env, &cwd);
        (local, plans.join().ok().flatten().unwrap_or_default())
    });
    Reading { local, plans }
}

/// Links the agent's logins that the person made outside Nexus (`~/.claude-work` beside `~/.claude`). One that they
/// removed stays removed.
fn adopt(root: &Path, agent: SessionAgent, env: &HashMap<String, String>) {
    let Some(home) = env.get("HOME").or_else(|| env.get("USERPROFILE")).map(PathBuf::from) else {
        return;
    };
    let Some(own) = accounts::profile_dir(agent, &home, &|name| env.get(name).cloned()) else {
        return;
    };
    for profile in accounts::discover(agent, &home, &own, &[]) {
        if let Err(error) = accounts::adopt(root, agent, &profile) {
            eprintln!("nexus-host: could not list {}: {error}", profile.display());
        }
    }
}
