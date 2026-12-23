//! The model panel's frame: the search and the list on the left with the keys under them, the picked row's detail on
//! the right, frosted over the screen's art. While the agents and models are read it is one line instead
//! (`render_model_status`). The window builds the list, the search field and the detail, and closes the panel on a
//! click outside it ([`ModelPanelHost::dismiss_model_panel`]).

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::art_glass::frost;
use nexus_desktop_ui::menu::bottom_fade;
use nexus_desktop_ui::palette::Palette;
use nexus_session_types::event::SessionAgent;

use crate::host::ModelPanelHost;
use crate::menus::LAUNCH_BODY;

/// The width of the panel's left column: the search, the list and the keys.
pub const LIST_WIDTH: f32 = 232.;

/// A panel narrower than this puts the detail under the list: a phone's. Beside the list its words would break.
const STACKS: f32 = LIST_WIDTH + 180.;
/// The height of a stacked panel, and of the search and the list in it.
const STACKED_BODY: f32 = 420.;
const STACKED_LIST: f32 = 196.;

/// One row under the models, after the model rows in the cursor's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingRow {
    /// The fold over every agent that can't run here, with how many.
    Fold(usize),
    Agent(SessionAgent),
}

impl MissingRow {
    /// The row's key for `sync_model_rows`, which keeps the cursor on it while rows come and go.
    pub fn key(self) -> String {
        match self {
            MissingRow::Fold(_) => "missing:fold".into(),
            MissingRow::Agent(agent) => format!("missing:{}", agent.as_str()),
        }
    }
}

/// What Enter does on the cursor's row: open or close the fold of agents that can't run here, install one, or pick a
/// model.
pub fn enter_hint(at_missing: Option<MissingRow>, missing_open: bool) -> &'static str {
    match at_missing {
        Some(MissingRow::Fold(_)) if missing_open => "↵ close",
        Some(MissingRow::Fold(_)) => "↵ open",
        Some(MissingRow::Agent(_)) => "↵ install",
        None => "↵ pick",
    }
}

/// The pin key's words on this system.
pub fn pin_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘↵ pin"
    } else {
        "Ctrl+↵ pin"
    }
}

/// The keys under the list. `pin` shows the pin key: a new session's rows can be pinned, an open session's can't.
pub fn panel_keys(enter: &'static str, pin: bool, palette: Palette) -> Div {
    h_flex()
        .flex_none()
        .h(px(28.))
        .px(px(12.))
        .gap(px(10.))
        .border_t_1()
        .border_color(palette.border)
        .text_size(px(11.))
        .text_color(palette.faint)
        .child("↑↓ move")
        .child(enter)
        .when(pin, |keys| keys.child(pin_hint()))
        .child("esc close")
}

/// What the window hands the panel to draw.
pub struct PanelParts {
    /// The panel's width (`menus::model_panel_width`).
    pub width: f32,
    /// Over the screen's art: the panel is frosted glass.
    pub frosted: bool,
    /// The search field.
    pub search: AnyElement,
    /// The rows' list.
    pub list: AnyElement,
    /// The keys under the list (`panel_keys`).
    pub keys: Div,
    /// The cursor's row in detail, if any.
    pub detail: Option<AnyElement>,
}

/// The panel. Its caller draws it through `motion::presence`, which plays the entrance and the exit.
pub fn render_model_panel<H: ModelPanelHost>(parts: PanelParts, palette: Palette, cx: &mut Context<H>) -> AnyElement {
    let stacked = parts.width < STACKS;
    let list = v_flex()
        .flex_none()
        .border_color(palette.border)
        .map(|list| {
            if stacked {
                list.w_full().h(px(STACKED_LIST)).border_b_1()
            } else {
                list.w(px(LIST_WIDTH)).h_full().border_r_1()
            }
        })
        .child(
            h_flex()
                .flex_none()
                .h(px(38.))
                .px(px(12.))
                .gap(px(8.))
                .border_b_1()
                .border_color(palette.border)
                .child(Icon::new(Lucide::Search).size(px(14.)).text_color(palette.faint))
                .child(div().flex_1().text_size(px(13.)).child(parts.search)),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .min_h(px(0.))
                .p(px(6.))
                .debug_selector(|| "launch-model-list".into())
                .child(parts.list)
                .child(bottom_fade(palette.menu)),
        )
        // A phone has no keys to name.
        .when(!stacked, |list| list.child(parts.keys));
    let detail = v_flex()
        .id("launch-model-detail")
        .debug_selector(|| "launch-model-detail".into())
        .flex_1()
        .map(|detail| {
            if stacked {
                detail.w_full().min_h(px(0.))
            } else {
                detail.min_w(px(0.)).h_full()
            }
        })
        .overflow_y_scroll()
        .children(parts.detail);
    let columns = if stacked { v_flex() } else { h_flex().items_start() };
    model_panel_surface(parts.width, parts.frosted, palette, cx)
        .h(px(if stacked { STACKED_BODY } else { LAUNCH_BODY }))
        .child(columns.w_full().flex_1().min_h(px(0.)).child(list).child(detail))
        .into_any_element()
}

/// The open profile and the agents that need a new session.
pub fn render_profile_panel<H: ModelPanelHost>(
    current: AnyElement,
    unavailable: impl IntoIterator<Item = AnyElement>,
    frosted: bool,
    palette: Palette,
    cx: &mut Context<H>,
) -> AnyElement {
    model_panel_surface(LIST_WIDTH, frosted, palette, cx)
        .child(
            v_flex()
                .id("current-profile-list")
                .max_h(px(LAUNCH_BODY))
                .p(px(6.))
                .overflow_y_scroll()
                .child(current)
                .children(unavailable),
        )
        .into_any_element()
}

fn model_panel_surface<H: ModelPanelHost>(
    width: f32,
    frosted: bool,
    palette: Palette,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    v_flex()
        .id("launch-model-menu")
        .debug_selector(|| "launch-model-menu".into())
        .occlude()
        .w(px(width))
        .rounded(px(nexus_desktop_ui::tokens::MENU_RADIUS))
        .bg(palette.menu)
        // Over the art, the panel is frosted glass, as the other menus.
        .when(frosted, |menu| {
            menu.relative().bg(transparent_black()).child(frost(
                nexus_desktop_ui::tokens::MENU_RADIUS,
                palette.solid().menu.opacity(0.8),
                None,
            ))
        })
        .shadow(palette.pop_shadow(palette.pop_ring()))
        .overflow_hidden()
        .text_color(palette.foreground)
        .on_mouse_down_out(dismiss(cx))
}

/// The panel while the agents and models are read, or why they can't be: one line, `width` wide.
pub fn render_model_status<H: ModelPanelHost>(
    width: f32,
    line: SharedString,
    palette: Palette,
    cx: &mut Context<H>,
) -> AnyElement {
    v_flex()
        .id("launch-model-status")
        .debug_selector(|| "launch-model-status".into())
        .occlude()
        .on_mouse_down_out(dismiss(cx))
        .w(px(width))
        .p(px(16.))
        .text_sm()
        .text_color(palette.muted)
        .child(line)
        .into_any_element()
}

fn dismiss<H: ModelPanelHost>(cx: &mut Context<H>) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    cx.listener(|this: &mut H, _: &MouseDownEvent, window, cx| this.dismiss_model_panel(window, cx))
}

#[cfg(all(test, feature = "native"))]
#[path = "model_panel_tests.rs"]
mod tests;
