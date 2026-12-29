//! What a session rests on and works with, as a cloud machine tells it to Gateway: Gateway then has it for every app,
//! also while the machine sleeps. The same facts as in a [`SessionRow`](nexus_protocol::rows::SessionRow), with times
//! in epoch milliseconds.

use serde::Serialize;

use super::background;
use crate::event::{BackgroundKind, Wake};
use crate::store::ThreadRecord;
use crate::{Result, Workbench, driver, titler};

/// The longest title of a command that is told, in characters.
const TITLE: usize = 200;

/// One session's facts. A null says that there is none.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionFacts {
    pub thread_id: String,
    mode: &'static str,
    /// None: the model's default.
    effort: Option<&'static str>,
    /// None: the session cannot have fast mode.
    fast: Option<bool>,
    limited: Option<LimitFact>,
    background: Option<BackgroundFact>,
    wake: Option<Wake>,
    #[serde(skip_serializing_if = "Option::is_none")]
    handoff_from: Option<HandoffFact>,
    /// Left out while the session is not settled: the store does not say since when.
    #[serde(skip_serializing_if = "Option::is_none")]
    settled: Option<SettledFact>,
    /// What a model called the session. Left out for any other title.
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<TitleFact>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct TitleFact {
    is: String,
    /// Of the first message. Gateway replaces only the title that it made from this line.
    first_line: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct LimitFact {
    /// When the limit stopped the turn.
    at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    resets_at: Option<i64>,
    /// This computer continues the session at the reset.
    scheduled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct BackgroundFact {
    waits: bool,
    waiting: u32,
    running: u32,
    work: Vec<WorkFact>,
    sessions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkFact {
    kind: &'static str,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    started_at: Option<i64>,
    waits: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct HandoffFact {
    thread_id: String,
    title: String,
    agent: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct SettledFact {
    is: bool,
    at: i64,
}

impl Workbench {
    /// The facts of the sessions `ids`, or of every session here. A side chat has none: it is part of another session.
    pub fn session_facts(&self, ids: Option<&[String]>) -> Result<Vec<SessionFacts>> {
        let records = match ids {
            Some(ids) => {
                let mut records = Vec::new();
                for id in ids {
                    records.extend(self.held_session(id)?);
                }
                records
            }
            None => {
                let mut records = self.reader().threads(&self.config().scope)?;
                let viewer = self.viewer();
                records.retain(|record| self.sees(&viewer, &record.scope));
                records
            }
        };
        let records = records.into_iter().filter(|record| !record.summary.side_chat);
        records.map(|record| self.facts_of(record)).collect()
    }

    fn facts_of(&self, record: ThreadRecord) -> Result<SessionFacts> {
        let title = titler::given(self, &record)?;
        let summary = record.summary;
        let limited = match summary.limited {
            Some(stop) => Some(LimitFact {
                // The turn that the limit stopped is the last one.
                at: self
                    .reader()
                    .turn_mark(&summary.id, i64::MAX)?
                    .map_or(summary.updated_at, |mark| mark.at),
                resets_at: stop.resets_at,
                scheduled: stop.scheduled,
            }),
            None => None,
        };
        let running = self.running_work(&summary.id);
        let work = running.listed.iter().map(|work| WorkFact {
            kind: match work.kind {
                BackgroundKind::Agent => "agent",
                BackgroundKind::Shell => "shell",
            },
            title: work.title.chars().take(TITLE).collect(),
            started_at: work.started_at,
            waits: work.waits,
        });
        let work = work.collect();
        let background = background(summary.status.busy(), running, self.waits_on(&summary.id));
        Ok(SessionFacts {
            mode: summary.permission_mode.as_str(),
            effort: summary.effort.map(|effort| effort.as_str()),
            fast: driver::fast_allowed(summary.agent, summary.via).then_some(summary.fast),
            limited,
            background: background.map(|rests| BackgroundFact {
                waits: rests.waits,
                waiting: rests.waiting,
                running: rests.running,
                work,
                sessions: rests.sessions,
            }),
            wake: self.wake_of(&summary.id),
            handoff_from: summary.handoff_from.map(|from| HandoffFact {
                thread_id: from.thread_id,
                title: from.title,
                agent: from.agent.as_str(),
            }),
            title: title.map(|(is, first_line)| TitleFact { is, first_line }),
            settled: summary.aside.settled_at.map(|at| SettledFact { is: true, at }),
            thread_id: summary.id,
        })
    }
}
