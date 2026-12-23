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

pub(super) enum Next {
    Open,
    Opened(Value),
    Prompt,
}

#[derive(Default)]
pub(super) enum Admission {
    #[default]
    Off,
    Available(Factory),
    Limited {
        checks: Box<dyn Checks>,
        pending: Option<Pending>,
        interrupted: Option<Vec<Out>>,
    },
}

pub(super) struct Pending {
    next: Next,
    until: Instant,
    awaiting: HashMap<u64, Probe>,
    replies: Vec<(Probe, Value)>,
}

impl Admission {
    fn pending(&self) -> Option<&Pending> {
        match self {
            Self::Limited { pending, .. } => pending.as_ref(),
            _ => None,
        }
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        if self.interruption_pending() || self.pending().is_some_and(|pending| pending.awaiting.is_empty()) {
            return Some(Instant::now());
        }
        self.pending().map(|pending| pending.until)
    }

    pub(super) fn interruption_pending(&self) -> bool {
        matches!(
            self,
            Self::Limited {
                interrupted: Some(_),
                ..
            }
        )
    }

    pub(super) fn defer_interrupt(&mut self, out: Vec<Out>) -> Vec<Out> {
        if let Self::Limited { interrupted, .. } = self {
            *interrupted = Some(out);
        }
        vec![Out::ProtocolWake]
    }

    fn take_interrupt(&mut self) -> Option<Vec<Out>> {
        match self {
            Self::Limited { interrupted, .. } => interrupted.take(),
            _ => None,
        }
    }

    pub(super) fn limit(
        &mut self,
        root: PathBuf,
        spawn: &mut Spawn,
        instructions: Option<&Path>,
    ) -> Result<Option<tempfile::TempDir>, String> {
        let Self::Available(factory) = self else {
            return Ok(None);
        };
        let (checks, directory) = factory(root, spawn, instructions)?;
        *self = Self::Limited {
            checks,
            pending: None,
            interrupted: None,
        };
        Ok(Some(directory))
    }

    pub(super) fn opening(&self) -> bool {
        self.pending()
            .is_some_and(|pending| matches!(pending.next, Next::Opened(_)))
    }
}

impl Driver {
    pub fn with_project_admission(mut self, factory: Factory) -> Self {
        self.admission = Admission::Available(factory);
        self
    }

    pub(super) fn admit_project_settings(&mut self, next: Next) -> Vec<Out> {
        let probes = match &self.admission {
            Admission::Limited {
                pending: None, checks, ..
            } => checks.probes(),
            Admission::Limited { pending: Some(_), .. } => return Vec::new(),
            _ => return self.after_admission(next),
        };
        if probes.is_empty() {
            return self.finish_admission(next, &[]);
        }

        let until = Instant::now() + DEADLINE;
        let mut pending = Pending {
            next,
            until,
            awaiting: HashMap::new(),
            replies: Vec::new(),
        };
        let mut requests: Vec<_> = probes
            .into_iter()
            .map(|probe| {
                let out = self.request(Asked::Admission, probe.method, probe.params.clone());
                pending.awaiting.insert(self.next_rpc, probe);
                out
            })
            .collect();
        if matches!(pending.next, Next::Prompt) {
            requests.push(Out::ProtocolWake);
        }
        if let Admission::Limited { pending: slot, .. } = &mut self.admission {
            *slot = Some(pending);
        }
        requests
    }

    pub(super) fn admission_reply(&mut self, id: u64, result: Option<Value>) -> Vec<Out> {
        let Admission::Limited {
            pending: Some(pending), ..
        } = &mut self.admission
        else {
            return Vec::new();
        };
        if let Some(probe) = pending.awaiting.remove(&id)
            && Instant::now() < pending.until
            && let Some(result) = result
        {
            pending.replies.push((probe, result));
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
        let Some(pending) = self.admission.pending() else {
            return false;
        };
        if matches!(pending.next, Next::Prompt) {
            self.take_admission();
        }
        true
    }

    pub(super) fn finish_interrupted_admission(&mut self) -> Option<Vec<Out>> {
        let mut out = self.admission.take_interrupt()?;
        if !self.closed {
            self.running = false;
            if let Some((text, images)) = self.waiting.pop_front() {
                out.extend(self.prompt(text, images));
            }
        }
        Some(out)
    }

    fn take_admission(&mut self) -> Option<Pending> {
        let Admission::Limited { pending, .. } = &mut self.admission else {
            return None;
        };
        let pending = pending.take()?;
        for id in pending.awaiting.keys() {
            self.asked.remove(id);
        }
        Some(pending)
    }

    fn complete_admission(&mut self) -> Vec<Out> {
        let Some(pending) = self.take_admission() else {
            return Vec::new();
        };
        self.finish_admission(pending.next, &pending.replies)
    }

    fn finish_admission(&mut self, next: Next, replies: &[(Probe, Value)]) -> Vec<Out> {
        if let Admission::Limited { checks, .. } = &self.admission
            && let Err(text) = checks.admit(replies)
        {
            self.closed = true;
            self.session = None;
            self.deferred = None;
            self.waiting.clear();
            return vec![Out::Event(WbEvent::Error { text, detail: None }), Out::Terminate];
        }
        self.after_admission(next)
    }

    fn after_admission(&mut self, next: Next) -> Vec<Out> {
        match next {
            Next::Open => vec![self.send_open()],
            Next::Opened(result) => self.opened(&result),
            Next::Prompt => self.send_checked_deferred(),
        }
    }
}
