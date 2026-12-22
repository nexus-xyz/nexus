//! What an app reads of the checks of a fan-out (`wb_verify_state`), and the calls that start and stop them
//! (`wb_verify_check`, `wb_verify_stop`). Part 4 of #2010: the compare card in the desktop app calls them.
//!
//! The state is the machine's ([`crate::verify`]), worded as the card shows it. The pure rule is [`word_of`].

use serde::{Deserialize, Serialize};

use crate::verify::{Outcome, Reason};
use crate::{Result, Workbench};

/// Where an attempt's check is, as the card says it. A verdict on an older commit than the head is [`Stale`], whatever
/// its outcome.
///
/// [`Stale`]: CheckWord::Stale
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CheckWord {
    NeverChecked,
    Waiting,
    Checking,
    Passed,
    Failed,
    CouldNotRun,
    Stopped,
    Stale,
}

impl CheckWord {
    /// The word as the card and the judge's prompt say it.
    pub fn label(self) -> &'static str {
        match self {
            CheckWord::NeverChecked => "Not checked",
            CheckWord::Waiting => "Waiting",
            CheckWord::Checking => "Checking",
            CheckWord::Passed => "Passed",
            CheckWord::Failed => "Failed",
            CheckWord::CouldNotRun => "Could not run",
            CheckWord::Stopped => "Stopped",
            CheckWord::Stale => "Stale",
        }
    }
}

/// One attempt's check, as `wb_verify_state` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptCheck {
    pub thread_id: String,
    pub word: CheckWord,
    /// The commit the last finished check ran on.
    pub tested_commit: Option<String>,
    /// The commit the branch is at now. None when the attempt has no commit yet.
    pub head: Option<String>,
    /// Why "Keep this one" asks first. None: the attempt has a fresh pass.
    pub reason: Option<Reason>,
    /// The judge's recommendation, on the attempt it picked, while every attempt is still at the commit the judge read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended: Option<crate::verify_judge::JudgePick>,
}

/// The word for an attempt. `running`: its check runs now. `pending`: a check of it waits or runs. `verdict`: how the
/// last finished check ended, and the commit it ran on. `head`: the commit the branch is at now.
pub fn word_of(running: bool, pending: bool, verdict: Option<(Outcome, &str)>, head: Option<&str>) -> CheckWord {
    if running {
        return CheckWord::Checking;
    }
    if pending {
        return CheckWord::Waiting;
    }
    match verdict {
        None => CheckWord::NeverChecked,
        Some((_, tested)) if head.is_some_and(|head| head != tested) => CheckWord::Stale,
        Some((Outcome::Passed, _)) => CheckWord::Passed,
        Some((Outcome::Failed, _)) => CheckWord::Failed,
        Some((Outcome::CouldNotRun, _)) => CheckWord::CouldNotRun,
        Some((Outcome::Stopped, _)) => CheckWord::Stopped,
    }
}

/// A check that did not start, as `wb_verify_check` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckFailure {
    pub thread_id: String,
    pub error: String,
}

impl Workbench {
    /// The checks of attempts `threads`, in the order given. An attempt that cannot be read is left out.
    pub async fn verify_state(&self, threads: &[String]) -> Vec<AttemptCheck> {
        let mut found = Vec::with_capacity(threads.len());
        // The judge's pick of each fan-out, while its attempts are still at the commits the judge read.
        let picks = self.fresh_picks(threads).await;
        for thread in threads {
            let view = match self.check_view(thread).await {
                Ok(view) => view,
                Err(error) => {
                    eprintln!("nexus-workbench: {thread}: {error}");
                    continue;
                }
            };
            let verdict = view
                .attempt
                .as_ref()
                .and_then(|attempt| attempt.verdict.as_ref())
                .map(|verdict| (verdict.outcome, verdict.commit.as_str()));
            found.push(AttemptCheck {
                thread_id: thread.clone(),
                word: word_of(view.running, view.pending, verdict, view.head.as_deref()),
                tested_commit: verdict.map(|(_, commit)| commit.to_string()),
                head: view.head.clone(),
                reason: view.reason,
                recommended: picks.get(thread).cloned(),
            });
        }
        found
    }

    /// Queues the project's command `script_id` on each of `threads` ([`Workbench::check_attempt`]: refused while
    /// verified fan-out is off). One that cannot start is named in the answer, and the others still start.
    pub async fn verify_check(&self, threads: &[String], script_id: &str) -> Result<Vec<CheckFailure>> {
        let mut failures = Vec::new();
        for thread in threads {
            if let Err(error) = self.check_attempt(thread, script_id).await {
                failures.push(CheckFailure {
                    thread_id: thread.clone(),
                    error,
                });
            }
        }
        Ok(failures)
    }

    /// Stops the check of each of `threads`, whether it waits or runs.
    pub async fn verify_stop(&self, threads: &[String]) -> Result<()> {
        for thread in threads {
            self.stop_check(thread).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(running: bool, pending: bool, verdict: Option<(Outcome, &str)>, head: Option<&str>) -> CheckWord {
        word_of(running, pending, verdict, head)
    }

    #[test]
    fn a_check_in_flight_hides_the_last_verdict() {
        let old = Some((Outcome::Passed, "a"));
        assert_eq!(word(true, true, old, Some("a")), CheckWord::Checking);
        assert_eq!(word(false, true, old, Some("a")), CheckWord::Waiting);
    }

    #[test]
    fn a_verdict_on_an_older_commit_is_stale_whatever_it_said() {
        for outcome in [Outcome::Passed, Outcome::Failed, Outcome::CouldNotRun, Outcome::Stopped] {
            assert_eq!(word(false, false, Some((outcome, "a")), Some("b")), CheckWord::Stale);
        }
    }

    #[test]
    fn a_verdict_on_the_head_says_how_it_ended() {
        let on_head = |outcome| word(false, false, Some((outcome, "a")), Some("a"));
        assert_eq!(on_head(Outcome::Passed), CheckWord::Passed);
        assert_eq!(on_head(Outcome::Failed), CheckWord::Failed);
        assert_eq!(on_head(Outcome::CouldNotRun), CheckWord::CouldNotRun);
        assert_eq!(on_head(Outcome::Stopped), CheckWord::Stopped);
        assert_eq!(word(false, false, None, Some("a")), CheckWord::NeverChecked);
        // No head to compare with: the verdict stands.
        assert_eq!(
            word(false, false, Some((Outcome::Passed, "a")), None),
            CheckWord::Passed
        );
    }
}
