//! The workbench's host and machine in `nexus devices serve`. Agents start through Gateway with the CLI's sign-in, the
//! way `nexus-host` starts them on a person's own server (`crates/nexus-host/src/gateway.rs`): the same
//! `nexus_workbench::agent_launch` steps, with no app tools, no extra plan accounts and no local providers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use futures::future::BoxFuture;
use nexus_client::Client;
use nexus_client::agents::{self, LaunchOptions, Route};
use nexus_workbench::agent_launch::{AutoContext, Catalog, OpenedSession, load_catalog, model_key};
use nexus_workbench::api::{AgentInfo, Machine};
use nexus_workbench::computer::settings::{AccountProfiles, NativeChoices, native_choices_by_account};
use nexus_workbench::driver::label;
use nexus_workbench::event::{SessionAgent, SessionAttribution, Usage, Via};
use nexus_workbench::process::Spawn;
use nexus_workbench::session_sync::{Backend, GatewayBackend};
use nexus_workbench::{Emit, Host, Launch, LaunchRequest, ProcessEnd, accounts, nexus_runtime};
use serde_json::json;

/// The agents' environment: this process's, with the `PATH` the person's login shell gives, so a service started at
/// login finds the agents a terminal finds.
pub fn agent_env(env: &HashMap<String, String>) -> HashMap<String, String> {
    let mut env = env.clone();
    let home = env.get("HOME").map(PathBuf::from);
    let path = nexus_workbench::process::agent_path(
        env.get("PATH").map(String::as_str),
        home.as_deref(),
        &nexus_workbench::process::Shell::Login,
    );
    env.insert("PATH".into(), path);
    env
}

fn now_ms() -> i64 {
    nexus_workbench::now_ms()
}

/// One call at these prices per million tokens, cache reads at a tenth of input and writes at 1.25 times.
fn list_price(input: f64, output: f64, usage: &Usage) -> f64 {
    let input_tokens =
        usage.input_tokens as f64 + usage.cache_read_tokens as f64 * 0.1 + usage.cache_write_tokens as f64 * 1.25;
    (input_tokens * input + usage.output_tokens as f64 * output) / 1_000_000.0
}

/// Gateway refused an end for good (an unknown session, say). Anything else is worth asking again.
fn end_refused(error: &nexus_client::Error) -> bool {
    matches!(error, nexus_client::Error::Core(core)
        if (400..500).contains(&core.status) && !matches!(core.status, 401 | 403 | 408 | 429))
}

/// Where an agent starts: Gateway, or in tests a stand-in started as it is.
#[derive(Clone)]
enum Starts {
    Gateway,
    #[cfg(test)]
    Directly(PathBuf),
}

pub struct ServeHost {
    backend: Arc<GatewayBackend>,
    client: Client,
    gateway: String,
    token: String,
    /// The sessions' scope (`<gateway>|<org>`): a launch for another is refused.
    scope: String,
    env: HashMap<String, String>,
    /// Where Codex's model catalog is written.
    data: PathBuf,
    prices: Arc<RwLock<Catalog>>,
    /// False while the desktop app answers the phone on this computer.
    serving: AtomicBool,
    starts: Starts,
}

impl ServeHost {
    pub fn new(
        backend: Arc<GatewayBackend>,
        client: Client,
        gateway: &str,
        token: &str,
        env: HashMap<String, String>,
        data: PathBuf,
    ) -> ServeHost {
        ServeHost {
            scope: backend.identity().scope.clone(),
            backend,
            client,
            gateway: gateway.trim_end_matches('/').to_string(),
            token: token.to_string(),
            env,
            data,
            prices: Arc::default(),
            serving: AtomicBool::new(true),
            starts: Starts::Gateway,
        }
    }

    /// Starts `program` as it is, with no Gateway session: what tests run.
    #[cfg(test)]
    pub fn starting_directly(mut self, program: PathBuf) -> ServeHost {
        self.starts = Starts::Directly(program);
        self
    }

    pub fn backend(&self) -> &Arc<GatewayBackend> {
        &self.backend
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    pub fn serving(&self) -> bool {
        self.serving.load(Ordering::SeqCst)
    }

    /// Whether this service answers the phone. Answers whether that changed.
    pub fn set_serving(&self, serving: bool) -> bool {
        self.serving.swap(serving, Ordering::SeqCst) != serving
    }

    fn find(&self, agent: SessionAgent, cwd: &Path) -> Option<PathBuf> {
        match &self.starts {
            Starts::Gateway => nexus_workbench::agent_launch::find(agent, &self.env, cwd),
            #[cfg(test)]
            Starts::Directly(program) => (agent == SessionAgent::Claude).then(|| program.clone()),
        }
    }
}

impl Host for ServeHost {
    fn computer_choices(
        &self,
        agents: Vec<SessionAgent>,
        claude_account: Option<PathBuf>,
    ) -> BoxFuture<'static, Result<NativeChoices, String>> {
        let profiles = claude_account
            .into_iter()
            .map(|dir| (SessionAgent::Claude, dir))
            .collect();
        self.computer_choices_by_account(agents, profiles)
    }

    fn computer_choices_by_account(
        &self,
        agents: Vec<SessionAgent>,
        profiles: AccountProfiles,
    ) -> BoxFuture<'static, Result<NativeChoices, String>> {
        let env = self.env.clone();
        let cwd = std::env::temp_dir();
        let infos = agents
            .into_iter()
            .map(|agent| {
                if agent == SessionAgent::Nexus {
                    return nexus_runtime::info(&nexus_runtime::select(&env));
                }
                AgentInfo {
                    agent,
                    path: self.find(agent, &cwd).map(|p| p.to_string_lossy().into_owned()),
                    version: None,
                    models: None,
                    problem: None,
                }
            })
            .collect();
        native_choices_by_account(Some(self.client.clone()), infos, env, profiles)
    }

    fn session_sync(&self) -> Option<Arc<dyn Backend>> {
        Some(self.backend.clone())
    }

    fn serves_computer(&self) -> bool {
        self.serving()
    }

    /// The CLI's own `nexus claude` and `nexus codex` runs read this device's commands too.
    fn shares_device_inbox(&self) -> bool {
        true
    }

    fn ensure_prices(&self) -> BoxFuture<'static, ()> {
        let (client, known) = (self.client.clone(), self.prices.clone());
        Box::pin(async move {
            let catalog = load_catalog(&client).await;
            if !catalog.is_empty()
                && let Ok(mut held) = known.write()
            {
                *held = catalog;
            }
        })
    }

    fn launch(&self, request: LaunchRequest) -> BoxFuture<'static, Result<Launch, String>> {
        let client = self.client.clone();
        let (gateway, token, scope) = (self.gateway.clone(), self.token.clone(), self.scope.clone());
        let env = self.env.clone();
        let data = self.data.clone();
        let prices = self.prices.clone();
        let starts = self.starts.clone();
        let program = self.find(request.agent, &request.cwd);
        Box::pin(async move {
            let agent = label(request.agent);
            if request.provider.is_some() {
                return Err(nexus_workbench::provider::saved_provider_refusal(true));
            }
            if request.scope.as_str() != scope {
                return Err(format!(
                    "This session belongs to another organization than the one this computer is signed in to, so \
                     {agent} won't start on its sign-in."
                ));
            }
            #[cfg(test)]
            if let Starts::Directly(program) = &starts {
                return Ok(Launch {
                    attribution: None,
                    spawn: Spawn {
                        program: program.clone(),
                        args: request.args,
                        env,
                        cwd: request.cwd,
                    },
                    nexus_session: None,
                    local_run: None,
                    local_provider: None,
                    model: None,
                    session_mcp: Default::default(),
                });
            }
            let _ = starts;
            if request.agent == SessionAgent::Nexus {
                let runtime = tokio::task::spawn_blocking({
                    let env = env.clone();
                    move || nexus_runtime::select(&env)
                })
                .await
                .map_err(|e| e.to_string())?;
                let Some(program) = runtime.ready() else {
                    return Err(nexus_runtime::refusal(
                        &runtime,
                        &nexus_runtime::install_there(&gateway),
                    ));
                };
                return nexus_workbench::nexus::launch(&request, program.to_path_buf(), env, &gateway, &token);
            }
            let Some(client_agent) = request.agent.coding() else {
                return Err(format!("{agent} cannot start here."));
            };
            let Some(program) = program else {
                return Err(format!(
                    "{agent} is not installed on this computer. Install it with `{}`, then try again.",
                    client_agent.entry().install.command
                ));
            };
            let home = env.get("HOME").cloned();
            let auto = (agents::is_auto_name(request.model.as_deref())
                && client_agent.entry().billing.gateway.is_some())
            .then(|| AutoContext {
                prices: Some(&prices),
                installed: Vec::new(),
                plan_limits: None,
                now_ms: now_ms(),
            });
            let OpenedSession {
                session_id,
                model,
                team,
                access,
                args,
            } = nexus_workbench::agent_launch::open_session(
                &client,
                &request,
                &program,
                env.clone(),
                home.as_deref(),
                auto,
                &nexus_workbench::provider::SessionFacts { usage_data: false },
            )
            .await?;
            let mut env = env;
            if let Some(dir) = &request.account_dir
                && let Some(variable) = accounts::account_variable(request.agent)
            {
                env.insert(variable.into(), dir.to_string_lossy().into_owned());
            }
            // A model the person chose reaches the agent through the workbench's own arguments.
            let launch_model =
                if request.model.is_some() && client_agent != nexus_client::agent_entries::Agent::Opencode {
                    None
                } else {
                    model.as_deref()
                };
            let (args, env) = nexus_workbench::agent_launch::launch(
                client_agent,
                &program,
                &data,
                false,
                LaunchOptions {
                    core_url: &gateway,
                    api_key: &token,
                    session_id: &session_id,
                    team: team.as_deref(),
                    model: launch_model,
                    route: if request.via == Via::Subscription {
                        Route::Subscription
                    } else {
                        Route::Gateway
                    },
                    model_catalog: None,
                    web_search: false,
                    args,
                    env,
                },
            )
            .await;
            let catalog = load_catalog(&client).await;
            if !catalog.is_empty()
                && let Ok(mut known) = prices.write()
            {
                *known = catalog;
            }
            Ok(Launch {
                attribution: Some(SessionAttribution {
                    gateway: nexus_workbench::connection::gateway_origin(&gateway),
                    organization: request
                        .scope
                        .as_str()
                        .split_once('|')
                        .map(|(_, org)| org.to_string())
                        .filter(|org| !org.is_empty()),
                    team,
                    access,
                    configured_mcp: None,
                }),
                spawn: Spawn {
                    program,
                    args,
                    env,
                    cwd: request.cwd,
                },
                nexus_session: Some(session_id),
                local_run: None,
                local_provider: None,
                model,
                session_mcp: Default::default(),
            })
        })
    }

    fn ended(&self, nexus_session: String, end: ProcessEnd) -> BoxFuture<'static, bool> {
        let client = self.client.clone();
        Box::pin(async move {
            let path = format!("/v1/agents/sessions/{}/end", nexus_client::url::enc(&nexus_session));
            let exit_code = if (0..=255).contains(&end.exit_code) {
                end.exit_code
            } else {
                1
            };
            let body = json!({ "exitCode": exit_code, "durationMs": end.duration_ms, "signal": end.signal });
            match client.post(&path, body).await {
                Ok(_) => true,
                Err(error) => end_refused(&error),
            }
        })
    }

    fn price(&self, model: &str, usage: &Usage) -> Option<f64> {
        let catalog = self.prices.read().ok()?;
        let prices = &catalog.prices;
        let key = model_key(model);
        let (input, output) = prices.get(&key).copied().or_else(|| {
            prices
                .iter()
                .filter(|(id, _)| key.starts_with(id.as_str()))
                .max_by_key(|(id, _)| id.len())
                .map(|(_, price)| *price)
        })?;
        Some(list_price(input, output, usage))
    }

    fn top_price(&self, usage: &Usage) -> Option<f64> {
        let catalog = self.prices.read().ok()?;
        let prices = &catalog.prices;
        let input = prices.values().map(|(input, _)| *input).reduce(f64::max)?;
        let output = prices.values().map(|(_, output)| *output).reduce(f64::max)?;
        Some(list_price(input, output, usage))
    }

    fn emit(&self, _: Emit) {}
}

/// What the shared commands need from this computer.
pub struct ServeMachine {
    pub home: PathBuf,
    pub host: Arc<ServeHost>,
}

impl Machine for ServeMachine {
    fn tool_path(&self) -> String {
        self.host.env.get("PATH").cloned().unwrap_or_default()
    }

    fn home(&self) -> Result<PathBuf, String> {
        Ok(self.home.clone())
    }

    fn agent(&self, agent: SessionAgent) -> AgentInfo {
        if agent == SessionAgent::Nexus {
            return nexus_runtime::info(&nexus_runtime::select(&self.host.env));
        }
        let path = self.host.find(agent, &self.home);
        let version = path.as_ref().and_then(|path| {
            let mut command = nexus_workbench::process::command(path);
            command.arg("--version").envs(&self.host.env);
            let (status, output) =
                nexus_workbench::process::stdout_within(command, nexus_client::local_agents::STATUS_TIMEOUT)?;
            status
                .success()
                .then(|| nexus_client::local_agents::read_version(&output))
                .flatten()
        });
        AgentInfo {
            agent,
            path: path.map(|path| path.to_string_lossy().into_owned()),
            version,
            models: None,
            problem: None,
        }
    }

    fn subscriptions_allowed(&self) -> BoxFuture<'static, bool> {
        let client = self.host.client.clone();
        Box::pin(async move {
            nexus_client::agent_setup::subscriptions_allowed(&client)
                .await
                .unwrap_or(false)
        })
    }

    #[cfg(test)]
    fn discover_models(
        &self,
        _: &AgentInfo,
        _: &str,
    ) -> BoxFuture<'static, Option<Vec<nexus_workbench::agent_models::Model>>> {
        Box::pin(async { None })
    }
}
