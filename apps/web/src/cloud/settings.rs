//! What a session runs with: its model, and a Code session's agent, effort and mode. A new session's are kept here
//! until it starts. An open session's are on its row, and `configureSession` changes them.
//!
//! The server says what there is to pick: `listModels` for the models, `resolveSessionStart` for the efforts and modes
//! that go with one. No list of either is kept in this app.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui_kit::Context;
use nexus_protocol::args::{ConfigureSessionArgs, Empty};
use nexus_protocol::ops::{ConfigureSession, ListModels, ResolveSessionStart};
use nexus_protocol::rows::{AgentModels, SessionRow};
use nexus_protocol::start::{ResolveSessionStartAnswer, StartIntent};
use nexus_protocol_client::{CallError, Client};
use serde::{Deserialize, Serialize};

use super::{Cloud, in_the_cloud};
use crate::conversation::change;
use crate::model_menu::{self, Choice, Offer, Run};
use crate::notice;

/// What a chat's row says when Nexus picks the model.
const AUTO: [&str; 3] = ["", "auto", "nexus/auto"];
/// The agents whose open sessions change to one another. Gateway refuses any other change of the agent.
const SWITCH: [&str; 2] = ["claude", "codex"];

/// Settings of a session, or a change of them. Absent: as it is. Empty: the default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub agent: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mode: Option<String>,
}

impl Settings {
    fn of(row: &SessionRow) -> Settings {
        Settings {
            agent: row.agent.clone(),
            model: row.model.clone(),
            effort: row.effort.clone(),
            mode: row.mode.clone(),
        }
    }

    /// These with `change` made to them.
    fn with(self, change: &Settings) -> Settings {
        let over = |old: Option<String>, new: &Option<String>| new.clone().or(old);
        Settings {
            agent: over(self.agent, &change.agent),
            model: over(self.model, &change.model),
            effort: over(self.effort, &change.effort),
            mode: over(self.mode, &change.mode),
        }
    }

    /// These without what is still as `change` made it.
    fn without(self, change: &Settings) -> Settings {
        let left = |now: Option<String>, made: &Option<String>| if made.is_some() && now == *made { None } else { now };
        Settings {
            agent: left(self.agent, &change.agent),
            model: left(self.model, &change.model),
            effort: left(self.effort, &change.effort),
            mode: left(self.mode, &change.mode),
        }
    }

    /// These, with no value where there is a default.
    fn named(self) -> Settings {
        let named = |value: Option<String>| value.filter(|value| !value.is_empty());
        Settings {
            agent: named(self.agent),
            model: named(self.model),
            effort: named(self.effort),
            mode: named(self.mode),
        }
    }
}

/// What the person picked for the sessions they start next. It stays from one to the next, and over a reload.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Next {
    /// A chat's model.
    pub model: Option<String>,
    /// A Code session's settings.
    pub code: Settings,
}

/// The session whose settings show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// A chat, or the next new one.
    Chat(Option<String>),
    /// An open Code session.
    Code(String),
    /// The next new Code session, in this project. Empty: in none.
    NewCode(String),
}

/// What the efforts and the modes depend on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Question {
    project: String,
    agent: Option<String>,
    model: Option<String>,
}

impl Question {
    fn intent(self) -> StartIntent {
        let settings = Settings {
            agent: self.agent,
            model: self.model,
            ..Settings::default()
        };
        in_the_cloud(self.project, String::new(), settings)
    }
}

#[derive(Default)]
pub(super) struct Held {
    /// The agents, each with the models the person can pick. Empty: this server does not tell them, or not yet.
    agents: Vec<AgentModels>,
    /// Every one of those models once, for a chat.
    models: Rc<[Choice]>,
    pub(super) next: Next,
    /// The changes of a session that the server has not answered yet.
    changing: HashMap<String, Settings>,
    /// The server's answers, and what it was asked since the menu last opened.
    starts: HashMap<Question, ResolveSessionStartAnswer>,
    asked: HashSet<Question>,
}

impl Cloud {
    pub fn next(&self) -> &Next {
        &self.settings.next
    }

    /// Another page of this tab had `next` picked.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub fn pick_next(&mut self, next: Next) {
        self.settings.next = next;
    }

    /// Asks for the models, and the efforts and modes, again: an organization's rules can change.
    pub fn read_models(&mut self, cx: &mut Context<Self>) {
        self.settings.asked.clear();
        cx.notify();
        let Some(client) = &self.client else { return };
        let answer = change::<ListModels>(client, Empty {});
        cx.spawn(async move |this, cx| match answer.await {
            Ok(answer) => {
                this.update(cx, |this, cx| {
                    this.settings.models = model_menu::choices(&answer.agents);
                    this.settings.agents = answer.agents;
                    cx.notify();
                })
                .ok();
            }
            // The session works without: the server picks the model.
            Err(error) => log::warn!("models: {error}"),
        })
        .detach();
    }

    /// What `subject` runs with, as far as anything names it. A change shows before the server answers it.
    pub fn settings(&self, subject: &Subject) -> Settings {
        let id = match subject {
            Subject::Chat(Some(id)) | Subject::Code(id) => id,
            Subject::Chat(None) => {
                return Settings {
                    model: self.settings.next.model.clone(),
                    ..Settings::default()
                };
            }
            Subject::NewCode(_) => return self.settings.next.code.clone(),
        };
        let row = self.row(id).map(Settings::of).unwrap_or_default();
        let mut now = match self.settings.changing.get(id) {
            Some(change) => row.with(change),
            None => row,
        }
        .named();
        if matches!(subject, Subject::Chat(_)) {
            now.model = now.model.filter(|model| !AUTO.contains(&model.as_str()));
        }
        now
    }

    /// What the person can pick for `subject`. None: this server offers no choice.
    pub fn offer(&self, subject: &Subject) -> Option<Offer> {
        let held = &self.settings;
        if held.models.is_empty() {
            return None;
        }
        let now = self.settings(subject);
        if let Subject::Chat(_) = subject {
            return Some(Offer {
                models: held.models.clone(),
                picked: now.model,
                run: None,
            });
        }
        let answer = self.question(subject).and_then(|question| held.starts.get(&question));
        let start = answer.map(|answer| &answer.start);
        let agent = now
            .agent
            .clone()
            .or_else(|| start.and_then(|start| start.agent.value.clone()))
            .unwrap_or_default();
        let new = matches!(subject, Subject::NewCode(_));
        let fits = |entry: &&AgentModels| {
            new || entry.agent == agent
                || [&entry.agent, &agent]
                    .iter()
                    .all(|agent| SWITCH.contains(&agent.as_str()))
        };
        let agents: Vec<AgentModels> = held.agents.iter().filter(fits).cloned().collect();
        let own = held.agents.iter().find(|entry| entry.agent == agent);
        let default = || {
            own?.models
                .iter()
                .find(|model| model.default)
                .map(|model| model.id.clone())
        };
        let picked = now
            .model
            .clone()
            .or_else(|| start.and_then(|start| start.model.value.clone()))
            .map(|model| self.listed_model(&agent, &model).unwrap_or(model))
            .or_else(default);
        let choices = answer.map(|answer| answer.choices.clone()).unwrap_or_default();
        // A pick for a new session that does not go with its model now waits until the model is one that takes it.
        let offered = |value: &String, list: &[nexus_protocol::start::Choice]| {
            !new || list.iter().any(|choice| choice.value == *value)
        };
        let effort = now.effort.filter(|effort| offered(effort, &choices.effort));
        let mode = now.mode.filter(|mode| offered(mode, &choices.mode));
        let usual = start.and_then(|start| start.mode.value.clone());
        Some(Offer {
            models: model_menu::choices_by_agent(&agents),
            picked,
            run: Some(Run {
                agent,
                efforts: choices.effort,
                effort,
                modes: choices.mode,
                mode: mode.or_else(|| usual.clone()),
                usual_mode: usual,
            }),
        })
    }

    /// Asks for the efforts and the modes that go with `subject`, once.
    pub fn ask_choices(&mut self, subject: &Subject, cx: &mut Context<Self>) {
        let (Some(question), Some(client)) = (self.question(subject), &self.client) else {
            return;
        };
        if self.settings.models.is_empty() || !self.settings.asked.insert(question.clone()) {
            return;
        }
        let client = client.clone();
        let answer = change::<ResolveSessionStart>(&client, question.clone().intent());
        cx.spawn(async move |this, cx| {
            let mut answer = answer.await;
            if matches!(answer, Err(CallError::Refused(_))) && question.model.is_some() {
                // A session can run a model that a new one may not have. Its agent's modes are still there to pick.
                let agent = Question {
                    model: None,
                    ..question.clone()
                };
                answer = change::<ResolveSessionStart>(&client, agent.intent())
                    .await
                    .map(|mut answer| {
                        answer.start.model.value = question.model.clone();
                        answer.choices.effort.clear();
                        answer
                    });
            }
            match answer {
                Ok(answer) => {
                    this.update(cx, |this, cx| {
                        this.settings.starts.insert(question, answer);
                        cx.notify();
                    })
                    .ok();
                }
                // The models show without. A start that the server refuses says why when it is sent.
                Err(error) => log::warn!("the choices of a start: {error}"),
            }
        })
        .detach();
    }

    /// Changes `subject`'s settings: at once for a new session, else through the server.
    pub fn configure(&mut self, subject: &Subject, change: Settings, cx: &mut Context<Self>) {
        cx.notify();
        match subject {
            Subject::Chat(None) => self.settings.next.model = change.named().model,
            Subject::NewCode(_) => {
                let code = std::mem::take(&mut self.settings.next.code);
                self.settings.next.code = code.with(&change).named();
            }
            Subject::Chat(Some(id)) | Subject::Code(id) => self.configure_open(id.clone(), subject, change, cx),
        }
    }

    fn configure_open(&mut self, id: String, subject: &Subject, mut asked: Settings, cx: &mut Context<Self>) {
        let was = self.settings(subject);
        asked.agent = asked.agent.filter(|agent| was.agent.as_ref() != Some(agent));
        if asked.agent.is_some() {
            // The other agent starts with its own default.
            asked.effort.get_or_insert_default();
        }
        let Some(client) = self.client.clone() else { return };
        self.trouble = None;
        let changing = self.settings.changing.remove(&id).unwrap_or_default();
        self.settings.changing.insert(id.clone(), changing.with(&asked));
        // Another model may not take the effort: it then goes back to its default.
        let check = asked.model.is_some() && asked.effort.is_none() && was.effort.is_some();
        let question = check.then(|| self.question(subject)).flatten();
        let subject = subject.clone();
        cx.spawn(async move |this, cx| {
            let mut args = ConfigureSessionArgs {
                session: id.clone(),
                agent: asked.agent.clone(),
                model: asked.model.clone(),
                effort: asked.effort.clone(),
                mode: asked.mode.clone(),
                idempotency_key: Client::new_key(),
                ..ConfigureSessionArgs::default()
            };
            if let Some(question) = question
                && let Ok(answer) = change::<ResolveSessionStart>(&client, question.intent()).await
            {
                // The person may have picked another effort since.
                let now = this
                    .read_with(cx, |this, _| this.settings(&subject).effort)
                    .ok()
                    .flatten();
                let takes = |effort: &String| answer.choices.effort.iter().any(|choice| choice.value == *effort);
                args.effort = now.filter(|effort| !takes(effort)).map(|_| String::new());
            }
            let answer = change::<ConfigureSession>(&client, args).await;
            this.update(cx, |this, cx| {
                // The person may have changed one of them again since.
                let left = this.settings.changing.remove(&id).unwrap_or_default().without(&asked);
                if left != Settings::default() {
                    this.settings.changing.insert(id.clone(), left);
                }
                match answer {
                    Ok(answer) => {
                        let newer = |row: &SessionRow| if row.id == id { answer.row.clone() } else { row.clone() };
                        this.rows = this.rows.iter().map(newer).collect();
                        this.started = this.started.iter().map(newer).collect();
                    }
                    Err(error) => this.trouble = Some(notice::refused(&error).into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// What the next new Code session in `project` starts with: what the composer shows of the person's picks.
    pub fn new_settings(&self, project: &str) -> Settings {
        let subject = Subject::NewCode(project.to_owned());
        let picked = self.settings(&subject);
        let Some(run) = self.offer(&subject).and_then(|offer| offer.run) else {
            return picked;
        };
        Settings {
            effort: run.effort,
            // Before the server's list came, a mode still goes: the server refuses one that the agent does not have.
            mode: picked
                .mode
                .filter(|mode| run.modes.is_empty() || run.mode.as_ref() == Some(mode)),
            ..picked
        }
    }

    /// The model `named` in the list of `agent`: a session can say it without its maker.
    fn listed_model(&self, agent: &str, named: &str) -> Option<String> {
        let last = |id: &str| id.rsplit('/').next().unwrap_or(id).to_owned();
        let own = self.settings.agents.iter().find(|entry| entry.agent == agent)?;
        let is = |id: &str| id == named || last(id) == last(named);
        own.models
            .iter()
            .find(|model| is(&model.id))
            .map(|model| model.id.clone())
    }

    fn question(&self, subject: &Subject) -> Option<Question> {
        let project = match subject {
            Subject::Chat(_) => return None,
            // One without a project has what a start without one has, when the server offers that.
            Subject::Code(id) => match self.row(id)?.project.clone() {
                None if !self.starts_without_project() => return None,
                project => project.unwrap_or_default(),
            },
            Subject::NewCode(project) => project.clone(),
        };
        let Settings { agent, model, .. } = self.settings(subject);
        let listed = |model: String| {
            let id = agent.as_deref().and_then(|agent| self.listed_model(agent, &model));
            id.unwrap_or(model)
        };
        let model = model.map(listed);
        Some(Question { project, agent, model })
    }
}
