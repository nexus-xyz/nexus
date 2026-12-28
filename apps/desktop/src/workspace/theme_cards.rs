//! Appearance's theme picker: System, Light and Dark (`nexus_desktop_settings::theme_cards`, which draws the cards).
//!
//! The transparency picker below it (`frost.rs`) has the same cards: Opaque, Frost and Glass, each a window in
//! miniature over a desktop, at that level.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_settings::theme_cards::{self, shell};

use super::super::Workspace;
use crate::frost::{Look, Transparency};
use crate::palette::{Palette, ThemeChoice};

// The account's colour themes, in the same cards.
#[path = "colour_theme_cards.rs"]
mod colour_theme_cards;
pub(in crate::workspace) use colour_theme_cards::render_colour;

/// System, Light and Dark. Settings › Appearance and onboarding's Look show them.
pub(in crate::workspace) fn render(
    picked: ThemeChoice,
    palette: Palette,
    fields: &crate::settings_fields::SettingsFields,
    cx: &mut Context<Workspace>,
) -> Div {
    let focus = ["theme-system", "theme-light", "theme-dark"].map(|id| fields.focus(id, cx));
    let pick = cx.listener(|this, choice: &ThemeChoice, _, cx| this.set_theme(*choice, cx));
    theme_cards::render(picked, &focus, palette, move |choice, window, cx| {
        pick(&choice, window, cx)
    })
}

/// Opaque, Frost and Glass in a row, each in the theme on screen. None is picked when the choice is Custom.
pub(super) fn render_transparency(
    picked: Option<Transparency>,
    palette: Palette,
    fields: &crate::settings_fields::SettingsFields,
    cx: &mut Context<Workspace>,
) -> Div {
    h_flex().w_full().max_w(px(720.)).gap(px(12.)).children(
        Transparency::ALL
            .into_iter()
            .enumerate()
            .map(|(ix, level)| transparency_card(ix, level, picked == Some(level), palette, fields, cx)),
    )
}

fn transparency_card(
    ix: usize,
    level: Transparency,
    picked: bool,
    palette: Palette,
    fields: &crate::settings_fields::SettingsFields,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let ids = ["transparency-opaque", "transparency-frost", "transparency-glass"];
    let focus = fields.focus(ids[ix], cx);
    let preview = over_desktop(Look::at(level, &palette), palette);
    shell(
        ("settings-transparency", ix),
        &focus,
        preview,
        level.label().into(),
        picked,
        palette,
    )
    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
        let next = match event.keystroke.key.as_str() {
            "left" | "up" => (ix + 2) % 3,
            "right" | "down" => (ix + 1) % 3,
            _ => return,
        };
        this.set_transparency(Transparency::ALL[next], cx);
        this.settings.shell.fields.focus(ids[next], cx).focus(window, cx);
        cx.stop_propagation();
    }))
    .on_click(cx.listener(move |this, _, _, cx| this.set_transparency(level, cx)))
}

/// A window in miniature at `look`'s level, over a desktop in the theme's tone: the wash and the pane's veil let the
/// desktop through around the sidebar card, and the card lets more through.
fn over_desktop(look: Look, theme: Palette) -> Div {
    let (from, to, blob) = if theme.dark {
        (0x2B3A4E, 0x101820, 0x6B4E3A)
    } else {
        (0xBCC5D6, 0x8E9AA6, 0xE9C9AB)
    };
    let line = |width: Length, color: Hsla| div().h(px(4.)).w(width).flex_none().rounded(px(2.)).bg(color);
    div()
        .relative()
        .size_full()
        .bg(linear_gradient(
            155.,
            linear_color_stop(rgb(from), 0.),
            linear_color_stop(rgb(to), 1.),
        ))
        .child(
            div()
                .absolute()
                .top(px(-18.))
                .right(px(-10.))
                .size(px(84.))
                .rounded_full()
                .bg(rgb(blob)),
        )
        .child(
            h_flex()
                .absolute()
                .inset_0()
                .items_start()
                .p(px(5.))
                .gap(px(8.))
                // As the window draws them in two layers (`frost.rs`), each as one fill.
                .bg(Hsla {
                    a: look.pane_cover(),
                    ..look.veil
                })
                .child(
                    v_flex()
                        .w(px(34.))
                        .h_full()
                        .flex_none()
                        .p(px(5.))
                        .pt(px(8.))
                        .gap(px(5.))
                        .rounded(px(5.))
                        .bg(Hsla {
                            a: look.sidebar_cover(),
                            ..look.panel
                        })
                        .shadow(look.panel_shadow())
                        .child(line(px(18.).into(), theme.faint))
                        .child(line(relative(1.).into(), theme.selected))
                        .child(line(relative(1.).into(), theme.selected))
                        .child(line(px(16.).into(), theme.selected)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(0.))
                        .pt(px(10.))
                        .gap(px(6.))
                        .child(div().h(px(5.)).w(relative(0.5)).rounded(px(2.)).bg(theme.muted))
                        .child(line(relative(0.8).into(), theme.raised))
                        .child(line(relative(0.65).into(), theme.raised)),
                ),
        )
}
