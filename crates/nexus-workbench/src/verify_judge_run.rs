//! Runs the judge that [`crate::verify_judge`] describes. Part 5 of #2010: the `compare_sessions` tool calls it.
//!
//! The judge is a session of an agent whose vendor wrote none of the attempts. It starts under the session that asked,
//! in Plan only, in no group, with no worktree and no orchestration ([`Workbench::start_judge`]). It reads the diffs
//! and the verdicts in its prompt, runs nothing and merges nothing. Its session is archived once it answered.
//!
//! The account that pays is the judge agent's own: its login on this computer, as for any subsession of that agent.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use crate::computer::Availability;
use crate::diff_source::DiffSource;
use crate::event::{SessionAgent, ThreadStatus, WbEvent};
use crate::linked::{OrchCode, OrchError};
use crate::verify_judge::{self, Candidate, Entry, JudgePick, Recommendation, Refusal};
use crate::verify_run::fan_out_group;
use crate::{ThreadPatch, Workbench};

/// How long the judge may take before its session is stopped and archived.
pub const JUDGE_LIMIT: Duration = Duration::from_secs(10 * 60);

const POLL: Duration = Duration::from_millis(500);

/// The longest task text, in characters, that the judge's prompt carries.
const MAX_TASK: usize = 4_000;

/// The recommendation of each fan-out, by group. A later judge of a group replaces the earlier one.
#[derive(Default)]
pub(crate) struct Judgments {
    by_group: HashMap<String, Recommendation>,
}

/// What a judge answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    /// The recommended attempt's session id.
    pub attempt: String,
    pub reason: String,
    /// The judge's agent, as people name it.
    pub judge: String,
}

fn refused(refusal: Refusal) -> OrchError {
    let code = match refusal {
        Refusal::TooFewAttempts => OrchCode::BadInput,
        Refusal::NoOtherVendor | Refusal::UnknownAttemptVendor => OrchCode::NoOtherVendor,
    };
    OrchError::new(code, refusal.message())
}

fn failed(message: impl Into<String>) -> OrchError {
    OrchError::new(OrchCode::Failed, message)
}

impl Workbench {
    /// Asks a judge of another vendor to recommend one of `attempts`, subsessions of `parent` that one turn started on
    /// one task. The recommendation is kept for the card until an attempt's head moves.
    ///
    /// Refused: attempts of more than one fan-out, or fewer than two (`bad_input`); no agent of another vendor that
    /// is signed in and on for subsessions (`no_other_vendor`); an attempt with no commit yet (`failed`).
    pub async fn judge_attempts(&self, parent: &str, attempts: &[String]) -> Result<Judged, OrchError> {
        let mut group = None;
        let mut vendors = Vec::with_capacity(attempts.len());
        for id in attempts {
            let summary = self.record(id).map_err(failed)?.summary;
            let own = fan_out_group(&summary);
            if group.is_some() && group != own {
                return Err(OrchError::new(
                    OrchCode::BadInput,
                    "Judge the attempts of one fan-out at a time.",
                ));
            }
            group = own;
            vendors.push(verify_judge::vendor_of(summary.agent, summary.model.as_deref()));
        }
        let group =
            group.ok_or_else(|| OrchError::new(OrchCode::BadInput, "Only attempts of a fan-out have a judge."))?;
        let judge = verify_judge::pick_judge(&vendors, &self.judge_candidates().await?).map_err(refused)?;

        let (heads, entries) = self.judge_entries(attempts).await?;
        let task = self.task_of(&attempts[0]);
        let prompt = verify_judge::prompt(&task, &entries);
        let started = self.start_judge(parent, judge.agent, prompt).await?;
        let reply = self.judge_reply(&started.id).await;
        // The judge's session has served: archive it whatever it answered.
        if let Err(error) = self.update(
            &started.id,
            ThreadPatch {
                archived: Some(true),
                ..ThreadPatch::default()
            },
        ) {
            eprintln!("nexus-workbench: {}: {error}", started.id);
        }
        let labels: Vec<String> = entries.iter().map(|entry| entry.label.clone()).collect();
        let pick = verify_judge::parse_reply(&reply?, &labels)
            .map_err(|why| failed(format!("The judge did not answer with one pick ({why:?}).")))?;
        let attempt = labels
            .iter()
            .position(|label| *label == pick.label)
            .and_then(|ix| attempts.get(ix))
            .cloned()
            .ok_or_else(|| failed("The judge named an attempt that is not one of these."))?;
        let judge_name = crate::harness::harness(judge.agent).label().to_string();
        let pick = JudgePick {
            reason: pick.reason,
            judge: judge_name,
        };
        self.inner
            .judgments
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .by_group
            .insert(
                group,
                Recommendation {
                    evaluated: heads,
                    attempt: attempt.clone(),
                    pick: pick.clone(),
                },
            );
        Ok(Judged {
            attempt,
            reason: pick.reason,
            judge: pick.judge,
        })
    }

    /// The pick of each fan-out among `threads` whose recommendation is fresh, by the picked attempt's session id. A
    /// recommendation is fresh while every attempt it read is at the commit it read.
    pub(crate) async fn fresh_picks(&self, threads: &[String]) -> HashMap<String, JudgePick> {
        let groups: Vec<String> = threads
            .iter()
            .filter_map(|thread| self.record(thread).ok())
            .filter_map(|record| fan_out_group(&record.summary))
            .collect();
        let kept: Vec<(String, Recommendation)> = {
            let judgments = self.inner.judgments.lock().unwrap_or_else(|p| p.into_inner());
            let mut seen = Vec::new();
            for group in groups {
                if seen.iter().all(|(each, _)| *each != group)
                    && let Some(recommendation) = judgments.by_group.get(&group)
                {
                    seen.push((group, recommendation.clone()));
                }
            }
            seen
        };
        let mut picks = HashMap::new();
        for (_, recommendation) in kept {
            let (workbench, ids) = (
                self.clone(),
                recommendation.evaluated.keys().cloned().collect::<Vec<_>>(),
            );
            // Git runs off the async threads, as in `check_view`.
            let Ok(current) = nexus_task::spawn_blocking(move || {
                ids.into_iter()
                    .filter_map(|id| workbench.attempt_head(&id).ok().map(|head| (id, head)))
                    .collect::<BTreeMap<_, _>>()
            })
            .await
            else {
                continue;
            };
            if recommendation.is_fresh(&current) {
                picks.insert(recommendation.attempt, recommendation.pick);
            }
        }
        picks
    }

    /// The agents that may judge: on for subsessions and usable on this computer, each with its own vendor. The agent's
    /// default model is the one that runs, so an agent that runs any vendor's model (the Nexus agent) never judges.
    async fn judge_candidates(&self) -> Result<Vec<Candidate>, OrchError> {
        let allowed = self.config().subsession_agents;
        let agents: Vec<SessionAgent> = SessionAgent::ALL
            .into_iter()
            .filter(|agent| allowed.allows(*agent))
            .collect();
        let profiles = self.available_choice_profiles(&agents);
        let choices = self.inner.host.computer_choices_by_account(agents, profiles).await?;
        Ok(choices
            .agents
            .into_iter()
            .filter(|choice| choice.routes.iter().any(|route| route.state == Availability::Usable))
            .map(|choice| Candidate {
                agent: choice.agent,
                vendor: verify_judge::vendor_of(choice.agent, None),
            })
            .collect())
    }

    /// The head and the prompt entry of each attempt, in order. Every attempt needs a commit.
    async fn judge_entries(&self, attempts: &[String]) -> Result<(BTreeMap<String, String>, Vec<Entry>), OrchError> {
        let states = self.verify_state(attempts).await;
        let mut heads = BTreeMap::new();
        let mut entries = Vec::with_capacity(attempts.len());
        for (ix, id) in attempts.iter().enumerate() {
            let state = states
                .iter()
                .find(|state| state.thread_id == *id)
                .ok_or_else(|| failed(format!("{id} can't be read.")))?;
            let head = state
                .head
                .clone()
                .ok_or_else(|| failed(format!("{id} has no commit yet.")))?;
            let changes = self.diff(id, DiffSource::Branch).await.map_err(failed)?;
            heads.insert(id.clone(), head);
            entries.push(Entry {
                label: verify_judge::label(ix),
                summary: self.summary_of(id),
                verdict: state.word,
                diff: changes.diff,
            });
        }
        Ok((heads, entries))
    }

    /// The first line of the attempt's last answer that is not its own Tests claim: Nexus's verdict replaces it.
    fn summary_of(&self, id: &str) -> Option<String> {
        let text = self.reader().last_text(id, 0, i64::MAX).ok()??;
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with("Tests:"))
            .map(|line| line.chars().take(300).collect())
    }

    /// The task the attempts share: the first message of the first attempt, else its title.
    fn task_of(&self, id: &str) -> String {
        let first = self.reader().events_after(id, 0).ok().and_then(|events| {
            events.into_iter().find_map(|stored| match stored.event {
                WbEvent::User { text, .. } => Some(text),
                _ => None,
            })
        });
        let text = first.unwrap_or_else(|| self.record(id).map(|record| record.summary.title).unwrap_or_default());
        text.chars().take(MAX_TASK).collect()
    }

    /// The judge's last text once its turn ends. A judge that outlives [`JUDGE_LIMIT`] is stopped.
    async fn judge_reply(&self, judge: &str) -> Result<String, OrchError> {
        let deadline = Instant::now() + JUDGE_LIMIT;
        loop {
            let status = self.record(judge).map_err(failed)?.summary.status;
            if !status.busy() {
                if status != ThreadStatus::Idle {
                    let message = match self.turn_error(judge) {
                        Some(error) => format!("The judge's turn failed: {error}"),
                        None => "The judge's turn did not end well.".into(),
                    };
                    return Err(failed(message));
                }
                return self
                    .reader()
                    .last_text(judge, 0, i64::MAX)
                    .ok()
                    .flatten()
                    .ok_or_else(|| failed("The judge gave no answer."));
            }
            if Instant::now() >= deadline {
                if let Err(error) = self.stop_tree(judge, None) {
                    eprintln!("nexus-workbench: {judge}: {error}");
                }
                return Err(failed("The judge did not answer in time."));
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// The last error logged by a failed turn of `id`, if any.
    fn turn_error(&self, id: &str) -> Option<String> {
        self.reader()
            .events_after(id, 0)
            .ok()?
            .into_iter()
            .rev()
            .find_map(|stored| match stored.event {
                WbEvent::TurnEnd { error, .. } => error.filter(|text| !text.trim().is_empty()),
                _ => None,
            })
    }
}
