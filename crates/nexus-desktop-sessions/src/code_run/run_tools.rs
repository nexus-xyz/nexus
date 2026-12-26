//! The MCP servers one agent run gets from this app: the built-in Nexus server, Settings' servers and the session's
//! browser.

use nexus_workbench::mcp_servers::{self, AppServers, SessionMcp};
use nexus_workbench::{Launch, LaunchRequest};

use crate::app_socket::AppSocket;

/// The run the tools are for.
pub(super) struct Run<'a> {
    pub request: &'a LaunchRequest,
    /// The Gateway session's id, or the local run's id for a run without Nexus.
    pub id: &'a str,
    /// The sign-in's identity, never its key ([`nexus_workbench::session_choice::sign_in_identity`]).
    pub sign_in: &'a str,
    pub app: Option<&'a AppSocket>,
}

/// What the built-in server signs in with.
pub(super) enum Key<'a> {
    /// The agent's tools key while this app's socket serves the run. The sign-in's own key otherwise.
    Gateway {
        gateway: &'a str,
        tools: Option<&'a str>,
        token: &'a str,
    },
    /// Nexus cannot be reached, or refused a tools key: the server has no key, and serves only the tools that work on this computer.
    NexusOff,
}

#[derive(Default)]
pub(super) struct RunTools {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub session: SessionMcp,
    /// The servers the agent gets, by name.
    pub names: Vec<String>,
}

/// Whether the agent takes the app's servers.
pub(super) fn offered(request: &LaunchRequest) -> bool {
    nexus_workbench::harness::harness(request.agent).app_tools().offered() || mcp_servers::in_session(request.agent)
}

pub(super) fn run_tools(run: &Run<'_>, key: &Key<'_>) -> RunTools {
    let Run {
        request,
        id,
        sign_in,
        app,
    } = *run;
    // Read Settings only for agents with an app-tool transport.
    let offers_tools = offered(request);
    let in_session = mcp_servers::in_session(request.agent);
    let mut servers = if offers_tools {
        crate::mcp::session_servers(&crate::desktop_settings::load())
    } else {
        Default::default()
    };
    let mut values = crate::mcp::values(&servers);
    let mut app_servers = AppServers::default();
    let exe = std::env::current_exe()
        .map(|exe| exe.to_string_lossy().into_owned())
        .unwrap_or_default();
    let app = app.filter(|_| offers_tools);
    let grant = || app.and_then(|app| app.grant(&request.thread_id, request.scope.as_str(), id, sign_in));
    // Nexus tools run on the agent's tools key while this app's socket serves the run, under this app's sign-in
    // otherwise. The tools key makes its own connector link.
    let app_grant = grant();
    let builtin = match key {
        _ if !offers_tools || exe.is_empty() => None,
        Key::Gateway { gateway, tools, token } => {
            let key = tools.filter(|_| app_grant.is_some()).unwrap_or(token);
            crate::mcp::builtin(&servers, &exe, gateway, key)
        }
        Key::NexusOff => crate::mcp::builtin_without_nexus(&servers, &exe),
    };
    if let Some((mut server, mut own)) = builtin {
        // Its pull request tools and `request_secret` reach this run over the app's socket (`app_socket.rs`).
        if let Some((address, app_token)) = &app_grant {
            crate::mcp::with_app_tools(&mut server, &mut own, &address.to_string(), app_token);
        }
        mcp_servers::with_shared_memory(
            &mut server,
            &mut own,
            request.agent,
            &request.thread_id,
            request.memory_sharing,
        );
        app_servers.nexus = true;
        servers.insert(0, server);
        values.extend(own);
    }
    // The session's browser, for the agent's `nexus_browser` tools, over the same socket with a credential of its own,
    // as the Nexus app gives it.
    if !exe.is_empty()
        && let Some((address, browser_token)) = grant()
        && let Some((server, own)) =
            nexus_desktop_mcp::browser::configuration(&servers, &exe, &address.to_string(), &browser_token)
    {
        app_servers.browser = true;
        servers.push(server);
        values.extend(own);
    }
    let launcher = app.filter(|_| !exe.is_empty());
    let grant_launch = |launchable| {
        let (address, token) =
            launcher?.grant_launch(&request.thread_id, request.scope.as_str(), id, sign_in, launchable)?;
        Some((address.to_string(), token))
    };
    // Claude Code starts each local server through the launcher, which keeps the token out of it (`mcp_launch`).
    let launched =
        mcp_servers::through_launcher_or_builtin(request.agent, &exe, &servers, &values, app_servers, grant_launch);
    let left_out = launched
        .as_ref()
        .map(|launched| launched.left_out.clone())
        .unwrap_or_default();
    let (args, env) = match launched {
        Some(launched) => (launched.args, launched.env),
        None => crate::mcp::launch(request.agent, &servers, &values),
    };
    // agy writes its servers' environment to disk: it gets the launcher and a launch credential, and the values stay
    // here (`app_socket.rs` answers the launcher).
    let session = match mcp_servers::session(request.agent, &servers, &values) {
        Some(session) if in_session => match grant_launch(session.launchable.clone()) {
            Some((address, token)) => {
                mcp_servers::session_entries(&exe, &address, &token, &session).with_app_servers(app_servers)
            }
            None => SessionMcp::unstarted(&session),
        },
        // The servers that did not start, for the session's notice.
        _ => SessionMcp {
            left_out: left_out.clone(),
            ..SessionMcp::default()
        },
    };
    let names = if in_session {
        session.names()
    } else {
        servers
            .iter()
            .filter(|server| server.enabled && !left_out.contains(&server.name))
            .map(|server| server.name.clone())
            .collect()
    };
    RunTools {
        args,
        env,
        session,
        names,
    }
}

/// Adds the tools that work without Nexus to a launch made while Nexus cannot be reached.
pub(super) fn configure_without_nexus(
    launch: &mut Launch,
    request: &LaunchRequest,
    sign_in: &str,
    app: Option<&AppSocket>,
) {
    let Some(id) = launch.local_run.clone() else {
        return;
    };
    let run = Run {
        request,
        id: &id,
        sign_in,
        app,
    };
    let tools = run_tools(&run, &Key::NexusOff);
    launch.spawn.args.splice(0..0, tools.args);
    mcp_servers::install_run_env(&mut launch.spawn.env, tools.env);
    launch.session_mcp = tools.session;
}
