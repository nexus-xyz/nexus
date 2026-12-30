//! A launch's calls to Nexus Gateway: which failure means that Nexus cannot be reached, and how long a launch waits.
//!
//! An agent on the person's own plan does not need Nexus to run. When Nexus cannot be reached, its launch goes on
//! without the tools that need Nexus ([`super::offline`]). Every other launch stops, with a sentence for the person.

use std::future::Future;
use std::time::Duration;

use nexus_client::Error;
use serde_json::Value;

use crate::driver::label;
use crate::event::{SessionAgent, Via};

/// How long a launch on the person's own plan waits for each answer from Nexus. The first call without an answer ends
/// the wait: the launch then goes on without Nexus.
pub const OWN_PLAN_WAIT: Duration = Duration::from_secs(5);

/// The limit for each Gateway call of a launch. None is the client's own limit: a launch that needs Nexus waits as
/// long as it did.
pub fn wait_for(via: Via, can_start_offline: bool) -> Option<Duration> {
    (via == Via::Subscription && can_start_offline).then_some(OWN_PLAN_WAIT)
}

/// Why a launch did not get what it asked of Gateway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// No answer, or a 5xx. The text is for the person and holds no address.
    Unreachable(String),
    /// The organization does not allow sessions on a personal plan.
    PlansOff(String),
    /// Gateway answered, and the launch stops.
    Stopped(String),
}

impl StartError {
    pub fn text(&self) -> &str {
        match self {
            Self::Unreachable(text) | Self::PlansOff(text) | Self::Stopped(text) => text,
        }
    }
}

impl std::ops::Deref for StartError {
    type Target = str;

    fn deref(&self) -> &str {
        self.text()
    }
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text())
    }
}

impl From<String> for StartError {
    fn from(text: String) -> Self {
        Self::Stopped(text)
    }
}

impl From<&str> for StartError {
    fn from(text: &str) -> Self {
        Self::Stopped(text.into())
    }
}

impl From<StartError> for String {
    fn from(error: StartError) -> Self {
        match error {
            StartError::Unreachable(text) | StartError::PlansOff(text) | StartError::Stopped(text) => text,
        }
    }
}

/// Runs one Gateway call of `agent`'s launch. No answer within `limit`, a transport failure and a 5xx are
/// [`StartError::Unreachable`]. Any other answer goes to the caller. The log keeps the failure's own words.
pub(super) async fn call(
    agent: SessionAgent,
    limit: Option<Duration>,
    call: impl Future<Output = nexus_client::Result<Value>>,
) -> Result<nexus_client::Result<Value>, StartError> {
    let answer = match limit {
        Some(limit) => tokio::time::timeout(limit, call)
            .await
            .unwrap_or_else(|_| Err(nexus_client::Transport::Timeout.into())),
        None => call.await,
    };
    match answer {
        Err(error) if error.is_unreachable() => {
            let agent_name = label(agent);
            eprintln!("nexus-workbench: error: {agent_name}: {error}");
            Err(StartError::Unreachable(unreachable_text(agent_name, &error)))
        }
        answer => Ok(answer),
    }
}

fn unreachable_text(agent: &str, error: &Error) -> String {
    // Planned maintenance says when to try again.
    if let Error::Core(core) = error
        && let Some(paused) = core.cutover_paused_message()
    {
        return paused;
    }
    format!("Nexus can't be reached, so {agent} can't start. Check your connection, then try again.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_client::Transport;
    use serde_json::json;

    fn core(status: u16) -> Error {
        nexus_client::error::failed_answer_after(status, "{}", None).into()
    }

    #[tokio::test]
    async fn only_no_answer_and_a_5xx_mean_that_nexus_cannot_be_reached() {
        for error in [
            Transport::Unreachable("tcp connect to 10.0.0.1:443".into()).into(),
            Transport::Timeout.into(),
            Transport::Other("a sign-in page of the network".into()).into(),
            core(500),
            core(502),
            core(503),
        ] {
            let failed = call(SessionAgent::Claude, None, async { Err(error) }).await;
            let Err(StartError::Unreachable(text)) = failed else {
                panic!("unreachable: {failed:?}");
            };
            assert_eq!(
                text,
                "Nexus can't be reached, so Claude Code can't start. Check your connection, then try again."
            );
        }
        for status in [401, 403, 404, 429] {
            let answered = call(SessionAgent::Claude, None, async { Err(core(status)) }).await;
            assert!(matches!(answered, Ok(Err(_))), "{status}");
        }
        let answered = call(SessionAgent::Claude, None, async { Ok(json!({})) }).await;
        assert_eq!(answered, Ok(Ok(json!({}))));
    }

    #[tokio::test(start_paused = true)]
    async fn a_launch_on_the_own_plan_does_not_wait_long() {
        assert_eq!(wait_for(Via::Nexus, true), None);
        assert_eq!(wait_for(Via::Subscription, false), None);
        let limit = wait_for(Via::Subscription, true);
        let started = tokio::time::Instant::now();
        let failed = call(SessionAgent::Claude, limit, std::future::pending()).await;
        assert!(matches!(failed, Err(StartError::Unreachable(_))));
        assert_eq!(started.elapsed(), OWN_PLAN_WAIT);
    }

    #[test]
    fn maintenance_keeps_its_own_sentence() {
        let body = r#"{"error":{"message":"paused","code":"cutover_paused"}}"#;
        let error = nexus_client::error::failed_answer_after(503, body, Some("120")).into();
        assert_eq!(
            unreachable_text("Codex", &error),
            "Sign-in is paused for maintenance; try again in 2 minutes."
        );
    }
}
