//! An open cloud session whose machine Gateway put to sleep as idle while work it did not count ran (`sleptWhile`).
//! The notice over the composer says what ran and why it did not keep the machine awake, with Settings (Keep awake ›
//! Cloud machines) and Wake. It stands in for the plain asleep row (`cloud_asleep.rs`); without `sleptWhile`, as on
//! today's Gateway, that row shows as before.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client::cloud_keep_awake::{self as api, Machine, Settings, Why};

use super::code_view::CodeView;
use super::settings_registry::Dest;
use super::{Workspace, glyph};
use crate::gateway::Verb;
use crate::i18n::tr;
use crate::pages::ui;
use crate::palette::Palette;

const RESUME: &str = "Waking starts the machine again. The command does not resume.";
const OFF: &str = "Your settings don't let this keep a machine awake.";

/// What the notice says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Notice {
    pub(super) title: String,
    pub(super) reason: String,
}

/// The notice for `machine`, or None when it did not sleep during work. `task_hold_minutes` is the person's "Each
/// command or background task" limit; `clock` reads a Gateway time as HH:MM.
pub(super) fn notice(
    machine: &Machine,
    task_hold_minutes: u32,
    clock: impl Fn(&str) -> Option<String>,
) -> Option<Notice> {
    if !machine.slept_during_work() {
        return None;
    }
    let slept = machine.slept_while.first()?;
    let label = match slept.label.trim() {
        "" => slept.kind.as_str(),
        label => label,
    };
    let title = match machine.sleeping_since.as_deref().and_then(clock) {
        Some(at) => tr("The machine slept at {at} while {label} ran").replace("{at}", &at),
        None => tr("The machine slept while {label} ran").to_string(),
    }
    .replace("{label}", label);
    let reason = match slept.why {
        Some(Why::Limit) => {
            tr("It passed the {limit} limit for background tasks.").replace("{limit}", &limit(task_hold_minutes))
        }
        _ => tr(OFF).to_string(),
    };
    Some(Notice { title, reason })
}

/// "4-hour", or "90-minute" for a limit that is not whole hours.
fn limit(minutes: u32) -> String {
    match minutes % 60 {
        0 => tr("{n}-hour").replace("{n}", &(minutes / 60).to_string()),
        _ => tr("{n}-minute").replace("{n}", &minutes.to_string()),
    }
}

fn clock(stamp: &str) -> Option<String> {
    let ms = nexus_cloud::desktop::parse_time(stamp)?;
    let at = chrono::DateTime::from_timestamp_millis(ms)?;
    Some(at.with_timezone(&chrono::Local).format("%H:%M").to_string())
}

/// What Gateway said about one sleeping machine: its view, and the person's task limit.
#[derive(Debug, Clone, Default)]
struct Read {
    machine: Option<Machine>,
    task_hold_minutes: Option<u32>,
}

/// The sleeping machines read this sleep, by id. A wake forgets its machine, so the next sleep reads it again.
static READ: LazyLock<Mutex<HashMap<String, Read>>> = LazyLock::new(Default::default);

fn update(machine: &str, change: impl FnOnce(&mut Read)) {
    if let Ok(mut read) = READ.lock()
        && let Some(entry) = read.get_mut(machine)
    {
        change(entry);
    }
}

/// `machine` sleeps: read once from Gateway why it slept and the person's task limit.
pub(super) fn refresh(workspace: &Workspace, machine: &str, cx: &mut Context<Workspace>) {
    let Some(gateway) = workspace.account_gateway() else {
        return;
    };
    match READ.lock() {
        Ok(mut read) if !read.contains_key(machine) => read.insert(machine.to_string(), Read::default()),
        _ => return,
    };
    let id = machine.to_string();
    let request = gateway.request_typed(Verb::Get, api::machine(machine), None);
    crate::pages::fetch(cx, request, move |_: &mut Workspace, answer, _| {
        let answer = answer.ok();
        // The machine's view, bare or under `machine`.
        let view = answer
            .as_ref()
            .and_then(|answer| Machine::of(answer.get("machine").unwrap_or(answer)));
        if let Some(view) = view {
            update(&id, |read| read.machine = Some(view));
        }
    });
    let id = machine.to_string();
    let request = gateway.request_typed(Verb::Get, api::SETTINGS.into(), None);
    crate::pages::fetch(cx, request, move |_: &mut Workspace, answer, _| {
        // A Gateway without the route keeps Gateway's default.
        if let Ok(answer) = answer {
            let minutes = Settings::of(&answer).values.task_hold_minutes;
            update(&id, |read| read.task_hold_minutes = Some(minutes));
        }
    });
}

/// `machine` is awake again.
pub(super) fn forget(machine: &str) {
    if let Ok(mut read) = READ.lock() {
        read.remove(machine);
    }
}

fn notice_for(machine: &str) -> Option<Notice> {
    let read = READ.lock().ok()?.get(machine).cloned()?;
    let task_hold = read
        .task_hold_minutes
        .unwrap_or(api::Values::default().task_hold_minutes);
    notice(read.machine.as_ref()?, task_hold, clock)
}

/// The notice over the composer of `view`, where the asleep row would show, when Gateway said the machine slept during
/// work.
pub(super) fn row(
    workspace: &Workspace,
    view: &CodeView,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> Option<AnyElement> {
    if !workspace.open_session_asleep() || workspace.machine_coming(view) || workspace.cloud_delivering(&view.id) {
        return None;
    }
    let machine = workspace.cloud_machine_of_session(&view.id)?;
    let notice = notice_for(&machine.id)?;
    let line = |text: String| {
        div()
            .text_size(px(13.))
            .line_height(px(19.))
            .text_color(palette.muted)
            .child(text)
    };
    Some(
        v_flex()
            .debug_selector(|| "cloud-slept-notice".into())
            .w_full()
            .gap(px(4.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(crate::tokens::radius::CARD))
            .border_1()
            .border_color(palette.border)
            .bg(palette.raised)
            .child(
                h_flex()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .text_color(palette.foreground)
                    .child(glyph(Lucide::Moon, palette.icon).size(px(14.)))
                    .child(div().flex_1().min_w(px(0.)).child(notice.title)),
            )
            .child(line(notice.reason))
            .child(line(tr(RESUME).to_string()))
            .child(
                h_flex()
                    .pt(px(6.))
                    .gap(px(8.))
                    .justify_end()
                    .child(
                        ui::button("cloud-slept-settings", tr("Settings"), palette)
                            .debug_selector(|| "cloud-slept-settings".into())
                            .on_click(cx.listener(|this, _, window, cx| {
                                crate::pages::show_cloud_tab(cx);
                                this.open_dest(Dest::KeepAwake, window, cx);
                            })),
                    )
                    .child(
                        ui::primary_button("cloud-slept-wake", tr("Wake"), palette)
                            .debug_selector(|| "cloud-slept-wake".into())
                            .on_click(cx.listener(|this, _, _, cx| super::cloud_asleep::wake(this, cx))),
                    ),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
#[path = "cloud_slept_tests.rs"]
mod tests;
