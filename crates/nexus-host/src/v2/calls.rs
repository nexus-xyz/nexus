//! The operations this host offers, each over the workbench's own handler. Any other name gets `unknown_call`.

use std::sync::Arc;

use nexus_protocol::args::{
    Empty, GetTurnArgs, ListModelsAnswer, ListProjectsAnswer, ListProjectsArgs, ListSessionEventsArgs,
    ListSessionsAnswer, ListSessionsArgs, PingAnswer, SessionArgs,
};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::hello::Limits;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::rows::Place;
use nexus_workbench::Workbench;
use nexus_workbench::session_rows::{PageError, PageSize, agents_to_pick};
use nexus_workbench::turn_results::TurnError;
use serde_json::{Map, Value};

use crate::server::{Peer, Server};

/// What a call answers: its `ok`, or its error.
pub(super) type Answer<T = Map<String, Value>> = Result<T, ErrorObject>;

/// One connected client, as its calls need it.
pub(super) struct Client {
    pub(super) server: Arc<Server>,
    pub(super) peer: Peer,
    pub(super) limits: Limits,
    pub(super) place: Place,
    /// The name in its hello, for the person.
    pub(super) name: String,
    pub(super) running: super::commands::Running,
    /// The features of the app's hello: the work it does for this host's agents.
    pub(super) offers: Vec<nexus_protocol::hello::Feature>,
}

/// A call's arguments. A missing field gets `invalid_request` with its name.
pub(super) fn args<O: Operation>(args: Map<String, Value>) -> Answer<O::Args> {
    serde_json::from_value(Value::Object(args)).map_err(|error| {
        let message = error.to_string();
        let missing = message
            .strip_prefix("missing field `")
            .and_then(|rest| rest.split('`').next())
            .map(str::to_owned);
        let refusal = ErrorObject::new("invalid_request", message);
        match missing {
            Some(field) => refusal.with_param(field),
            None => refusal,
        }
    })
}

pub(super) fn ok<O: Operation>(answer: &O::Answer) -> Answer {
    match serde_json::to_value(answer) {
        Ok(Value::Object(fields)) => Ok(fields),
        _ => Err(failed("The answer is not an object.")),
    }
}

/// A fault of this host's own.
pub(super) fn failed(message: impl Into<String>) -> ErrorObject {
    ErrorObject::new("server_error", message)
}

pub(super) fn no_session(id: &str) -> ErrorObject {
    ErrorObject::new("session_not_found", format!("This Nexus host has no session {id}.")).with_param("session")
}

/// Reads the store off the async threads.
pub(super) async fn read<T: Send + 'static>(
    workbench: &Workbench,
    read: impl FnOnce(&Workbench) -> Answer<T> + Send + 'static,
) -> Answer<T> {
    let workbench = workbench.clone();
    nexus_task::spawn_blocking(move || read(&workbench))
        .await
        .map_err(|error| failed(error.to_string()))?
}

impl Client {
    pub(super) fn workbench(&self) -> &Workbench {
        self.server.api.workbench()
    }

    /// Until this host knows whose sessions it shows, for a call that needs it ([`crate::own_account`]). An app that
    /// signs the service in does not wait for the service's own try.
    pub(super) async fn knows_whose(&self, call: &str) {
        let signs = [ops::SignInEngine::INFO.name, ops::SignOutEngine::INFO.name];
        if !signs.contains(&call) && call != ops::Ping::INFO.name {
            self.server.own_first_try().await;
        }
    }

    /// [`crate::server::Server::signed_out`].
    pub(super) fn signed_out(&self) -> bool {
        self.server.signed_out()
    }

    /// [`crate::server::Server::cannot_tell`].
    pub(super) fn cannot_tell(&self) -> bool {
        self.server.cannot_tell()
    }

    /// `answer` to a call that began while the service could not tell which sessions it has, or could (`began_so`). It
    /// says that of a session that it does not show and of one that does not exist.
    pub(super) fn as_known<T>(&self, began_so: bool, answer: Answer<T>) -> Answer<T> {
        answer.map_err(|error| {
            if error.code != "session_not_found" || !(began_so || self.cannot_tell()) {
                return error;
            }
            let message = "This Nexus host does not know now whose sessions it shows, so it cannot tell whether it has \
                           this session.";
            ErrorObject::new("engine_signed_out", message).with_param("session")
        })
    }

    /// A service nobody signed in belongs to the computer's own user, who does not come through Gateway.
    pub(super) fn reachable(&self) -> Answer<()> {
        if self.peer == Peer::Relayed && self.signed_out() {
            return Err(ErrorObject::new(
                "engine_signed_out",
                "Only an app on this computer can use the signed-out service.",
            ));
        }
        Ok(())
    }

    pub(super) async fn answer(&self, call: Call) -> Answer {
        self.knows_whose(&call.call).await;
        self.reachable()?;
        let began_so = self.cannot_tell();
        let answer = nexus_task::boxed(|| self.read_call(call)).await;
        self.as_known(began_so, answer)
    }

    async fn read_call(&self, call: Call) -> Answer {
        if let Some(answer) = self.on_own_session(&call).await {
            return answer;
        }
        match call.call.as_str() {
            name if name == ops::Ping::INFO.name => {
                let Empty {} = args::<ops::Ping>(call.args)?;
                ok::<ops::Ping>(&PingAnswer { now: super::now() })
            }
            name if name == ops::ListProjects::INFO.name => {
                ok::<ops::ListProjects>(&self.projects(args::<ops::ListProjects>(call.args)?).await?)
            }
            // An app on this computer signs in the service of its own. A server and a cloud machine sign themselves in.
            name if name == ops::SignInEngine::INFO.name && self.peer == Peer::Local && self.server.local.is_some() => {
                self.sign_in_engine(args::<ops::SignInEngine>(call.args)?).await
            }
            name if name == ops::SignOutEngine::INFO.name && super::sign_in::offered(&self.server, self.peer) => {
                let Empty {} = args::<ops::SignOutEngine>(call.args)?;
                self.sign_out_engine().await
            }
            name if name == ops::ListSessions::INFO.name => {
                ok::<ops::ListSessions>(&self.sessions(args::<ops::ListSessions>(call.args)?).await?)
            }
            name if name == ops::GetSession::INFO.name => {
                let SessionArgs { session } = args::<ops::GetSession>(call.args)?;
                let place = self.place.clone();
                let now = read(self.workbench(), move |workbench| {
                    let now = workbench.session_now(&session, &place).map_err(failed)?;
                    now.ok_or_else(|| no_session(&session))
                });
                ok::<ops::GetSession>(&now.await?)
            }
            name if name == ops::ListSessionDirectory::INFO.name => {
                let Empty {} = args::<ops::ListSessionDirectory>(call.args)?;
                let directory = nexus_workbench::linked::mesh::session_directory::session_directory(self.workbench());
                ok::<ops::ListSessionDirectory>(&directory.await)
            }
            name if name == ops::ListSessionEvents::INFO.name => {
                self.events(args::<ops::ListSessionEvents>(call.args)?).await
            }
            name if name == ops::GetTurn::INFO.name => self.turn(args::<ops::GetTurn>(call.args)?).await,
            name if name == ops::ListModels::INFO.name => {
                let Empty {} = args::<ops::ListModels>(call.args)?;
                let agents = self.server.api.agent_models().await.map_err(failed)?;
                ok::<ops::ListModels>(&ListModelsAnswer {
                    agents: agents_to_pick(agents),
                })
            }
            name if name == ops::ResolveSessionStart::INFO.name => {
                let intent = args::<ops::ResolveSessionStart>(call.args)?;
                let resolved = self.server.api.resolve_session_start(&intent).await;
                ok::<ops::ResolveSessionStart>(&resolved.map_err(super::commands::not_started)?)
            }
            name if name == ops::ListSessionTools::INFO.name => self.tools(call).await,
            name if name == ops::ListAppActions::INFO.name => self.list_actions(call),
            name if name == ops::AnswerUiRequest::INFO.name => self.answer_ui(call).await,
            name if super::custom_agents::READS.contains(&name) => self.read_custom_agents(call).await,
            name if name == ops::CheckAgents::INFO.name => self.check_agents(call),
            name if name == ops::ListTerminals::INFO.name => self.terminals(call).await,
            name if name == ops::ListAgentInputs::INFO.name => self.agent_inputs(call).await,
            name if super::agent_work::READS.contains(&name) => self.read_agent_work(call).await,
            name if super::git_setup::READS.contains(&name) => self.read_git_setup(call).await,
            name if name == ops::GetPullRequest::INFO.name => self.pull_request(call).await,
            name if name == ops::ListFolders::INFO.name => self.folders(call).await,
            name if name == ops::GetProjectSettings::INFO.name => self.project_settings(call).await,
            name if name == ops::SearchProjectFiles::INFO.name => self.project_files(call).await,
            name if name == ops::GetEngineSettings::INFO.name => self.engine_settings(call).await,
            name if name == ops::ListMcpServers::INFO.name => self.mcp_servers(call).await,
            name if name == ops::StartFreshStore::INFO.name => self.start_fresh_store(call).await,
            name if super::schedules::CALLS.contains(&name) => self.schedules(call).await,
            name if super::shared_memory::READS.contains(&name) => self.read_notes(call).await,
            name if super::extras::READS.contains(&name) => self.read_extras(call).await,
            name if super::workspace::is_read(name) => self.read_workspace(call).await,
            name => Err(ErrorObject::new(
                "unknown_call",
                format!("This Nexus host does not offer {name}."),
            )),
        }
    }

    /// No organization owns a project here.
    async fn projects(&self, args: ListProjectsArgs) -> Answer<ListProjectsAnswer> {
        if args.org.is_some() {
            return Ok(ListProjectsAnswer { projects: Vec::new() });
        }
        let projects = self.listed_projects();
        read(self.workbench(), move |workbench| {
            Ok(ListProjectsAnswer {
                projects: projects(workbench)?
                    .into_iter()
                    .filter(|project| project.archived == args.archived)
                    .collect(),
            })
        })
        .await
    }

    async fn sessions(&self, args: ListSessionsArgs) -> Answer<ListSessionsAnswer> {
        let (place, own) = (self.place.clone(), self.own_sessions());
        read(self.workbench(), move |workbench| {
            // Before the rows: a name that arrives between the two gives a list that is whole, and one more read.
            let person_unknown = workbench.person_unknown();
            let own = own.rows(workbench, None, &args.filter, &place)?;
            let page = workbench.session_rows(&args, &place, own).map_err(failed)?;
            let (rows, next) = page.ok_or_else(|| {
                ErrorObject::new("invalid_request", "cursor is not the next of a page.").with_param("cursor")
            })?;
            Ok(ListSessionsAnswer {
                rows,
                next,
                person_unknown,
            })
        })
        .await
    }

    async fn events(&self, args: ListSessionEventsArgs) -> Answer {
        let size = page_size(args.limit);
        let page = read(self.workbench(), move |workbench| {
            if !workbench.holds_session(&args.session).map_err(failed)? {
                return Err(no_session(&args.session));
            }
            workbench
                .session_page(&args.session, args.after.0, size)
                .map_err(page_error)
        });
        ok::<ops::ListSessionEvents>(&page.await?)
    }

    async fn turn(&self, args: GetTurnArgs) -> Answer {
        let session = args.session.clone();
        let held = move |workbench: &Workbench| match workbench.holds_session(&session).map_err(failed)? {
            true => Ok(()),
            false => Err(no_session(&session)),
        };
        read(self.workbench(), held.clone()).await?;
        let turn = self.workbench().turn(&args, &self.limits).await;
        // The session can go, or its organization change, while the call waits.
        read(self.workbench(), held).await?;
        ok::<ops::GetTurn>(&turn.map_err(no_turn)?)
    }
}

/// The size of a page of a session's log that an app asks for with `limit`.
pub(super) fn page_size(limit: Option<u32>) -> PageSize {
    let most = PageSize::default();
    PageSize {
        events: limit.map_or(most.events, |limit| (limit as usize).clamp(1, most.events)),
        ..most
    }
}

pub(super) fn no_turn(error: TurnError) -> ErrorObject {
    match error.code() {
        Some((code, param)) => ErrorObject::new(code, turn_message(param)).with_param(param),
        None => failed("This Nexus host could not read the session."),
    }
}

fn turn_message(param: &str) -> &'static str {
    match param {
        "offset" => "offset is not a nextOffset of this text.",
        _ => "The session has no such turn.",
    }
}

pub(super) fn page_error(error: PageError) -> ErrorObject {
    match error {
        PageError::Ahead(head) => {
            let message = format!("after is past the session's last event, {head}.");
            ErrorObject::new("seq_ahead", message).with_param("after")
        }
        PageError::Store(error) => failed(error),
    }
}
