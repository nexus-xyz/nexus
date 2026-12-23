//! Work that an agent's tool needs an app for (docs/protocol, "Requests to an app"): the connected version 2 apps, what
//! each offers, and the requests that wait for one of them.
//!
//! A request waits as an open prompt of its session ([`nexus_workbench::ui_prompts`]). One app that offers its feature
//! gets it, the one that connected last. When that app leaves, the next one gets it.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use nexus_protocol::args::{AnswerUiRequestArgs, Empty};
use nexus_protocol::envelope::{Call, Push, ServerFrame};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::session::UiRequest;
use nexus_workbench::Workbench;
use nexus_workbench::ui_prompts::{UiAnswer, UiAsk};
use tokio::sync::mpsc;

use super::calls::{Answer, Client, args, failed, ok, read};
use super::commands::Runs;

/// The connected version 2 apps. They keep the app's service up as version 1's do, and are not in the
/// [`Hub`](crate::server::Hub)'s own count: that one says whether a version 1 app is there to answer an agent's call.
#[derive(Clone, Default)]
pub(crate) struct Clients(Arc<Mutex<Apps>>);

#[derive(Default)]
struct Apps {
    last: u64,
    connected: Vec<App>,
    open: Vec<Open>,
    /// The tools a test gives a session.
    #[cfg(test)]
    played: std::collections::BTreeMap<String, Vec<super::tools::Listed>>,
}

struct App {
    id: u64,
    offers: Vec<Feature>,
    requests: mpsc::UnboundedSender<UiRequest>,
}

struct Open {
    request: UiRequest,
    /// The app that has it.
    with: Option<u64>,
}

impl Apps {
    /// Gives each request that no app has to one that can take it.
    fn hand_out(&mut self) {
        for open in self.open.iter_mut().filter(|open| open.with.is_none()) {
            let mut able = self
                .connected
                .iter()
                .rev()
                .filter(|app| app.offers.contains(&open.request.feature));
            open.with = able
                .find(|app| app.requests.send(open.request.clone()).is_ok())
                .map(|app| app.id);
        }
    }
}

/// An app that is connected until this is dropped.
pub(super) struct Joined {
    clients: Clients,
    id: u64,
}

impl Drop for Joined {
    fn drop(&mut self) {
        let mut apps = self.clients.lock();
        apps.connected.retain(|app| app.id != self.id);
        for open in apps.open.iter_mut().filter(|open| open.with == Some(self.id)) {
            open.with = None;
        }
        apps.hand_out();
    }
}

/// A request that waits until this is dropped.
struct Waits {
    clients: Clients,
    id: String,
}

impl Drop for Waits {
    fn drop(&mut self) {
        self.clients.lock().open.retain(|open| open.request.id != self.id);
    }
}

/// Why a request got no answer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Unanswered {
    /// The person said no.
    Denied,
    /// No app took it in time.
    Unavailable,
    /// The agent's run ended first.
    Ended,
    /// It never opened, and why.
    Refused(String),
}

impl Clients {
    fn lock(&self) -> MutexGuard<'_, Apps> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn connected(&self) -> usize {
        self.lock().connected.len()
    }

    /// Whether a connected app offers `feature`.
    pub(super) fn offers(&self, feature: &Feature) -> bool {
        self.lock().connected.iter().any(|app| app.offers.contains(feature))
    }

    #[cfg(test)]
    pub(super) fn play_tools(&self, session: &str, tools: Vec<super::tools::Listed>) {
        self.lock().played.insert(session.to_owned(), tools);
    }

    #[cfg(test)]
    pub(super) fn played_tools(&self, session: &str) -> Option<Vec<super::tools::Listed>> {
        self.lock().played.get(session).cloned()
    }

    /// An app connects. It gets the requests that wait for what it offers.
    pub(super) fn joins(&self, offers: Vec<Feature>) -> (Joined, mpsc::UnboundedReceiver<UiRequest>) {
        let (requests, gets) = mpsc::unbounded_channel();
        let mut apps = self.lock();
        apps.last += 1;
        let id = apps.last;
        apps.connected.push(App { id, offers, requests });
        apps.hand_out();
        let clients = self.clone();
        (Joined { clients, id }, gets)
    }

    fn waits(&self, request: UiRequest) -> Waits {
        let id = request.id.clone();
        let mut apps = self.lock();
        apps.open.push(Open { request, with: None });
        apps.hand_out();
        let clients = self.clone();
        Waits { clients, id }
    }

    /// The session and the feature of a request that waits.
    fn waiting(&self, request: &str) -> Option<(String, Feature)> {
        let apps = self.lock();
        let open = apps.open.iter().find(|open| open.request.id == request)?;
        Some((open.request.session.clone()?, open.request.feature.clone()))
    }

    /// Asks an app to do `ask` for the agent of `session`, and waits for its answer, `wait` at most.
    pub(crate) async fn ask(
        &self,
        workbench: &Workbench,
        session: &str,
        ask: UiAsk,
        wait: Duration,
    ) -> Result<serde_json::Value, Unanswered> {
        let request = UiRequest {
            id: ask.id.clone(),
            session: Some(session.to_owned()),
            feature: ask.feature.as_str().into(),
            command: ask.command.clone(),
            args: ask.args.clone(),
        };
        let mut answers = workbench.open_ui_prompt(session, ask).map_err(Unanswered::Refused)?;
        let waits = self.waits(request);
        let answer = match tokio::time::timeout(wait, &mut answers).await {
            Ok(answer) => answer,
            Err(_) => {
                // An answer that came just now wins, and then this closes nothing.
                let _ = workbench.close_ui_prompt(session, &waits.id, UiAnswer::Unavailable);
                answers.await
            }
        };
        match answer {
            Ok(UiAnswer::Done(answer)) => Ok(answer),
            Ok(UiAnswer::Denied) => Err(Unanswered::Denied),
            Ok(UiAnswer::Unavailable) => Err(Unanswered::Unavailable),
            Err(_) => Err(Unanswered::Ended),
        }
    }
}

pub(super) fn push(request: &UiRequest) -> ServerFrame {
    ServerFrame::Push(Push {
        event: "uiRequest".to_owned(),
        sub: None,
        payload: serde_json::to_value(request).unwrap_or_default(),
    })
}

pub(super) fn not_open() -> ErrorObject {
    ErrorObject::new("prompt_not_open", "The request is not open any more.").with_param("request")
}

impl Client {
    fn offers(&self, feature: &Feature) -> Answer<()> {
        if self.offers.contains(feature) {
            return Ok(());
        }
        let message = format!("Only an app that offers {} answers this.", feature.as_str());
        Err(ErrorObject::new("feature_required", message))
    }

    /// Whether this app may close prompt `request` with `answerSessionPrompt`. One that waits for an app is for the
    /// apps with its feature.
    pub(super) fn may_close(&self, session: &str, request: &str) -> Answer<()> {
        match self.server.hub.v2.waiting(request) {
            Some((asks, feature)) if asks == session => self.offers(&feature),
            _ => Ok(()),
        }
    }

    /// `answerUiRequest` closes a prompt of a session it does not name. Until this is dropped, that session's pushes
    /// wait, as they do for a command.
    pub(super) fn holds_for_ui(&self, call: &Call) -> Option<Runs> {
        if call.call != ops::AnswerUiRequest::INFO.name {
            return None;
        }
        let (session, _) = self.server.hub.v2.waiting(call.args.get("request")?.as_str()?)?;
        Some(self.running.starts_on(session))
    }

    pub(super) async fn answer_ui(&self, call: Call) -> Answer {
        let AnswerUiRequestArgs { request, answer } = args::<ops::AnswerUiRequest>(call.args)?;
        let (session, feature) = self.server.hub.v2.waiting(&request).ok_or_else(not_open)?;
        self.offers(&feature)?;
        // The person is at work here: an idle machine stays up.
        self.server.hub.interacted(chrono::Utc::now().timestamp_millis());
        let closed = read(self.workbench(), move |workbench| {
            workbench
                .close_ui_prompt(&session, &request, UiAnswer::Done(answer))
                .map_err(failed)
        });
        match closed.await? {
            true => ok::<ops::AnswerUiRequest>(&Empty {}),
            false => Err(not_open()),
        }
    }
}
