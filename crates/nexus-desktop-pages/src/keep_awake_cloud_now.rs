//! Settings › Keep awake › Cloud machines, Now: each of the person's cloud machines as Gateway lists it, whether it is
//! awake, about to sleep or asleep, what holds an awake one (its host's `host_keep_awake`, which never wakes a
//! sleeping machine), and one action: Let it sleep, Keep awake 1 hour, or Wake.

use std::collections::HashMap;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client::cloud_keep_awake::{self as api, Machine};
use serde_json::{Value, json};

use super::keep_awake_cloud::{CloudKeepAwake, problem};
use super::{Verb, fetch, ui};
use crate::palette::Palette;

#[cfg(test)]
#[path = "keep_awake_cloud_now_tests.rs"]
mod tests;

/// A machine that sleeps within this long says so, and offers to stay awake.
const SOON_MS: i64 = 15 * 60_000;

/// How long "Keep awake 1 hour" holds the machine.
pub(crate) const HOUR_HOLD_MINUTES: u32 = 60;

/// The row's state, for its dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Awake,
    Soon,
    Asleep,
    Other,
}

/// The row's one button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Gateway puts it to sleep now.
    LetItSleep,
    /// Its host holds it awake for [`HOUR_HOLD_MINUTES`].
    KeepAwakeHour,
    Wake,
}

impl Action {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Action::LetItSleep => "Let it sleep",
            Action::KeepAwakeHour => "Keep awake 1 hour",
            Action::Wake => "Wake",
        }
    }
}

/// One machine as the Now card draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub id: String,
    pub head: String,
    pub tone: Tone,
    pub lines: Vec<String>,
    pub action: Option<Action>,
}

/// A Gateway time (RFC 3339 or unix ms) as unix ms.
fn ms(stamp: Option<&str>) -> Option<i64> {
    nexus_cloud::desktop::parse_time(stamp?)
}

/// What holds an awake machine, from its host's `host_keep_awake`: the counted items a host with the keep-awake
/// settings lists (`holds`), else an older host's one hold.
pub(crate) fn holds(answer: &Value, clock: &dyn Fn(i64) -> String) -> Vec<String> {
    if let Some(items) = answer.get("holds").and_then(Value::as_array) {
        return items
            .iter()
            .filter(|item| item.get("counted").and_then(Value::as_bool) != Some(false))
            .filter_map(|item| item.get("label").and_then(Value::as_str))
            .filter(|label| !label.trim().is_empty())
            .map(str::to_string)
            .collect();
    }
    let Some(hold) = answer.get("hold").filter(|hold| hold.is_object()) else {
        return Vec::new();
    };
    let until = hold.get("until").and_then(Value::as_i64).map(clock);
    let reason = hold.get("reason").and_then(Value::as_str).unwrap_or("").trim();
    match (hold.get("by").and_then(Value::as_str), until) {
        (Some("agent"), Some(until)) if !reason.is_empty() => {
            vec![format!("The agent keeps it awake until {until}: {reason}")]
        }
        (Some("agent"), Some(until)) => vec![format!("The agent keeps it awake until {until}")],
        (_, Some(until)) => vec![format!("You keep it awake until {until}")],
        _ => Vec::new(),
    }
}

/// The row of `machine` at `now`. `holds` is what its host said holds it, when it was read.
pub(crate) fn row(machine: &Machine, holds: Option<&[String]>, now: i64, clock: &dyn Fn(i64) -> String) -> Row {
    let name = machine
        .title
        .clone()
        .or_else(|| machine.name.clone())
        .unwrap_or_else(|| "Cloud machine".into());
    let (state, tone, lines, action) = if machine.awake() {
        let left = ms(machine.sleep_at.as_deref())
            .map(|at| at - now)
            .filter(|left| (1..=SOON_MS).contains(left));
        let holds = holds.map(<[String]>::to_vec).unwrap_or_default();
        match left {
            Some(left) => {
                let minutes = (left + 59_999) / 60_000;
                let lines = if holds.is_empty() {
                    vec!["Nothing holds it.".to_string()]
                } else {
                    holds
                };
                (
                    format!("Sleeps in {minutes} min"),
                    Tone::Soon,
                    lines,
                    Some(Action::KeepAwakeHour),
                )
            }
            None => ("Awake".to_string(), Tone::Awake, holds, Some(Action::LetItSleep)),
        }
    } else if machine.asleep() {
        let mut line = match ms(machine.sleeping_since.as_deref()) {
            Some(at) if machine.stop_reason.as_deref() == Some("idle") => format!("Slept at {} when idle.", clock(at)),
            Some(at) => format!("Slept at {}.", clock(at)),
            None => String::new(),
        };
        if let Some(at) = ms(machine.next_run_at.as_deref()).filter(|at| *at > now) {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&format!("Wakes at {} for a scheduled run.", clock(at)));
        }
        let lines = if line.is_empty() { Vec::new() } else { vec![line] };
        ("Asleep".to_string(), Tone::Asleep, lines, Some(Action::Wake))
    } else {
        let state = match machine.state.as_str() {
            "queued" => "Waiting for room",
            "stopping" => "Going to sleep",
            "failed" => "Failed",
            _ => "Starting",
        };
        (state.to_string(), Tone::Other, Vec::new(), None)
    };
    Row {
        id: machine.id.clone(),
        head: format!("{name} · {state}"),
        tone,
        lines,
        action,
    }
}

/// The time of day `ms` reads as here: "14:12".
pub(crate) fn clock(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default()
}

fn dot(tone: Tone, palette: Palette) -> Hsla {
    match tone {
        Tone::Awake => Palette::success(),
        Tone::Soon => palette.waiting(),
        Tone::Asleep | Tone::Other => palette.icon,
    }
}

/// The Now card: one row per machine, its button drawn by `button` (None while another action runs).
pub(crate) fn card(rows: &[Row], palette: Palette, mut button: impl FnMut(&Row, Action) -> AnyElement) -> Div {
    if rows.is_empty() {
        return v_flex().child(ui::note("You have no cloud machines.", palette));
    }
    ui::group(
        rows.iter().map(|row| {
            Some(
                ui::card_row()
                    .items_start()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(4.))
                            .child(ui::status(row.head.clone(), dot(row.tone, palette), palette))
                            .children(row.lines.iter().map(|line| ui::setting_detail(line.clone(), palette))),
                    )
                    .children(row.action.map(|action| h_flex().flex_none().child(button(row, action))))
                    .into_any_element(),
            )
        }),
        palette,
    )
}

/// How often the open tab reads the machines again (`wakeups::pace`).
const POLL: std::time::Duration = std::time::Duration::from_secs(30);

/// What the tab knows of the machines now.
#[derive(Debug, Default)]
pub(crate) struct Now {
    /// None until Gateway lists them, and when cloud machines are off for the person.
    pub machines: Option<Vec<Machine>>,
    /// What holds each awake machine, by id, as its host last said.
    pub holds: HashMap<String, Vec<String>>,
    /// The machine whose action runs.
    pub acting: Option<String>,
}

impl CloudKeepAwake {
    /// Lists the machines now, and again every [`POLL`] while the tab is open.
    pub(crate) fn follow_machines(&mut self, cx: &mut Context<Self>) {
        self.load_machines(cx);
        cx.spawn(async move |this, cx| {
            loop {
                let wait = crate::wakeups::pace(POLL, cx);
                cx.background_executor().timer(wait).await;
                if this.update(cx, |this, cx| this.load_machines(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn load_machines(&mut self, cx: &mut Context<Self>) {
        if !self.current() {
            return;
        }
        let request = self.ctx.gateway.request_typed(Verb::Get, api::MACHINES.into(), None);
        fetch(cx, request, |this, result, cx| match result {
            Ok(answer) => {
                let machines = Machine::list(&answer);
                this.now
                    .holds
                    .retain(|id, _| machines.iter().any(|m| &m.id == id && m.awake()));
                this.read_holds(&machines, cx);
                this.now.machines = Some(machines);
            }
            // Cloud machines are off, refused or not served for the person: no Now.
            Err(nexus_client::Error::Core(core)) if matches!(core.status, 403 | 404 | 405 | 503) => {
                this.now.machines = None;
            }
            // Another failure keeps the last list.
            Err(_) => {}
        });
    }

    /// Asks each awake machine this app reaches what holds it. A sleeping machine is not asked: it holds nothing.
    fn read_holds(&mut self, machines: &[Machine], cx: &mut Context<Self>) {
        let reach = crate::machines::get();
        for machine in machines.iter().filter(|m| m.awake() && reach.is_cloud(&m.id)) {
            let (id, answered) = (machine.id.clone(), reach.keep_awake(&machine.id, None));
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(answer)) = answered.await {
                    this.update(cx, |this, cx| {
                        this.now.holds.insert(id, holds(&answer, &clock));
                        cx.notify();
                    })
                    .ok();
                }
            })
            .detach();
        }
    }

    /// Runs a row's button on machine `id`.
    pub(crate) fn act(&mut self, id: String, action: Action, cx: &mut Context<Self>) {
        if self.now.acting.is_some() || !self.current() {
            return;
        }
        self.now.acting = Some(id.clone());
        self.problem = None;
        let gateway = |path: String, this: &Self, cx: &mut Context<Self>| {
            let request = this.ctx.gateway.request_typed(Verb::Post, path, Some(json!({})));
            fetch(cx, request, |this, result, cx| {
                this.acted(result.map(|_| ()).map_err(|error| problem(&error)), cx)
            });
        };
        match action {
            Action::LetItSleep => gateway(api::sleep(&id), self, cx),
            // The app's own cloud machines connect as they wake; without them here, Gateway wakes it.
            Action::Wake => match nexus_desktop_sessions::cloud::get() {
                Some(cloud) => {
                    let woken = cloud.wake(&id);
                    self.acted(woken, cx);
                }
                None => gateway(api::wake(&id), self, cx),
            },
            Action::KeepAwakeHour => {
                let change = json!({ "holdMinutes": HOUR_HOLD_MINUTES });
                let answered = crate::machines::get().keep_awake(&id, Some(change));
                cx.spawn(async move |this, cx| {
                    let answer = answered
                        .await
                        .unwrap_or_else(|_| Err("The machine did not answer.".into()));
                    this.update(cx, |this, cx| {
                        if let Ok(answer) = &answer {
                            this.now.holds.insert(id, holds(answer, &clock));
                        }
                        this.acted(answer.map(|_| ()), cx);
                    })
                    .ok();
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn acted(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.now.acting = None;
        if let Err(error) = result {
            self.problem = Some(error);
        }
        self.load_machines(cx);
        cx.notify();
    }

    /// The Now group, under the settings (`first`: at the top, when there are none).
    pub(crate) fn now_group(&self, first: bool, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let machines = self.now.machines.as_ref()?;
        let now = nexus_workbench::now_ms();
        let rows: Vec<Row> = machines
            .iter()
            .map(|machine| row(machine, self.now.holds.get(&machine.id).map(Vec::as_slice), now, &clock))
            .collect();
        let busy = self.now.acting.is_some();
        let card = card(&rows, palette, |row, action| {
            let id = SharedString::from(format!("cloud-awake-{action:?}-{}", row.id));
            if busy {
                return ui::disabled_button(id, action.label(), palette).into_any_element();
            }
            let machine = row.id.clone();
            ui::button(id, action.label(), palette)
                .on_click(cx.listener(move |this, _, _, cx| this.act(machine.clone(), action, cx)))
                .into_any_element()
        });
        let head = ui::group_head("Now", palette);
        Some(
            v_flex()
                .child(if first { head.mt(px(0.)) } else { head })
                .child(card)
                .child(ui::footnote(
                    "Ask the agent in any session to keep its machine awake, or to say why it slept.",
                    palette,
                )),
        )
    }
}
