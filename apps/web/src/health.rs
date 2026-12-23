//! What the app says while it cannot reach Nexus. The client connects again by itself, so this only finds the words, and
//! says nothing about a drop that ends before a person would notice it.

use std::time::Duration;

use nexus_protocol::error::ErrorType;
use nexus_protocol_client::Status;

use crate::gateway::Failure;
use crate::notice;

/// How long a drop goes unsaid.
const QUIET: Duration = Duration::from_millis(1500);
/// How long the first connection may take, or a try that hangs, before the app says something.
const SLOW: Duration = Duration::from_secs(8);

/// The connection as the app last heard of it. Times come from one clock that only moves forward.
#[derive(Debug, Clone)]
pub struct Health {
    status: Status,
    /// When it last came up or went down, or when the app started.
    since: Duration,
    /// A try failed since it was last up.
    failed: bool,
    /// Why nexus.inc gave no token last time.
    sign_in: Option<Failure>,
    /// Why the server has no room for this tab, in its own words.
    full: Option<String>,
    /// This Gateway has no core protocol yet, or it is switched off.
    unsupported: bool,
    /// The connection came up while the browser said that it is offline. The browser is wrong then.
    wrong_offline: bool,
    /// The chats came at least once. The client asks again by itself for a list that a busy server did not give.
    has_list: bool,
}

impl Health {
    pub fn new(now: Duration) -> Health {
        Health {
            status: Status::Connecting,
            since: now,
            failed: false,
            sign_in: None,
            full: None,
            unsupported: false,
            wrong_offline: false,
            has_list: false,
        }
    }

    /// The connection's news. `online` is the browser's `navigator.onLine` at that moment.
    pub fn status(&mut self, status: Status, online: bool, now: Duration) {
        if self.is_up() != (status == Status::Up) {
            self.since = now;
            if status == Status::Up {
                self.wrong_offline = !online;
            }
        }
        match &status {
            Status::Up => {
                self.failed = false;
                self.sign_in = None;
                self.full = None;
                self.unsupported = false;
            }
            Status::Waiting { error, .. } => {
                self.failed = true;
                let full = error.as_ref().filter(|error| error.kind == ErrorType::RateLimit);
                self.full = full.map(|error| notice::said(error));
            }
            Status::Stopped { .. } => self.failed = true,
            Status::Connecting | Status::Closed => {}
        }
        self.status = status;
    }

    /// nexus.inc gave a token, or said why not.
    pub fn sign_in(&mut self, failure: Option<Failure>) {
        self.sign_in = failure;
    }

    pub fn unsupported(&mut self) {
        self.unsupported = true;
    }

    pub fn listed(&mut self) {
        self.has_list = true;
    }

    pub fn is_up(&self) -> bool {
        self.status == Status::Up
    }

    /// Whether the client gave up, and connects again only when the app asks. An app too old for the server has to
    /// load again instead.
    pub fn gave_up(&self) -> bool {
        matches!(self.status, Status::Stopped { .. }) && !self.outdated()
    }

    fn outdated(&self) -> bool {
        matches!(&self.status, Status::Stopped { error: Some(error), .. } if error.code == "protocol_unsupported")
    }

    /// The sentence to show now. `online` is the browser's `navigator.onLine`.
    pub fn notice(&self, online: bool, now: Duration) -> Option<String> {
        // The server said these two itself, so it can be reached.
        if self.outdated() {
            return Some("Nexus has a new version. Reload this page to keep going.".into());
        }
        if self.unsupported {
            return Some(
                "This server can't open Nexus on the web yet. It opens here by itself once the server can.".into(),
            );
        }
        // The first try is not over yet, so the browser may still be wrong.
        let trying = !self.is_up() && !self.failed && now.saturating_sub(self.since) < SLOW;
        if !online && !self.wrong_offline && !trying {
            return Some("You're offline. Nexus connects again by itself once you're back.".into());
        }
        if self.is_up() {
            let late = !self.has_list && now.saturating_sub(self.since) >= SLOW;
            return late.then(|| "Your sessions are taking a while. Trying again.".into());
        }
        if now.saturating_sub(self.since) < self.patience() {
            return None;
        }
        Some(match (&self.sign_in, &self.full) {
            (Some(failure), _) => format!("{} Trying again.", notice::cause(failure)),
            (None, Some(full)) => full.clone(),
            (None, None) => "Couldn't reach Nexus. Trying again.".into(),
        })
    }

    /// When [`notice`](Self::notice) can change with no news, from `now`.
    pub fn wake_in(&self, now: Duration) -> Option<Duration> {
        if self.is_up() && self.has_list {
            return None;
        }
        let waited = now.saturating_sub(self.since);
        self.patience().checked_sub(waited).filter(|left| !left.is_zero())
    }

    fn patience(&self) -> Duration {
        if self.failed { QUIET } else { SLOW }
    }
}

/// Whether a Gateway that answered a plain GET of the socket's address this way has no core protocol: an older one does
/// not know the address, and one with the protocol switched off says so.
pub fn is_unsupported(status: u16, body: &[u8]) -> bool {
    let code = || {
        let answer: serde_json::Value = serde_json::from_slice(body).ok()?;
        Some(answer.pointer("/error/code")?.as_str()? == "core_socket_off")
    };
    matches!(status, 404 | 501) || (status == 503 && code().unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use nexus_protocol::error::ErrorObject;

    use super::*;

    const fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn waiting() -> Status {
        Status::Waiting {
            code: None,
            error: None,
            retry_in: ms(1000),
        }
    }

    #[test]
    fn a_short_drop_goes_unsaid_and_a_long_one_ends_when_the_connection_is_back() {
        let mut health = Health::new(ms(0));
        assert_eq!(
            health.notice(true, ms(2000)),
            None,
            "the first connection takes a while"
        );
        health.status(Status::Up, true, ms(2500));
        health.listed();
        assert_eq!(health.wake_in(ms(2500)), None);
        health.status(waiting(), true, ms(10_000));
        assert_eq!(health.notice(true, ms(11_000)), None);
        assert_eq!(health.wake_in(ms(11_000)), Some(ms(500)));
        health.status(Status::Connecting, true, ms(11_200));
        assert!(
            health
                .notice(true, ms(11_500))
                .is_some_and(|text| text.starts_with("Couldn't reach"))
        );
        health.status(Status::Up, true, ms(12_000));
        assert_eq!(health.notice(true, ms(12_000)), None);
    }

    #[test]
    fn a_list_that_does_not_come_is_said_and_one_that_came_is_not() {
        let mut health = Health::new(ms(0));
        health.status(Status::Up, true, ms(20_000));
        assert_eq!(
            health.notice(true, ms(20_100)),
            None,
            "a slow connection is not a slow list"
        );
        assert_eq!(health.wake_in(ms(21_000)), Some(ms(7000)));
        assert!(health.notice(true, ms(28_000)).is_some());
        health.listed();
        assert_eq!(health.notice(true, ms(28_000)), None);
    }

    #[test]
    fn a_browser_that_says_offline_is_believed_only_until_the_connection_comes_up() {
        let offline = |text: Option<String>| text.is_some_and(|text| text.starts_with("You're offline"));
        let mut health = Health::new(ms(0));
        assert_eq!(health.notice(false, ms(0)), None, "the first try is not over");
        assert!(offline(health.notice(false, ms(8000))), "it hangs");
        health.status(waiting(), false, ms(300));
        assert!(offline(health.notice(false, ms(300))));
        health.status(Status::Up, false, ms(500));
        health.listed();
        assert_eq!(health.notice(false, ms(600)), None, "the connection works");
        health.status(waiting(), false, ms(5000));
        let lost = health.notice(false, ms(9000));
        assert!(lost.is_some_and(|text| text.starts_with("Couldn't reach")));
        health.status(Status::Up, true, ms(10_000));
        assert!(offline(health.notice(false, ms(11_000))), "the network went away since");
    }

    #[test]
    fn the_reason_shows_when_there_is_one() {
        let mut health = Health::new(ms(0));
        health.status(waiting(), true, ms(0));
        health.sign_in(Some(Failure::Other("Gateway is down".into())));
        assert_eq!(
            health.notice(true, ms(5000)).as_deref(),
            Some("Gateway is down. Trying again.")
        );
        assert!(
            health
                .notice(false, ms(0))
                .is_some_and(|text| text.starts_with("You're offline"))
        );
        health.unsupported();
        assert!(
            health
                .notice(false, ms(0))
                .is_some_and(|text| text.contains("can't open Nexus"))
        );
    }

    #[test]
    fn a_person_with_too_many_tabs_is_told_to_close_one() {
        let words = "You have as many connections open as one person may. Close one.";
        let mut health = Health::new(ms(0));
        health.status(
            Status::Waiting {
                code: Some(1008),
                error: Some(Box::new(ErrorObject::new("rate_limited", words))),
                retry_in: ms(5000),
            },
            true,
            ms(0),
        );
        health.status(Status::Connecting, true, ms(5000));
        assert_eq!(health.notice(true, ms(5000)).as_deref(), Some(words));
        health.status(waiting(), true, ms(6000));
        assert_ne!(
            health.notice(true, ms(6000)).as_deref(),
            Some(words),
            "another reason since"
        );
    }

    #[test]
    fn a_page_too_old_for_the_server_asks_for_a_reload_and_does_not_try_again() {
        let stopped = |code: &str| Status::Stopped {
            code: Some(1008),
            error: Some(Box::new(ErrorObject::new(code, "No."))),
        };
        let mut health = Health::new(ms(0));
        health.status(stopped("protocol_unsupported"), true, ms(0));
        assert!(!health.gave_up());
        assert!(health.notice(true, ms(0)).is_some_and(|text| text.contains("Reload")));
        health.status(stopped("invalid_token"), true, ms(0));
        assert!(health.gave_up());
    }

    #[test]
    fn only_a_gateway_without_the_protocol_is_unsupported() {
        assert!(is_unsupported(404, b"not found"));
        assert!(is_unsupported(
            503,
            br#"{"error":{"code":"core_socket_off","message":"Off."}}"#
        ));
        assert!(!is_unsupported(503, b"<html>busy</html>"));
        assert!(!is_unsupported(426, b""));
    }
}
