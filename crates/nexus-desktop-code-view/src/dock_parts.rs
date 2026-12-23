//! The Code dock's pieces that hold no state: the plan's answers, the mode chip and its menu, a question's keycaps
//! and steps, the queue row's parts, the plan bar, the model chip's label and the Fast row's hint. The app's
//! `workspace/code_dock.rs` draws the dock with them and answers their clicks.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_agents::modes::{MODES, mode_words};
use nexus_desktop_models::effort::raw_id;
use nexus_desktop_sessions::code::Block;
use nexus_desktop_ui::menu::{menu_divider, menu_label, menu_row};
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::tooltip::Tip as _;
use nexus_workbench::event::{PermissionMode, SessionAgent};

/// The hint for a visible Auto row that the agent cannot run.
pub fn unavailable_mode_hint(agent: SessionAgent, mode: PermissionMode) -> Option<&'static str> {
    if mode == PermissionMode::Auto {
        nexus_workbench::harness::harness(agent).no_auto_reason()
    } else {
        None
    }
}

pub fn mode_restart_hint(agent: SessionAgent, started: Option<PermissionMode>, mode: PermissionMode) -> Option<String> {
    let started = started?;
    nexus_workbench::harness::harness(agent)
        .mode_change_requires_restart(started, mode)
        .then(|| format!("Stop the session to use {}.", mode_words(agent, mode).0))
}

/// The mode ⇧Tab moves to at the start of the prompt: the next the agent offers, in the menu's order, round to the
/// first. Bypass permissions is left out, as the cycle key leaves it out: it is picked from its menu, on purpose.
pub fn next_prompt_mode(current: PermissionMode, offered: &[PermissionMode]) -> Option<PermissionMode> {
    // The shared cycle wraps back to `current` when it is the only mode offered: then there is nowhere to move.
    nexus_workbench::cycle::next_mode(current, offered).filter(|next| *next != current)
}

/// The Stop button's tooltip while a turn runs (`interrupt.ts`'s `interruptTitle`).
pub fn interrupt_title(agent: SessionAgent) -> &'static str {
    nexus_desktop_agents::ui(agent).interrupt_title()
}

/// The model the session's latest top-level turn ran on, while `agent` ran it. None before its first finished turn.
pub fn last_turn_model(blocks: &[Block], agent: SessionAgent) -> Option<&str> {
    blocks.iter().rev().find_map(|block| match block {
        Block::Turn {
            model: Some(model),
            agent: ran,
            ..
        } if ran.is_none_or(|ran| ran == agent) => Some(model.as_str()),
        _ => None,
    })
}

/// The model name on a session's chip. A pick names its model. A session on the agent's default names the model its
/// last turn `ran` on, so the chip reads the same before and after the agent lists its models. A pick back to the
/// default that waits for the next turn names the default. None when nothing names a model: the chip shows the agent.
pub fn chip_model_label(
    catalog: &[nexus_workbench::agent_models::Model],
    picked: Option<&str>,
    waiting: bool,
    ran: Option<&str>,
) -> Option<String> {
    if let Some(id) = picked {
        return Some(session_model_label(catalog, id));
    }
    let ran = || ran.map(|id| session_model_label(catalog, id));
    let default = || nexus_desktop_sessions::code::default_model_name(catalog);
    if waiting {
        default().or_else(ran)
    } else {
        ran().or_else(default)
    }
}

/// The chip label for a session's model: match the agent's catalog by id or resolved id so a routed provider id like
/// `claude-opus-5-5` reads "Opus 5.5" even when the catalog entry's id is the alias `opus`.
pub fn session_model_label(catalog: &[nexus_workbench::agent_models::Model], id: &str) -> String {
    let target = raw_id(id);
    let matches = |model: &&nexus_workbench::agent_models::Model| {
        raw_id(&model.id) == target
            || model
                .resolved_id
                .as_deref()
                .is_some_and(|resolved| raw_id(resolved) == target)
    };
    catalog
        .iter()
        .filter(|model| !nexus_desktop_sessions::code::is_default_entry(model))
        .find(matches)
        .map(|model| model.name.clone())
        .or_else(|| {
            catalog
                .iter()
                .filter(|model| nexus_desktop_sessions::code::is_default_entry(model))
                .find(matches)
                .and_then(|_| nexus_desktop_sessions::code::default_model_name(catalog))
        })
        .unwrap_or_else(|| nexus_desktop_sessions::code::model_label(target))
}

/// A row of the composer's queue and its measures, at their old path.
pub use nexus_desktop_ui::dock_pieces::{
    ON_QUEUE_CAP, ON_QUEUE_LINE, on_queue_row, on_queue_tag, on_queue_words, queue_tag,
};

/// The permission mode's chip after the effort (`composer-foot`'s `mode`): a quiet shield at the agent's default, the
/// mode's name otherwise, and only a red icon of its own for the riskiest mode. Icon only, its tooltip names the mode,
/// with ⇧Tab.
pub fn mode_chip(
    id: &'static str,
    agent: SessionAgent,
    mode: PermissionMode,
    open: bool,
    compact: bool,
    waiting: bool,
    palette: Palette,
) -> Stateful<Div> {
    let (name, _) = mode_words(agent, mode);
    let risky = mode == PermissionMode::BypassPermissions;
    let quiet = mode == nexus_workbench::harness::harness(agent).default_mode();
    let ink = if risky {
        palette.destructive
    } else if open {
        palette.foreground
    } else {
        palette.faint
    };
    let names = mode_chip_names(mode, quiet, compact);
    let tip: SharedString = if waiting {
        format!("{}. {}", mode_tip(name), nexus_workbench::picker_values::APPLIES_LATER)
    } else {
        mode_tip(name)
    }
    .into();
    h_flex()
        .id(id)
        .h(px(26.))
        .px(px(5.))
        .gap(px(4.))
        .rounded(px(6.))
        .text_size(px(13.))
        .text_color(ink)
        .cursor_pointer()
        .when(!risky, |chip| chip.hover(|style| style.text_color(palette.foreground)))
        .when(waiting, |chip| chip.opacity(0.6))
        .role(Role::Button)
        .aria_label(SharedString::from(mode_tip(name)))
        .when(!names, |chip| {
            chip.tip_icon_with(mode_tip(name), move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
        })
        .child(Icon::new(if risky { Lucide::ShieldX } else { Lucide::Shield }).size(px(14.)))
        .when(names, |chip| chip.child(div().max_w(px(160.)).truncate().child(name)))
}

/// What the one model chip says about the permission mode: nothing at the agent's default; else the mode's shield and
/// name, for its icon and tooltip, and whether it is the riskiest mode, whose shield is red.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeNote {
    pub icon: Lucide,
    pub name: &'static str,
    pub risky: bool,
}

pub fn mode_note(agent: SessionAgent, mode: PermissionMode) -> Option<ModeNote> {
    if mode == nexus_workbench::harness::harness(agent).default_mode() {
        return None;
    }
    let risky = mode == PermissionMode::BypassPermissions;
    Some(ModeNote {
        icon: if risky { Lucide::ShieldX } else { Lucide::Shield },
        name: mode_words(agent, mode).0,
        risky,
    })
}

/// Whether the mode chip writes the mode's name beside its icon. The agent's default mode and a compact composer show
/// only the icon. So does the riskiest mode: its red icon is the signal, and its tooltip names it.
pub fn mode_chip_names(mode: PermissionMode, quiet: bool, compact: bool) -> bool {
    !quiet && !compact && mode != PermissionMode::BypassPermissions
}

/// The mode chip's tooltip: "Mode · Auto", and the key that cycles it.
pub fn mode_tip(name: &str) -> String {
    mode_tip_with_shift_tab(name, nexus_desktop_services::canon_preview::shift_tab_modes())
}

pub fn mode_tip_with_shift_tab(name: &str, shift_tab: bool) -> String {
    if shift_tab {
        format!("Mode · {name} · ⇧Tab")
    } else {
        format!("Mode · {name}")
    }
}

/// The mode chip's menu: the agent's modes in the menu's order, each with what it does, the riskiest after a line.
/// `pick` gives each row its click.
pub fn mode_menu(
    menu: Stateful<Div>,
    id: &'static str,
    agent: SessionAgent,
    current: PermissionMode,
    started: Option<PermissionMode>,
    palette: Palette,
    pick: impl Fn(Stateful<Div>, PermissionMode) -> Stateful<Div>,
) -> AnyElement {
    let offered = nexus_workbench::harness::harness(agent).offered_modes();
    menu.child(menu_label("Mode", palette))
        .children(
            MODES
                .iter()
                .filter(|(mode, ..)| offered.contains(mode))
                .flat_map(|&(mode, ..)| {
                    let (name, description) = mode_words(agent, mode);
                    let hint = mode_restart_hint(agent, started, mode)
                        .map_or_else(|| SharedString::from(description), SharedString::from);
                    let row = menu_row(
                        SharedString::from(format!("{id}-{}", mode.as_str())),
                        name.into(),
                        Some(hint),
                        current == mode,
                        palette,
                    );
                    let line =
                        (mode == PermissionMode::BypassPermissions).then(|| menu_divider(palette).into_any_element());
                    line.into_iter().chain([pick(row, mode).into_any_element()])
                }),
        )
        .into_any_element()
}

/// The Fast row's hint: what it costs, or, when Claude Code reports fast mode is not serving, why (its
/// `fast_mode_disabled_reason`, `claude::fast_off`). Codex runs it only on its plan (`driver::fast_allowed`).
pub fn fast_hint(agent: SessionAgent, off: Option<&str>) -> String {
    match off {
        None if agent == SessionAgent::Codex => "Faster output; uses more of your ChatGPT plan".into(),
        None => "Faster output at twice the price".into(),
        // Claude Code reports these until the next model call takes the change.
        Some("sdk_opt_in_required" | "pending") => nexus_workbench::picker_values::APPLIES_LATER.into(),
        Some("preference") => "Off: your Claude organization turned fast mode off".into(),
        Some("free" | "extra_usage_disabled") => "Off: your Claude plan does not include fast mode".into(),
        Some("model_not_allowed") => "Off: this model has no fast mode".into(),
        Some("cooldown") => "Paused after a rate limit; it comes back by itself".into(),
        Some(other) => format!("Off: Claude Code reports {other}"),
    }
}

/// The agent's plan above the composer, at its old path.
pub use nexus_desktop_transcript::todo_bar::{todo_bar, todo_row};

#[cfg(test)]
#[path = "dock_parts_tests.rs"]
mod tests;
