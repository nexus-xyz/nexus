//! What one cloud start reports about itself: the steps it took for the app's log, and its `signals::record` entry for
//! the app's diagnostics (`nexus_desktop_core::signals`). The heartbeat takes no start timing, so a failed start and a
//! slow one go through the client errors path as a `component` and a `code` of names only.

use std::time::{Duration, Instant};

use nexus_cloud::Error;
use nexus_desktop_core::signals::{self, Kind};

/// The longest start that reports nothing: 60 s from the click to the session's first message.
pub const SLOW: Duration = Duration::from_secs(60);

/// The component of a failed start.
pub const FAILED: &str = "cloud_start";

/// The component of a slow start.
pub const SLOW_START: &str = "cloud_start_slow";

/// Gateway's codes for a create it may still be making, or may have made: no answer says it refused.
const UNCONFIRMED: [&str; 5] = [
    "idempotency_in_progress",
    "idempotency_interrupted",
    "idempotency_response_not_stored",
    "timeout",
    "gateway_timeout",
];

/// Whether a create that failed with `error` may still have made the session: no answer of Gateway's came back (the
/// network, a 408, a proxy's 502 or 504, or any 5xx without Gateway's code), or Gateway says it is still making it
/// ([`UNCONFIRMED`]). Such a start is not refused: it stays a cloud start, and Try again sends the same key. A 5xx with
/// Gateway's own code (`cloud_unavailable`) is Gateway's refusal.
pub fn unconfirmed(error: &Error) -> bool {
    match error {
        Error::Network(_) => true,
        Error::Api { status, code, .. } => {
            matches!(status, 408 | 502 | 504)
                || (*status >= 500 && code.is_empty())
                || UNCONFIRMED.contains(&code.as_str())
        }
        _ => false,
    }
}

/// The signal a start reports, as `signals::record` takes it, or none when it worked and was fast. `laps` are the steps
/// that ended and how long each took; `failed` is the step that stopped the start, with Gateway's own code when it gave
/// one.
pub fn signal(laps: &[(&str, Duration)], failed: Option<(&str, Option<&str>)>) -> Option<(&'static str, String)> {
    if let Some((step, gateway)) = failed {
        return Some((FAILED, code_of(step, gateway)));
    }
    let total: Duration = laps.iter().map(|(_, took)| *took).sum();
    if total <= SLOW {
        return None;
    }
    let (slowest, _) = laps.iter().max_by_key(|(_, took)| *took)?;
    Some((SLOW_START, signals::name(slowest)))
}

/// Step `step` with Gateway's `gateway` code after it, as one name: `running.repo_setup_unavailable`. A code that
/// makes no name, a code with a `.` (the separator), and a code that makes the name over the contract's 64 characters,
/// leave the step alone.
fn code_of(step: &str, gateway: Option<&str>) -> String {
    let step = signals::name(step);
    let Some(gateway) = gateway
        .map(signals::name)
        .filter(|code| code != "other" && !code.contains('.'))
    else {
        return step;
    };
    let joined = format!("{step}.{gateway}");
    if signals::name(&joined) == "other" {
        step
    } else {
        joined
    }
}

/// How long each step of one cloud start took: from the click to the session holding the first message. The steps go to
/// the app's log as one line, and the start's [`signal`] to the app's diagnostics.
pub struct StartClock {
    began: Instant,
    last: Instant,
    laps: Vec<(&'static str, Duration)>,
    /// How many signals this start recorded: at most one.
    recorded: std::cell::Cell<u8>,
    /// The lines this start wrote to the log.
    #[cfg(test)]
    written: std::cell::RefCell<Vec<String>>,
}

impl Default for StartClock {
    fn default() -> StartClock {
        StartClock::new()
    }
}

impl StartClock {
    pub fn new() -> StartClock {
        let now = Instant::now();
        StartClock {
            began: now,
            last: now,
            laps: Vec::new(),
            recorded: std::cell::Cell::new(0),
            #[cfg(test)]
            written: Default::default(),
        }
    }

    /// Ends step `name` now.
    pub fn lap(&mut self, name: &'static str) {
        let now = Instant::now();
        self.laps.push((name, now - self.last));
        self.last = now;
    }

    /// Ends step `name` with `result`, which goes back: a failed step is recorded.
    /// A start the person ended ([`super::ENDED`]) is not a failure: it records nothing.
    pub fn step<T>(&mut self, name: &'static str, result: Result<T, String>) -> Result<T, String> {
        match &result {
            Ok(_) => self.lap(name),
            Err(error) if error == super::ENDED => self.lap(name),
            Err(_) => self.failed(name, None),
        }
        result
    }

    /// Ends the create step with Gateway's `result`, which goes back: a failed create is recorded with Gateway's code,
    /// as refused, or as [`unconfirmed`] when the session may still have been made.
    pub fn step_create<T>(&mut self, result: Result<T, Error>) -> Result<T, Error> {
        self.lap("create");
        if let Err(error) = &result {
            let how = if unconfirmed(error) {
                "unconfirmed"
            } else if error.code().is_some() {
                "refused"
            } else {
                "failed"
            };
            self.write(Some(("create", error.code(), how)));
        }
        result
    }

    /// Ends step `name` that failed with no result to give back.
    pub fn failed(&mut self, name: &'static str, gateway: Option<&str>) {
        self.lap(name);
        self.write(Some((name, gateway, "failed")));
    }

    /// How long the start has taken, to its last step's end.
    pub fn total(&self) -> Duration {
        self.last - self.began
    }

    /// Ends a start that worked: records it when it was slow.
    pub fn report(&self) {
        self.write(None);
    }

    fn write(&self, failed: Option<(&str, Option<&str>, &str)>) {
        let line = self.line_for(failed);
        eprintln!("nexus-desktop-gpui: {line}");
        #[cfg(test)]
        self.written.borrow_mut().push(line);
        let failed = failed.map(|(step, gateway, _)| (step, gateway));
        if let Some((component, code)) = signal(&self.laps, failed) {
            signals::record(Kind::Other, component, &code, false);
            self.recorded.set(self.recorded.get() + 1);
        }
    }

    /// The step line of a start that worked: each step and its time, then the total.
    #[cfg(test)]
    fn line(&self) -> String {
        self.line_for(None)
    }

    /// The lines this start wrote to the log.
    #[cfg(test)]
    fn written(&self) -> Vec<String> {
        self.written.borrow().clone()
    }

    /// The step line: each step and its time, then the total. A start that `failed` says so first, with how it failed
    /// (refused, unconfirmed or failed), the step and Gateway's code: a refusal of the create is a refusal, never a
    /// create that took its time.
    fn line_for(&self, failed: Option<(&str, Option<&str>, &str)>) -> String {
        let laps = self
            .laps
            .iter()
            .map(|(name, took)| format!("{name} {:.1}s", took.as_secs_f64()))
            .collect::<Vec<_>>()
            .join(", ");
        let total = self.total().as_secs_f64();
        let Some((step, gateway, how)) = failed else {
            return format!("cloud start: {laps}; first message in {total:.1}s");
        };
        let code = gateway
            .map(|code| format!(" ({})", signals::name(code)))
            .unwrap_or_default();
        format!("cloud start {how} at {step}{code}: {laps}; stopped after {total:.1}s")
    }
}

#[cfg(test)]
#[path = "start_signal_tests.rs"]
mod tests;
