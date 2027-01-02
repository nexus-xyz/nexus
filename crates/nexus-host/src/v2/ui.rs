//! Work that an agent's tool needs an app for (docs/protocol, "Requests to an app"): the connected version 2 apps, what
//! each offers, and the requests that wait for one of them.
//!
//! A request that waits for a person is an open prompt of its session ([`nexus_workbench::ui_prompts`]). One app that
//! offers its feature gets it, the one that connected last. When that app leaves, the next one gets it.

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
use tokio::sync::{mpsc, oneshot};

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
    /// The requests that wait for no running agent ([`Clients::ask_app`]), and where each one's answer goes.
    apart: std::collections::HashMap<String, oneshot::Sender<UiAnswer>>,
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
    video: Option<Workbench>,
    clients: Clients,
    id: String,
}

impl Drop for Waits {
    fn drop(&mut self) {
        let mut apps = self.clients.lock();
        let Some(at) = apps.open.iter().position(|open| open.request.id == self.id) else {
            return;
        };
        let Open { mut request, with } = apps.open.remove(at);
        if let Some(workbench) = self.video.take() {
            // Video has no prompt whose disappearance tells the app to stop. Only its current owner needs this.
            if let Some(app) = apps.connected.iter().find(|app| Some(app.id) == with) {
                request.command = "video_cancel".into();
                request.args = serde_json::json!({});
                let _ = app.requests.send(request.clone());
            }
            drop(apps);
            if let Some(session) = request.session {
                workbench.close_app_work(&session, &self.id, UiAnswer::Unavailable);
            }
        }
    }
}

/// Why a request got no answer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Unanswered {
    /// The app could not do it, and why.
    Failed(String),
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

    /// Ends when no connected app has offered `feature` for [`NO_APP_WAIT`].
    async fn nobody_does(&self, feature: &Feature) {
        let mut alone = 0;
        while alone < NO_APP_WAIT.as_secs() {
            tokio::time::sleep(Duration::from_secs(1)).await;
            alone = if self.offers(feature) { 0 } else { alone + 1 };
        }
    }

    /// Whether a connected app offers `feature`.
    pub(crate) fn offers(&self, feature: &Feature) -> bool {
        self.lock().connected.iter().any(|app| app.offers.contains(feature))
    }

    /// How many requests wait for an answer.
    #[cfg(test)]
    pub(super) fn open(&self) -> usize {
        self.lock().open.len()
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
        Waits {
            clients,
            id,
            video: None,
        }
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
        let prompts = request.feature.opens_prompt();
        let opened = match prompts {
            true => workbench.open_ui_prompt(session, ask),
            false => workbench.open_app_work(session, &ask.id),
        };
        let mut answers = opened.map_err(Unanswered::Refused)?;
        let feature = request.feature.clone();
        let mut waits = self.waits(request);
        if feature == Feature::Video {
            waits.video = Some(workbench.clone());
        }
        let too_long = async {
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                () = self.nobody_does(&feature), if !prompts => {}
            }
        };
        let answered = tokio::select! {
            biased;
            answer = &mut answers => Some(answer),
            () = too_long => None,
        };
        let answer = match answered {
            Some(answer) => answer,
            None => {
                // An answer that came just now wins, and then this closes nothing.
                let _ = close(workbench, session, &waits.id, prompts, UiAnswer::Unavailable);
                answers.await
            }
        };
        if matches!(answer, Ok(UiAnswer::Done(_) | UiAnswer::Failed(_))) {
            waits.video = None;
        }
        match answer {
            Ok(UiAnswer::Done(answer)) => Ok(answer),
            Ok(UiAnswer::Failed(why)) => Err(Unanswered::Failed(why)),
            Ok(UiAnswer::Denied) => Err(Unanswered::Denied),
            Ok(UiAnswer::Unavailable) => Err(Unanswered::Unavailable),
            Err(_) => Err(Unanswered::Ended),
        }
    }

    /// Asks an app for `request`, work that waits for no running agent, and waits `wait` at most for its answer. A
    /// window command is such work: the person's Approve or Undo may send it after the agent's turn ended. It opens no
    /// prompt. With no app that offers its feature now, it is `Unavailable` at once.
    pub(crate) async fn ask_app(&self, request: UiRequest, wait: Duration) -> Result<serde_json::Value, Unanswered> {
        if !self.offers(&request.feature) {
            return Err(Unanswered::Unavailable);
        }
        self.wait_for_app(request, wait).await
    }

    /// [`Clients::ask_app`], also when no app that offers its feature is connected now. On a cloud machine Gateway
    /// gives a prompt of the session to the person's app, and connects only to answer it.
    pub(crate) async fn wait_for_app(
        &self,
        request: UiRequest,
        wait: Duration,
    ) -> Result<serde_json::Value, Unanswered> {
        let id = request.id.clone();
        let (answer, answers) = oneshot::channel();
        self.lock().apart.insert(id.clone(), answer);
        let waits = self.waits(request);
        let answered = tokio::time::timeout(wait, answers).await;
        self.lock().apart.remove(&id);
        drop(waits);
        match answered {
            Ok(Ok(UiAnswer::Done(answer))) => Ok(answer),
            Ok(Ok(UiAnswer::Failed(why))) => Err(Unanswered::Failed(why)),
            Ok(Ok(UiAnswer::Denied)) => Err(Unanswered::Denied),
            Ok(Ok(UiAnswer::Unavailable) | Err(_)) | Err(_) => Err(Unanswered::Unavailable),
        }
    }

    /// Gives `answer` to request `id` when [`Clients::ask_app`] waits on it: whether it took it. Hands `answer` back
    /// when no such request waits.
    fn answer_apart(&self, id: &str, answer: UiAnswer) -> Result<bool, UiAnswer> {
        match self.lock().apart.remove(id) {
            Some(waits) => Ok(waits.send(answer).is_ok()),
            None => Err(answer),
        }
    }

    /// The person's no to request `id`, from its prompt: whether such a request waited.
    pub(super) fn deny_apart(&self, id: &str) -> bool {
        self.answer_apart(id, UiAnswer::Denied).is_ok()
    }
}

/// How long work that no person does waits for an app that offers its feature: time for one to connect again.
const NO_APP_WAIT: Duration = Duration::from_secs(30);

/// Gives request `id` its answer. False: it had one, or its run ended.
fn close(
    workbench: &Workbench,
    session: &str,
    id: &str,
    prompts: bool,
    answer: UiAnswer,
) -> nexus_workbench::Result<bool> {
    match prompts {
        true => workbench.close_ui_prompt(session, id, answer),
        false => Ok(workbench.close_app_work(session, id, answer)),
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
        let AnswerUiRequestArgs { request, answer, error } = args::<ops::AnswerUiRequest>(call.args)?;
        let (session, feature) = self.server.hub.v2.waiting(&request).ok_or_else(not_open)?;
        self.offers(&feature)?;
        // The person is at work here: an idle machine stays up.
        self.server.hub.interacted(chrono::Utc::now().timestamp_millis());
        let answer = error.map_or(UiAnswer::Done(answer), UiAnswer::Failed);
        let answer = match self.server.hub.v2.answer_apart(&request, answer) {
            Ok(true) => return ok::<ops::AnswerUiRequest>(&Empty {}),
            Ok(false) => return Err(not_open()),
            Err(answer) => answer,
        };
        let closed = read(self.workbench(), move |workbench| {
            close(workbench, &session, &request, feature.opens_prompt(), answer).map_err(failed)
        });
        match closed.await? {
            true => ok::<ops::AnswerUiRequest>(&Empty {}),
            false => Err(not_open()),
        }
    }
}
