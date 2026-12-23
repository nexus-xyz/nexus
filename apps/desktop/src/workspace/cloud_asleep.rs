//! An open cloud session whose machine sleeps. Opening it, its tabs or a new terminal, and typing in its composer,
//! start no machine: its transcript shows from what Gateway kept, and only a sent message or Wake starts one
//! (`nexus_remote::activity::wakes` refuses the rest). So the screen says it sleeps where the machine is missing, with
//! Wake: a row over the composer, and a note in place of a tab that needs the machine.
//!
//! A machine still going to sleep (`Stopping`) says so, with Gateway's reason when the stop takes long. Wake asks at
//! once: Gateway queues a wake that comes during a stop. An older Gateway refused it, so the wake is asked again if the
//! machine stops asleep ([`stopped`]). A wake that changes nothing within [`WAKE_SHOWS`] says so, or that it waits for
//! the provider while the stop goes on.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::code_view::CodeView;
use super::side_pane::Tool;
use super::{View, Workspace, glyph};
use crate::cloud::CloudState;
use crate::cloud::words::{self, StartLine};
use crate::i18n::tr;
use crate::machines::{CloudView, NOT_HERE};
use crate::pages::ui;
use crate::palette::Palette;

const ROW: &str = "Asleep · a message wakes it";
const ROW_STOPPING: &str = "Going to sleep · Wake brings it back once it stops";
/// What every tab says while the machine goes to sleep.
const NOTE_STOPPING: &str = "The machine is going to sleep. Wake brings it back once it stops.";
/// The answer to Wake while the machine goes to sleep.
pub(super) const WAITS: &str = "The machine is still going to sleep. It wakes once it stops.";
/// The answer to a wake that changed nothing.
pub(super) const NO_WAKE: &str = "The machine didn't wake. Try Wake again in a moment.";
/// The answer to a wake still queued behind a stop the provider has not finished.
pub(super) const WAITS_PROVIDER: &str =
    "The cloud provider hasn't finished the stop yet. The machine wakes once it does.";
/// How long a wake may take to show a step before the app says it changed nothing.
pub(super) const WAKE_SHOWS: Duration = Duration::from_secs(30);
/// Why a terminal panel opens nothing.
pub(super) const NO_SHELL: &str = "The machine is asleep. Wake it to open a terminal.";

thread_local! {
    /// The machines Wake came for while they went to sleep: asked again if they stop asleep ([`stopped`]).
    static AFTER_STOP: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// The open session's machine while it is still going to sleep.
fn stopping(workspace: &Workspace) -> Option<&CloudView> {
    let View::Code(view) = &workspace.view else {
        return None;
    };
    workspace
        .cloud_machine_of_session(&view.id)
        .filter(|machine| machine.info.state == CloudState::Stopping)
}

/// What a tab says while `machine` goes to sleep: Gateway's reason when a stop takes long, else that Wake waits.
pub(super) fn stopping_note(machine: &CloudView) -> SharedString {
    match machine.info.error.as_deref() {
        Some(reason) => words::cloud_error(None, reason).into(),
        None => tr(NOTE_STOPPING),
    }
}

/// What tab `tool` says while the machine sleeps.
fn note(tool: Tool) -> &'static str {
    match tool {
        Tool::Changes => "The machine is asleep. Changes show once it wakes.",
        Tool::Files => "The machine is asleep. Files show once it wakes.",
        Tool::Browser => "The machine is asleep. The page shows once it wakes.",
        _ => "The machine is asleep. Commands show once it wakes.",
    }
}

/// Wake: the open session's machine starts now. A message held until the machine lists the session wakes it too
/// (`code_view.rs`).
pub(super) fn wake(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
    let View::Code(view) = &workspace.view else {
        return;
    };
    let Some(machine) = workspace.cloud_machine_of_session(&view.id) else {
        return;
    };
    let id = machine.id.clone();
    // Gateway queues a wake that comes during a stop. An older one refuses it, so it is asked again once the machine
    // stopped asleep.
    if machine.info.state == CloudState::Stopping {
        AFTER_STOP.with_borrow_mut(|waiting| waiting.insert(id.clone()));
        workspace.composer.pass_note(tr(WAITS), cx);
    }
    ask_and_watch(workspace, id, cx);
    cx.notify();
}

/// Ask for machine `id`'s wake, and say so if nothing changed [`WAKE_SHOWS`] later.
fn ask_and_watch(workspace: &mut Workspace, id: String, cx: &mut Context<Workspace>) {
    if let Err(error) = ask(&id) {
        workspace.composer.pass_note(error, cx);
        return;
    }
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(WAKE_SHOWS).await;
        let _ = this.update(cx, |workspace, cx| {
            let machines = workspace.cloud_ui.sessions.machines();
            let Some(machine) = machines.iter().find(|machine| machine.id == id) else {
                return;
            };
            let note = match machine.info.state {
                CloudState::Stopping => WAITS_PROVIDER,
                CloudState::Sleeping if words::machine_line(machine, crate::code::now_ms()).is_none() => NO_WAKE,
                _ => return,
            };
            workspace.composer.pass_note(tr(note), cx);
        });
    })
    .detach();
}

/// The machines were read (`cloud_view.rs`): a machine Wake came for during its stop stopped asleep, so the wake was
/// refused (an older Gateway) and is asked again. One that failed, woke or went is no longer followed: its own line
/// says what happened.
pub(super) fn stopped(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
    let waiting = AFTER_STOP.with_borrow(|waiting| waiting.clone());
    for id in waiting {
        let state = workspace
            .cloud_ui
            .sessions
            .machines()
            .iter()
            .find(|machine| machine.id == id)
            .map(|machine| machine.info.state);
        if state == Some(CloudState::Stopping) {
            continue;
        }
        AFTER_STOP.with_borrow_mut(|waiting| waiting.remove(&id));
        if state == Some(CloudState::Sleeping) {
            ask_and_watch(workspace, id, cx);
        }
    }
}

fn ask(machine: &str) -> Result<(), String> {
    #[cfg(test)]
    if tests::asked(machine) {
        return Ok(());
    }
    crate::cloud::get().ok_or_else(|| NOT_HERE.to_string())?.wake(machine)
}

fn wake_button(id: &'static str, palette: Palette, cx: &mut Context<Workspace>) -> Stateful<Div> {
    ui::button(id, tr("Wake"), palette)
        .debug_selector(move || id.into())
        .on_click(cx.listener(|this, _, _, cx| wake(this, cx)))
}

/// The row over the composer of `view`, while its machine sleeps and nothing wakes it. The machine's own line
/// (`render_start_line`) takes its place when there is one.
pub(super) fn row(
    workspace: &Workspace,
    view: &CodeView,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> Option<AnyElement> {
    if !workspace.open_session_asleep() || workspace.machine_coming(view) || workspace.cloud_delivering(&view.id) {
        return None;
    }
    Some(
        h_flex()
            .debug_selector(|| "cloud-asleep-row".into())
            .w_full()
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(6.))
            .py(px(6.))
            .rounded(px(crate::tokens::radius::CARD))
            .border_1()
            .border_color(palette.border)
            .bg(palette.raised)
            .text_size(px(13.))
            .text_color(palette.muted)
            .child(glyph(Lucide::Moon, palette.icon).size(px(14.)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .child(tr(if stopping(workspace).is_some() {
                        ROW_STOPPING
                    } else {
                        ROW
                    })),
            )
            .child(wake_button("cloud-wake", palette, cx))
            .into_any_element(),
    )
}

/// What stands in for tab `tool`'s content while the open session's machine sleeps; None when the tab has something to
/// show without it: a diff or a file read before, or a web page.
pub(super) fn tab(
    workspace: &Workspace,
    tool: Tool,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> Option<AnyElement> {
    if !workspace.open_session_asleep() || !workspace.side_needs_machine(tool, cx) {
        return None;
    }
    let View::Code(view) = &workspace.view else {
        return None;
    };
    // A wake on its way shows its step, as the line over the composer does.
    let line = workspace
        .coming_machine(view)
        .and_then(|machine| words::machine_line(&machine, crate::code::now_ms()));
    let (text, wakes) = match line {
        Some(StartLine::Busy(text)) => (text.into(), false),
        Some(StartLine::Failed(text)) => (text.into(), true),
        None => (stopping(workspace).map_or_else(|| tr(note(tool)), stopping_note), true),
    };
    Some(
        v_flex()
            .debug_selector(|| "cloud-asleep-tab".into())
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .px(px(32.))
            .pb(px(40.))
            .child(glyph(Lucide::Moon, palette.icon).size(px(16.)))
            .child(
                div()
                    .max_w(px(320.))
                    .text_center()
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .text_color(palette.muted)
                    .child(text),
            )
            .when(wakes, |note| note.child(wake_button("cloud-wake-tab", palette, cx)))
            .into_any_element(),
    )
}

/// The `machines` answered after a sleep (`session_model.rs`): when the open session's is one, its tabs read it again.
pub(super) fn woke(workspace: &mut Workspace, machines: &[String], cx: &mut Context<Workspace>) {
    let View::Code(view) = &workspace.view else {
        return;
    };
    let Some(machine) = workspace.cloud_machine_of_session(&view.id) else {
        return;
    };
    let machine_id = machine.id.clone();
    if words::is_asleep(&machine.info) {
        // Why it slept, for the notice that stands in for the row (`cloud_slept.rs`).
        super::cloud_slept::refresh(workspace, &machine_id, cx);
    } else if machines.contains(&machine_id) {
        super::cloud_slept::forget(&machine_id);
        workspace.refresh_side(cx);
    }
}

#[cfg(test)]
#[path = "cloud_asleep_tests.rs"]
pub(super) mod tests;
