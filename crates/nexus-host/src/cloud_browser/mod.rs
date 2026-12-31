//! A cloud machine's own browser for its agents. On a cloud machine the host serves `nexus_browser` itself
//! ([`crate::app_relay::AppRelay::browse_here`]), on a headless Chromium on the machine, instead of relaying each call
//! to the person's app. The tools, their names and their answers are the app's
//! (`nexus_workbench::browser_routing::server`).
//!
//! - One browser per session, started on its first browser call ([`launch`]), with an empty profile of its own under
//!   the host's folder. It closes after [`IDLE`] without a call, and at most [`most_browsers`] run at once: the one idle
//!   longest closes for a new one. When an action runs on each of them, the new one waits for the first to end, up to
//!   [`WAIT`].
//! - One action runs on a session's browser at a time; another call waits for it, up to [`WAIT`], as in the app.
//! - After each action, the host pushes the session's tabs to the app (`machine::EVENT`), with no image. The app asks
//!   for a frame (`machine::FRAME_CALL`, [`Browsers::frame`]) only while it shows that session's Browser tab.
//!
//! The app's own service runs one the same way on the person's computer, only while no app is connected
//! ([`crate::alone`]).
//!
//! See [#1433](https://github.com/nexus-xyz/nexus/issues/1433) for the design.

mod devtools;
pub(crate) mod launch;
mod machine;

use nexus_task::SpawnBoxed;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use nexus_workbench::browser_routing::machine::{EVENT, Frame, FrameAsk, Tabs};
use nexus_workbench::browser_routing::server;
use nexus_workbench::lease::{Claim, Work};
use serde_json::{Value, json};

use crate::server::Hub;
use launch::{Chromium, Launch};
use machine::Machine;

/// How long a session's browser stays open without a call.
pub const IDLE: Duration = Duration::from_secs(15 * 60);
/// The fewest browsers a machine runs at once, whatever its memory.
pub const MIN_BROWSERS: usize = 3;
/// The memory set aside for each browser, in KiB. A headless Chromium with a few tabs takes up to about 1 GiB; as much
/// again stays for the agents and their builds.
const MEMORY_PER_BROWSER_KB: u64 = 2 * 1024 * 1024;
/// How often idle browsers are looked for.
const SWEEP: Duration = Duration::from_secs(60);

/// How long a call waits for the session's action in progress (`nexus_browser::control::WAIT`), and for a browser to
/// become idle when the most browsers run.
pub const WAIT: Duration = Duration::from_secs(30);
const BUSY: &str = "Another browser action still runs after 30 seconds. Try again when it ends.";
const FULL: &str = "This machine runs as many browsers as it can, and none came free within 30 seconds. Try again \
                    when another session's browser is idle.";
/// How often a call that waits for a browser to become idle looks again.
const LOOK: Duration = Duration::from_millis(100);

/// A session's place: its browser, once started, and when it was last used.
#[derive(Default)]
struct Slot {
    /// Held while an action runs.
    acting: tokio::sync::Mutex<()>,
    machine: Mutex<Option<Arc<Machine>>>,
    used: Mutex<Option<Instant>>,
    /// When the app last asked for a frame: the person follows the browser while it does.
    framed: Mutex<Option<Instant>>,
}

/// How long after the app's last frame the person still counts as following the browser. The app asks for frames
/// while it shows the session's Browser tab.
pub const FOLLOWED: Duration = Duration::from_secs(2 * 60);

/// The machine's browsers, by session.
pub struct Browsers {
    hub: Hub,
    dir: PathBuf,
    runtime: tokio::runtime::Handle,
    launcher: Arc<dyn Launch>,
    slots: Mutex<HashMap<String, Arc<Slot>>>,
    /// The most browsers that run at once ([`most_browsers`]).
    most: usize,
    /// Held from making room until the new browser runs, so two calls never take the same room.
    starting: tokio::sync::Mutex<()>,
    seq: AtomicU64,
    /// Nexus's gate for each call ([`Browsers::gated_by`]).
    gate: std::sync::OnceLock<nexus_workbench::Workbench>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Browsers {
    /// The machine's browsers, with their profiles under `dir`. A profile left there by a host that stopped goes now.
    /// Called on the host's runtime.
    pub fn new(hub: Hub, dir: PathBuf) -> Arc<Browsers> {
        Self::with_launcher(
            hub,
            dir,
            Arc::new(Chromium::CloudMachine),
            most_browsers(mem_total_kb()),
        )
    }

    /// The browsers of the app's own service on the person's computer, for while no app is connected
    /// ([`crate::alone`]). `dir` is theirs alone: what it holds goes now.
    pub(crate) fn on_this_computer(hub: Hub, dir: PathBuf) -> Arc<Browsers> {
        Self::with_launcher(hub, dir, Arc::new(Chromium::ThisComputer), MIN_BROWSERS)
    }

    pub(crate) fn with_launcher(hub: Hub, dir: PathBuf, launcher: Arc<dyn Launch>, most: usize) -> Arc<Browsers> {
        let _ = std::fs::remove_dir_all(&dir);
        let browsers = Arc::new(Browsers {
            hub,
            dir,
            runtime: tokio::runtime::Handle::current(),
            launcher,
            slots: Mutex::default(),
            most,
            starting: tokio::sync::Mutex::default(),
            seq: AtomicU64::new(first_seq()),
            gate: std::sync::OnceLock::new(),
        });
        let weak: Weak<Browsers> = Arc::downgrade(&browsers);
        browsers.runtime.spawn_boxed(async move {
            loop {
                tokio::time::sleep(SWEEP).await;
                let Some(browsers) = weak.upgrade() else { break };
                browsers.close_idle(IDLE).await;
            }
        });
        browsers
    }

    /// Each call goes through `workbench`'s gate for the agent's browser, which asks the person as the session's mode
    /// says (`browser_routing::gate`). Without it, the browser refuses every call.
    pub fn gated_by(&self, workbench: nexus_workbench::Workbench) {
        let _ = self.gate.set(workbench);
    }

    /// The answer to one `nexus_browser` message of session `thread`'s agent. Runs on the app socket's own thread.
    pub fn answer(&self, thread: &str, message: &Value) -> Value {
        self.runtime.block_on(self.answer_async(thread, message))
    }

    pub(crate) async fn answer_async(&self, thread: &str, message: &Value) -> Value {
        let version = env!("CARGO_PKG_VERSION");
        let perform = |name: String, args: Value| async move { self.perform(thread, &name, &args).await };
        match self.gate.get() {
            Some(workbench) => server::handle_gated(workbench, thread, message, version, perform).await,
            // The machine refuses a call that no gate checked.
            None => server::handle(message, version, perform).await,
        }
        .unwrap_or(Value::Null)
    }

    async fn perform(&self, thread: &str, name: &str, args: &Value) -> Result<Value, String> {
        let slot = self.slot(thread);
        let Ok(_acting) = tokio::time::timeout(WAIT, slot.acting.lock()).await else {
            return Err(BUSY.into());
        };
        *lock(&slot.used) = Some(Instant::now());
        let machine = self.machine(thread, &slot).await?;
        let result = machine.perform(name, args).await;
        *lock(&slot.used) = Some(Instant::now());
        self.push(thread, Some(&machine));
        result
    }

    /// A frame of session `thread`'s browser for the app (`machine::FRAME_CALL`).
    pub async fn frame(&self, args: Value) -> Result<Value, String> {
        let ask: FrameAsk = serde_json::from_value(args).map_err(|error| format!("Not a frame request: {error}."))?;
        let slot = lock(&self.slots).get(&ask.thread).cloned();
        let machine = slot
            .as_ref()
            .and_then(|slot| lock(&slot.machine).clone())
            .ok_or("No browser runs for this session on the machine.")?;
        if let Some(slot) = &slot {
            *lock(&slot.framed) = Some(Instant::now());
        }
        // Read before the capture: an action that ends meanwhile makes this frame old, and the app asks again.
        let seq = self.seq.load(Ordering::SeqCst);
        let (tab, data) = machine.frame(ask.tab.as_deref()).await?;
        let frame = Frame {
            tab,
            media_type: "image/jpeg".into(),
            data,
            seq,
        };
        serde_json::to_value(frame).map_err(|error| error.to_string())
    }

    /// What the machine's browsers hold ([`nexus_workbench::lease::Work::Browser`]): each session's browser while it
    /// runs, which an agent drives (it closes [`IDLE`] after the agent's last call) and the person may follow.
    pub fn claims(&self) -> Vec<Claim> {
        let slots: Vec<(String, Arc<Slot>)> = lock(&self.slots)
            .iter()
            .map(|(thread, slot)| (thread.clone(), slot.clone()))
            .collect();
        slots
            .into_iter()
            .filter_map(|(thread, slot)| {
                let machine = lock(&slot.machine).clone().filter(|machine| machine.open())?;
                let followed = lock(&slot.framed).is_some_and(|at| at.elapsed() < FOLLOWED);
                let mut claim = Claim::new(&thread, Work::Browser);
                claim.title = browser_label(machine.active_url().as_deref(), followed);
                Some(claim)
            })
            .collect()
    }

    fn slot(&self, thread: &str) -> Arc<Slot> {
        lock(&self.slots).entry(thread.to_string()).or_default().clone()
    }

    /// Session `thread`'s browser, started when it has none or it closed. Called with its slot's action held.
    async fn machine(&self, thread: &str, slot: &Slot) -> Result<Arc<Machine>, String> {
        if let Some(machine) = lock(&slot.machine).clone().filter(|machine| machine.open()) {
            return Ok(machine);
        }
        let Ok(_starting) = tokio::time::timeout(WAIT, async {
            let starting = self.starting.lock().await;
            while !self.make_room(thread).await {
                tokio::time::sleep(LOOK).await;
            }
            starting
        })
        .await
        else {
            return Err(FULL.into());
        };
        std::fs::create_dir_all(&self.dir).map_err(|error| format!("The browser has no profile folder: {error}"))?;
        restrict(&self.dir);
        let profile = tempfile::Builder::new()
            .prefix("profile-")
            .tempdir_in(&self.dir)
            .map_err(|error| format!("The browser has no profile folder: {error}"))?;
        let launched = self.launcher.launch(profile.path().to_path_buf()).await?;
        let machine = Arc::new(Machine::start(launched, Some(profile)).await?);
        *lock(&slot.machine) = Some(machine.clone());
        Ok(machine)
    }

    /// Closes the browser idle longest when the most browsers already run, other than `thread`'s. Whether there is room
    /// now: there is none while an action runs on each of them.
    async fn make_room(&self, thread: &str) -> bool {
        let others: Vec<(String, Arc<Slot>)> = lock(&self.slots)
            .iter()
            .filter(|(of, slot)| of.as_str() != thread && lock(&slot.machine).is_some())
            .map(|(of, slot)| (of.clone(), slot.clone()))
            .collect();
        if others.len() < self.most {
            return true;
        }
        let mut idle: Vec<_> = others
            .into_iter()
            .map(|(of, slot)| {
                let used = *lock(&slot.used);
                (used, of, slot)
            })
            .collect();
        idle.sort_by_key(|(used, ..)| *used);
        for (_, of, slot) in idle {
            if self.close_slot(&of, &slot).await {
                return true;
            }
        }
        false
    }

    /// Closes session `thread`'s browser when no action runs on it. Whether it closed.
    async fn close_slot(&self, thread: &str, slot: &Slot) -> bool {
        let Ok(_acting) = slot.acting.try_lock() else {
            return false;
        };
        let machine = lock(&slot.machine).take();
        if let Some(machine) = machine {
            machine.close().await;
            self.push(thread, None);
        }
        true
    }

    /// Closes every browser idle for `idle` or longer.
    pub(crate) async fn close_idle(&self, idle: Duration) {
        let slots: Vec<(String, Arc<Slot>)> = lock(&self.slots)
            .iter()
            .map(|(of, slot)| (of.clone(), slot.clone()))
            .collect();
        for (thread, slot) in slots {
            let stale = lock(&slot.used).is_some_and(|used| used.elapsed() >= idle);
            if stale && lock(&slot.machine).is_some() {
                self.close_slot(&thread, &slot).await;
            }
        }
    }

    /// Tells the app session `thread`'s tabs: `machine`'s, or none when its browser closed.
    fn push(&self, thread: &str, machine: Option<&Machine>) {
        let seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let tabs = match machine {
            Some(machine) => machine.snapshot(thread, seq),
            None => Tabs {
                thread: thread.into(),
                seq,
                active: None,
                tabs: Vec::new(),
            },
        };
        self.hub
            .push(EVENT, &serde_json::to_value(tabs).unwrap_or_else(|_| json!({})));
    }
}

/// A browser's label for the person: "a browser tab on localhost:5173", and ", which you follow" while the person
/// follows it.
fn browser_label(url: Option<&str>, followed: bool) -> String {
    let place = url
        .and_then(|url| url.split_once("://").map(|(_, rest)| rest))
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .map(|host| host.rsplit_once('@').map_or(host, |(_, host)| host))
        .filter(|host| !host.is_empty());
    let tab = match place {
        Some(host) => format!("a browser tab on {host}"),
        None => "a browser tab".to_string(),
    };
    if followed {
        format!("{tab}, which you follow")
    } else {
        tab
    }
}

/// The most browsers that run at once on a machine with `mem_total_kb` of memory: one per [`MEMORY_PER_BROWSER_KB`],
/// and at least [`MIN_BROWSERS`]. A 4 or 8 GB machine runs 3, a 16 GB one 7, a 32 GB one 15.
// ponytail: total memory read once at start, not what is free; read MemAvailable per launch if builds starve browsers.
fn most_browsers(mem_total_kb: Option<u64>) -> usize {
    mem_total_kb.map_or(MIN_BROWSERS, |kb| {
        ((kb / MEMORY_PER_BROWSER_KB) as usize).max(MIN_BROWSERS)
    })
}

/// The machine's memory in KiB (`MemTotal` in `/proc/meminfo`); None off Linux or when it cannot be read.
fn mem_total_kb() -> Option<u64> {
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = meminfo.lines().find(|line| line.starts_with("MemTotal:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// Where the pushes' numbers start: the time in milliseconds. A restarted host then numbers above the one before it,
/// and the app, which drops an older number, keeps its pushes.
fn first_seq() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// Only the machine's user reads the profiles.
fn restrict(dir: &std::path::Path) {
    let _ = crate::files::chmod(dir, 0o700);
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
mod label_tests {
    use super::browser_label;

    #[test]
    fn a_browsers_label_names_its_tabs_host_and_whether_the_person_follows_it() {
        assert_eq!(
            browser_label(Some("http://localhost:5173/login?next=/"), false),
            "a browser tab on localhost:5173"
        );
        assert_eq!(
            browser_label(Some("https://user:pw@example.com"), true),
            "a browser tab on example.com, which you follow"
        );
        assert_eq!(browser_label(Some("about:blank"), false), "a browser tab");
        assert_eq!(browser_label(None, false), "a browser tab");
    }
}
