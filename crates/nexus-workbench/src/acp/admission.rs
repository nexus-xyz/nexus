use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::Value;
use tokio::time::Instant;

use super::{Asked, Driver, Out, WbEvent};
use crate::process::Spawn;

const DEADLINE: Duration = Duration::from_secs(5);

pub type Factory = fn(PathBuf, &mut Spawn, Option<&Path>) -> Result<(Box<dyn Checks>, tempfile::TempDir), String>;

#[derive(PartialEq, Eq)]
pub struct Probe {
    pub method: &'static str,
    pub params: Value,
}

pub trait Checks: Send {
    fn probes(&self) -> Vec<Probe>;

    fn admit(&self, replies: &[(Probe, Value)]) -> Result<(), String>;
}

#[derive(Clone, Copy)]
pub struct FirstPromptCheck {
    pub method: &'static str,
    pub decide: fn(Option<&Value>) -> Result<(), String>,
}

pub(super) enum Next {
    Open,
    Opened(Value),
    Prompt,
    CheckedPrompt(FirstPromptCheck),
}

#[derive(Default)]
pub(super) struct Admission {
    project: Option<Project>,
    first_prompt: Option<FirstPromptCheck>,
    pending: Option<Pending>,
    interrupted: Option<Vec<Out>>,
}

enum Project {
    Available(Factory),
    Limited(Box<dyn Checks>),
}

struct Pending {
    next: Next,
    until: Instant,
    awaiting: HashMap<u64, Probe>,
    replies: Vec<(Probe, Value)>,
    decision: Option<Result<(), String>>,
}

impl Admission {
    pub(super) fn checks_first_prompt(&self) -> bool {
        self.first_prompt.is_some()
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        let pending = self.pending.as_ref();
        if self.interruption_pending() || pending.is_some_and(|pending| pending.awaiting.is_empty()) {
            return Some(Instant::now());
        }
        pending.map(|pending| pending.until)
    }

    pub(super) fn interruption_pending(&self) -> bool {
        self.interrupted.is_some()
    }

    pub(super) fn defer_interrupt(&mut self, out: Vec<Out>) -> Vec<Out> {
        self.interrupted = Some(out);
        vec![Out::ProtocolWake]
    }

    pub(super) fn limit(
        &mut self,
        root: PathBuf,
        spawn: &mut Spawn,
        instructions: Option<&Path>,
    ) -> Result<Option<tempfile::TempDir>, String> {
        let Some(Project::Available(factory)) = &self.project else {
            return Ok(None);
        };
        let (checks, directory) = factory(root, spawn, instructions)?;
        self.project = Some(Project::Limited(checks));
        Ok(Some(directory))
    }

    pub(super) fn opening(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| matches!(pending.next, Next::Opened(_)))
    }
}

impl Driver {
    pub fn with_project_admission(mut self, factory: Factory) -> Self {
        self.admission.project = Some(Project::Available(factory));
        self
    }

    pub fn with_first_prompt_check(mut self, check: FirstPromptCheck) -> Self {
        self.admission.first_prompt = Some(check);
        self
    }

    pub(super) fn admit_prompt(&mut self) -> Vec<Out> {
        if self.admission.pending.is_some() {
            return Vec::new();
        }
        let Some((check, session)) = self.admission.first_prompt.zip(self.session.as_deref()) else {
            return self.admit_project_settings(Next::Prompt);
        };
        let probe = Probe {
            method: check.method,
            params: serde_json::json!({ "sessionId": session }),
        };
        self.request_admission(Next::CheckedPrompt(check), vec![probe])
    }

    pub(super) fn admit_project_settings(&mut self, next: Next) -> Vec<Out> {
        if self.admission.pending.is_some() {
            return Vec::new();
        }
        let Some(Project::Limited(checks)) = &self.admission.project else {
            return self.after_admission(next);
        };
        let probes = checks.probes();
        if probes.is_empty() {
            return self.finish_admission(next, checks.admit(&[]));
        }
        self.request_admission(next, probes)
    }

    fn request_admission(&mut self, next: Next, probes: Vec<Probe>) -> Vec<Out> {
        let until = Instant::now() + DEADLINE;
        let mut pending = Pending {
            next,
            until,
            awaiting: HashMap::new(),
            replies: Vec::new(),
            decision: None,
        };
        let mut requests: Vec<_> = probes
            .into_iter()
            .map(|probe| {
                let out = self.request(Asked::Admission, probe.method, probe.params.clone());
                pending.awaiting.insert(self.next_rpc, probe);
                out
            })
            .collect();
        if matches!(pending.next, Next::Prompt | Next::CheckedPrompt(_)) {
            requests.push(Out::ProtocolWake);
        }
        self.admission.pending = Some(pending);
        requests
    }

    pub(super) fn admission_reply(&mut self, id: u64, result: Option<Value>) -> Vec<Out> {
        let Some(pending) = self.admission.pending.as_mut() else {
            return Vec::new();
        };
        if let Some(probe) = pending.awaiting.remove(&id) {
            if let Next::CheckedPrompt(check) = &pending.next {
                pending.decision = Some((check.decide)(result.as_ref()));
            } else if Instant::now() < pending.until
                && let Some(result) = result
            {
                pending.replies.push((probe, result));
            }
        }
        let ready = pending.awaiting.is_empty() || Instant::now() >= pending.until;
        if ready && !self.admission.interruption_pending() {
            self.complete_admission()
        } else {
            Vec::new()
        }
    }

    pub(super) fn admission_timeout(&mut self) -> Option<Vec<Out>> {
        self.admission
            .deadline()
            .filter(|until| Instant::now() >= *until)
            .map(|_| self.complete_admission())
    }

    pub(super) fn interrupt_admission(&mut self) -> bool {
        let Some(pending) = self.admission.pending.as_ref() else {
            return false;
        };
        if matches!(pending.next, Next::Prompt | Next::CheckedPrompt(_)) {
            self.take_admission();
        }
        true
    }

    pub(super) fn finish_interrupted_admission(&mut self) -> Option<Vec<Out>> {
        let mut out = self.admission.interrupted.take()?;
        if !self.closed {
            self.running = false;
            if let Some((text, images)) = self.waiting.pop_front() {
                out.extend(self.prompt(text, images));
            }
        }
        Some(out)
    }

    fn take_admission(&mut self) -> Option<Pending> {
        let pending = self.admission.pending.take()?;
        for id in pending.awaiting.keys() {
            self.asked.remove(id);
        }
        Some(pending)
    }

    fn complete_admission(&mut self) -> Vec<Out> {
        let Some(pending) = self.take_admission() else {
            return Vec::new();
        };
        let result = match (&pending.next, &self.admission.project) {
            (Next::CheckedPrompt(check), _) => pending.decision.unwrap_or_else(|| (check.decide)(None)),
            (_, Some(Project::Limited(checks))) => checks.admit(&pending.replies),
            _ => Ok(()),
        };
        self.finish_admission(pending.next, result)
    }

    fn finish_admission(&mut self, next: Next, result: Result<(), String>) -> Vec<Out> {
        if let Err(text) = result {
            self.closed = true;
            self.session = None;
            self.deferred = None;
            self.waiting.clear();
            return vec![
                Out::Event(WbEvent::Error {
                    text,
                    detail: None,
                    code: None,
                }),
                Out::Terminate,
            ];
        }
        self.after_admission(next)
    }

    fn after_admission(&mut self, next: Next) -> Vec<Out> {
        match next {
            Next::Open => vec![self.send_open()],
            Next::Opened(result) => self.opened(&result),
            Next::Prompt => self.send_checked_deferred(),
            Next::CheckedPrompt(_) => {
                self.admission.first_prompt = None;
                self.send_deferred()
            }
        }
    }
}
