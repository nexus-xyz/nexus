//! Whether the open connection still lives. The twin of `packages/kit/src/protocol/client/link.ts`.
//!
//! A quiet connection is no dead one: an agent thinks, a large page is on its way. So the client asks, and counts only
//! an answer that does not come. It asks soon when a call waits, and else after the server's own ping is overdue.
//!
//! On a slow line a large frame can take longer than the wait for an answer. That costs one reconnect: the next
//! connection is `patient` until a call was answered, and each one learns how long its line needs.

use std::time::Duration;

use nexus_protocol::envelope::CallId;

/// The app says that the computer woke or the network changed: how long the server then has for a sign of life.
const CHECK: Duration = Duration::from_millis(1_500);
/// A call waits and nothing comes: when to ask for a sign of life. Doubled each time the server gives one.
const PATIENCE: Duration = Duration::from_secs(2);
/// How long it has for that one. On the internet one lost packet can hold a good connection for a second or more.
const ANSWER: Duration = Duration::from_secs(3);
/// A larger frame takes time to leave. Until it left, at this slow rate, nothing can answer.
const LARGE: usize = 16 * 1024;
const LEAVES_PER_MS: u64 = 32;
/// A timer this late means that the computer stood still, and what came meanwhile is not read yet.
const LATE: Duration = Duration::from_secs(1);

/// What a quiet connection needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Due {
    Ping,
    /// No answer to a `ping`, and nothing else since.
    Dead,
}

/// A `ping` that waits for its answer.
#[derive(Debug, Clone, Copy)]
struct Ping {
    id: CallId,
    sent: Duration,
    deadline: Duration,
    /// Since when the client is in a hurry: a call waits, or the app asked. Then anything that comes answers it.
    hurry: Option<Duration>,
}

#[derive(Debug)]
pub(super) struct Pulse {
    /// How often the server pings, which is also how long an answer to our `ping` may take without a hurry.
    pub(super) every: Duration,
    since: Duration,
    /// When the last frame or WebSocket ping came.
    heard: Duration,
    /// When the first of the calls that wait went out.
    asked: Duration,
    /// When the large frames that went out have left.
    left: Duration,
    patience: Duration,
    /// The longest that a `ping` in a hurry waited and something still came.
    slowest: Duration,
    patient: bool,
    ping: Option<Ping>,
}

impl Pulse {
    /// `patient`: a hurry ended the last connection, maybe for nothing.
    pub(super) fn new(every: Duration, now: Duration, patient: bool) -> Self {
        Pulse {
            every,
            since: now,
            heard: now,
            asked: now,
            left: now,
            patience: PATIENCE,
            slowest: Duration::ZERO,
            patient,
            ping: None,
        }
    }

    pub(super) fn heard(&mut self, now: Duration) {
        self.heard = now;
        let Some(hurry) = self.ping.and_then(|ping| ping.hurry) else {
            return;
        };
        self.slowest = self.slowest.max(now.saturating_sub(hurry));
        self.patient = false;
        self.ping = None;
    }

    /// A call goes out, not a `ping`. `first`: no other one waits.
    pub(super) fn sent(&mut self, now: Duration, bytes: usize, first: bool) {
        if first {
            // The calls before it have their answers.
            if self.heard > self.since {
                self.patient = false;
            }
            self.asked = now;
        }
        self.patience = PATIENCE;
        if bytes >= LARGE {
            self.left = self.left.max(now) + Duration::from_millis(bytes as u64 / LEAVES_PER_MS);
        }
        if self.ping.is_some_and(|ping| ping.hurry.is_none()) {
            self.hurry(self.left.max(now) + PATIENCE, ANSWER);
        }
    }

    /// When [`due`](Self::due) has something to say. `waiting`: a call waits for its answer.
    pub(super) fn due_at(&self, waiting: bool) -> Duration {
        if let Some(ping) = self.ping {
            return ping.deadline;
        }
        let overdue = self.heard + self.every.mul_f64(1.25);
        match waiting {
            true => overdue.min(self.heard.max(self.asked).max(self.left) + self.patience),
            false => overdue,
        }
    }

    pub(super) fn due(&self, now: Duration, waiting: bool) -> Option<Due> {
        let late = now.checked_sub(self.due_at(waiting))?;
        let silent = self.ping.is_some_and(|ping| self.heard <= ping.sent);
        Some(if silent && late < LATE { Due::Dead } else { Due::Ping })
    }

    /// `ping` went out as call `id`.
    pub(super) fn pinged(&mut self, id: CallId, now: Duration, waiting: bool) {
        let stood_still = now >= self.due_at(waiting) + LATE;
        self.ping = Some(Ping {
            id,
            sent: now,
            deadline: now + self.every,
            hurry: None,
        });
        if waiting {
            self.patience *= 2;
            self.hurry(now, ANSWER);
        } else if stood_still {
            self.hurry(now, CHECK);
        }
    }

    pub(super) fn answered(&mut self, id: CallId) {
        self.ping.take_if(|ping| ping.id == id);
    }

    /// Whether a `ping` waits for its answer.
    pub(super) fn asks(&self) -> bool {
        self.ping.is_some()
    }

    /// The app thinks the connection may be dead: find out soon, with the `ping` that waits.
    pub(super) fn check(&mut self, now: Duration) {
        self.hurry(now, CHECK);
    }

    /// Whether the connection counts as dead because of a hurry.
    pub(super) fn hurried(&self) -> bool {
        self.ping.is_some_and(|ping| ping.hurry.is_some())
    }

    fn hurry(&mut self, from: Duration, time: Duration) {
        let wait = match self.patient {
            true => self.every,
            false => time.max(self.slowest * 2).min(self.every),
        };
        if let Some(ping) = &mut self.ping {
            ping.hurry.get_or_insert(from);
            ping.deadline = ping.deadline.min(from + wait);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: Duration = Duration::from_secs(20);

    fn at(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn a_large_message_gets_time_to_leave() {
        let mut pulse = Pulse::new(EVERY, at(0), false);
        pulse.sent(at(0), 320 * 1024, true);
        assert_eq!(pulse.due_at(true), at(10_240 + 2_000));
    }

    #[test]
    fn a_timer_that_fires_late_judges_nothing() {
        let mut pulse = Pulse::new(EVERY, at(0), false);
        assert_eq!(pulse.due(at(3_600_000), false), Some(Due::Ping));
        pulse.pinged(1, at(3_600_000), false);
        assert_eq!(pulse.due_at(false), at(3_601_500), "it slept, so it wants to know soon");
        assert_eq!(pulse.due(at(7_200_000), false), Some(Due::Ping), "it slept again");
        assert_eq!(pulse.due(at(3_601_500), false), Some(Due::Dead));
    }
}
