//! What to do after a connection ends: the close codes and the waits of `docs/protocol`, "Connections".

use std::time::Duration;

use nexus_protocol::error::{ErrorObject, ErrorType};
use nexus_protocol::hello::Limits;

use crate::hello::{LONGEST, timing};

/// Why a connection ended, or did not open.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct End {
    /// The close code, when the server sent one.
    pub code: Option<u16>,
    /// The error that refused the hello.
    pub error: Option<Box<ErrorObject>>,
}

impl End {
    /// The token no longer signs the person in, whether or not the server has closed the connection yet.
    pub(crate) fn token_over() -> End {
        End {
            code: Some(4001),
            error: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Next {
    /// Connect again after this wait.
    After(Duration),
    /// Wait until the app says to try again.
    Stop,
}

/// How long reconnects may wait, from the limits of a server's hello.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Waits {
    pub(crate) base: Duration,
    pub(crate) max: Duration,
}

impl Default for Waits {
    /// Before the first hello.
    fn default() -> Self {
        Waits {
            base: Duration::from_secs(1),
            max: Duration::from_secs(30),
        }
    }
}

impl From<&Limits> for Waits {
    fn from(limits: &Limits) -> Self {
        let base = timing(limits.reconnect_base_ms, Duration::from_millis(100));
        Waits {
            base,
            max: timing(limits.reconnect_max_ms, base),
        }
    }
}

impl Waits {
    /// The longest wait before try number `tries`, from 0: doubled each time up to the maximum.
    pub(crate) fn cap(&self, tries: u32) -> Duration {
        self.base
            .saturating_mul(1u32.checked_shl(tries).unwrap_or(u32::MAX))
            .min(self.max)
    }
}

/// The waits so far, and whether the next hello needs a new token.
#[derive(Debug, Default)]
pub(crate) struct Reconnect {
    /// From the last hello.
    waits: Waits,
    tries: u32,
    pub(crate) fresh_token: bool,
    /// The server already refused a fresh token.
    refused_fresh: bool,
    /// The server took the last hello.
    helloed: bool,
}

impl Reconnect {
    /// The server took the hello.
    pub(crate) fn accepted(&mut self, limits: &Limits) {
        self.waits = limits.into();
        self.refused_fresh = false;
        self.fresh_token = false;
        self.helloed = true;
    }

    /// The connection was up for `up`, long enough to start the waits over.
    pub(crate) fn was_up(&mut self, up: Duration) {
        if up >= self.waits.max {
            self.tries = 0;
        }
    }

    /// The app asked to try again now.
    pub(crate) fn start_over(&mut self) {
        *self = Reconnect {
            waits: self.waits,
            fresh_token: self.fresh_token,
            ..Reconnect::default()
        };
    }

    /// What to do after `end`. `jitter`, from 0 to 1, picks the wait between nothing and the cap, so apps spread out
    /// after a server restart.
    pub(crate) fn after(&mut self, end: &End, jitter: f64) -> Next {
        let helloed = std::mem::take(&mut self.helloed);
        if let Some(error) = &end.error {
            return match error.kind {
                ErrorType::Authentication if !self.refused_fresh => {
                    self.refused_fresh = true;
                    self.fresh_token = true;
                    Next::After(Duration::ZERO)
                }
                // On top of the server's own wait, so the apps it told the same do not come back together.
                ErrorType::RateLimit | ErrorType::ServerError => {
                    Next::After(retry_after(error).unwrap_or_default().min(LONGEST) + self.wait(jitter))
                }
                _ => Next::Stop,
            };
        }
        // After its hello, a server closes with 1008 when the token no longer signs the person in.
        let token_ended = end.code == Some(4001) || (end.code == Some(1008) && helloed);
        match end.code {
            _ if token_ended => {
                self.fresh_token = true;
                let first = self.tries == 0;
                let wait = self.wait(jitter);
                Next::After(if first { Duration::ZERO } else { wait })
            }
            Some(1000 | 1008) => Next::Stop,
            _ => Next::After(self.wait(jitter)),
        }
    }

    fn wait(&mut self, jitter: f64) -> Duration {
        let cap = self.waits.cap(self.tries);
        self.tries = self.tries.saturating_add(1);
        cap.mul_f64(jitter.clamp(0.0, 1.0))
    }
}

/// `nexus.retryAfterMs`.
pub(crate) fn retry_after(error: &ErrorObject) -> Option<Duration> {
    let ms = error.nexus.as_ref()?.get("retryAfterMs")?.as_u64()?;
    Some(Duration::from_millis(ms))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn code(code: u16) -> End {
        End {
            code: Some(code),
            error: None,
        }
    }

    fn refusal(code: &str) -> End {
        End {
            code: Some(1008),
            error: Some(Box::new(ErrorObject::new(code, "Refused."))),
        }
    }

    fn secs(next: Next) -> f64 {
        match next {
            Next::After(wait) => wait.as_secs_f64(),
            Next::Stop => panic!("stopped"),
        }
    }

    /// The caps: a jitter of 1 waits as long as it may.
    const LONGEST_WAIT: f64 = 1.0;

    #[test]
    fn each_wait_is_random_up_to_a_cap_that_doubles() {
        let caps: Vec<f64> = (0..7).map(|tries| Waits::default().cap(tries).as_secs_f64()).collect();
        assert_eq!(caps, [1.0, 2.0, 4.0, 8.0, 16.0, 30.0, 30.0]);
        assert_eq!(Waits::default().cap(u32::MAX), Waits::default().max, "no overflow");
        let mut reconnect = Reconnect::default();
        let waits = [0.0, 0.25, LONGEST_WAIT].map(|jitter| secs(reconnect.after(&End::default(), jitter)));
        assert_eq!(waits, [0.0, 0.5, 4.0], "from nothing to the whole cap");
    }

    #[test]
    fn the_last_hello_sets_the_waits_and_when_they_start_over() {
        let mut reconnect = Reconnect::default();
        assert_eq!(
            secs(reconnect.after(&code(1012), LONGEST_WAIT)),
            1.0,
            "before the first hello"
        );
        reconnect.accepted(&Limits {
            reconnect_base_ms: 3_000,
            reconnect_max_ms: 10_000,
            ..Limits::default()
        });
        reconnect.was_up(Duration::from_millis(9_999));
        assert_eq!(
            secs(reconnect.after(&code(1012), LONGEST_WAIT)),
            6.0,
            "too short to start over"
        );
        assert_eq!(secs(reconnect.after(&code(1012), LONGEST_WAIT)), 10.0);
        reconnect.was_up(Duration::from_secs(10));
        assert_eq!(secs(reconnect.after(&code(1012), LONGEST_WAIT)), 3.0);
        reconnect.start_over();
        assert_eq!(
            secs(reconnect.after(&code(1012), LONGEST_WAIT)),
            3.0,
            "the app's retry keeps the limits"
        );
    }

    #[test]
    fn a_server_that_asks_for_no_wait_still_gets_one() {
        let waits = Waits::from(&Limits {
            reconnect_base_ms: 0,
            reconnect_max_ms: 0,
            ..Limits::default()
        });
        assert_eq!(waits.cap(9), Duration::from_millis(100));
    }

    #[test]
    fn a_server_that_asks_for_days_gets_ten_minutes() {
        let mut reconnect = Reconnect::default();
        reconnect.accepted(&Limits {
            reconnect_base_ms: u32::MAX,
            reconnect_max_ms: u32::MAX,
            ..Limits::default()
        });
        assert_eq!(secs(reconnect.after(&code(1012), LONGEST_WAIT)), 600.0);
        reconnect.was_up(LONGEST);
        let error = ErrorObject::new("rate_limited", "Too many.").with_detail("retryAfterMs", json!(u64::MAX));
        let end = End {
            code: Some(1008),
            error: Some(Box::new(error)),
        };
        assert_eq!(secs(reconnect.after(&end, 0.0)), 600.0);
    }

    #[test]
    fn each_close_code_does_what_the_spec_says() {
        let after = |end: &End| Reconnect::default().after(end, LONGEST_WAIT);
        for stops in [1000, 1008] {
            assert_eq!(after(&code(stops)), Next::Stop, "{stops}");
        }
        for reconnects in [1001, 1009, 1011, 1012, 1013] {
            assert_eq!(secs(after(&code(reconnects))), 1.0, "{reconnects}");
        }
        let mut reconnect = Reconnect::default();
        assert_eq!(secs(reconnect.after(&code(4001), LONGEST_WAIT)), 0.0);
        assert!(reconnect.fresh_token);
        assert_eq!(
            secs(reconnect.after(&code(4001), LONGEST_WAIT)),
            2.0,
            "a server that keeps saying 4001 does not get a storm of connections"
        );
    }

    #[test]
    fn a_token_withdrawn_after_the_hello_gets_a_new_one() {
        let mut reconnect = Reconnect::default();
        reconnect.accepted(&Limits::default());
        assert_eq!(secs(reconnect.after(&code(1008), LONGEST_WAIT)), 0.0);
        assert!(reconnect.fresh_token);
        assert_eq!(reconnect.after(&code(1008), LONGEST_WAIT), Next::Stop, "no hello since");

        reconnect.accepted(&Limits::default());
        assert!(
            secs(reconnect.after(&code(1008), LONGEST_WAIT)) > 0.0,
            "a server that keeps closing does not get a storm of connections"
        );
    }

    #[test]
    fn a_refused_token_gets_one_new_token_then_stops() {
        let mut reconnect = Reconnect::default();
        assert_eq!(secs(reconnect.after(&refusal("invalid_token"), LONGEST_WAIT)), 0.0);
        assert!(reconnect.fresh_token);
        assert_eq!(reconnect.after(&refusal("invalid_token"), LONGEST_WAIT), Next::Stop);
        assert_eq!(
            Reconnect::default().after(&refusal("protocol_unsupported"), LONGEST_WAIT),
            Next::Stop
        );
    }

    #[test]
    fn a_rate_limited_hello_waits_at_least_as_long_as_the_server_says() {
        let error = ErrorObject::new("rate_limited", "Too many.").with_detail("retryAfterMs", json!(45_000));
        let end = End {
            code: Some(1008),
            error: Some(Box::new(error)),
        };
        assert_eq!(secs(Reconnect::default().after(&end, 0.0)), 45.0);
        assert_eq!(secs(Reconnect::default().after(&end, LONGEST_WAIT)), 46.0);
    }
}
