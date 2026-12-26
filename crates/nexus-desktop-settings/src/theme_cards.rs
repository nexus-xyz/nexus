//! The theme picker of Settings and onboarding (`ui/src/components/nexus-ui/settings/you/preferences.tsx`, `you.css`):
//! System, Light and Dark as small preview cards, each a window in miniature (a sidebar and a page) in that theme's own
//! colors. System shows light and dark side by side. No hairlines: the cards are filled, and the picked one is filled
//! stronger with its disc on, as Nexus UI's v5 cards. Desktop's transparency and colour themes use the same [`shell`].

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{WindowAppearance, *};
use nexus_desktop_ui::palette::{Palette, ThemeChoice};

/// The preview's height, as `.you-preview`.
const PREVIEW_HEIGHT: f32 = 96.;

/// The choices, in Nexus UI's order.
const CHOICES: [(ThemeChoice, &str); 3] = [
    (ThemeChoice::System, "System"),
    (ThemeChoice::Light, "Light"),
    (ThemeChoice::Dark, "Dark"),
];

/// The three cards in a row. `focus` has a handle for each card; the arrow keys go from one to the next and pick it.
pub fn render(
    picked: ThemeChoice,
    focus: &[FocusHandle; 3],
    palette: Palette,
    pick: impl Fn(ThemeChoice, &mut Window, &mut App) + 'static,
) -> Div {
    let light = Palette::for_choice(ThemeChoice::Light, WindowAppearance::Light).solid();
    let dark = Palette::for_choice(ThemeChoice::Dark, WindowAppearance::Dark).solid();
    let pick = std::rc::Rc::new(pick);
    let cards = CHOICES.into_iter().enumerate().map(|(ix, (choice, label))| {
        let preview = match choice {
            ThemeChoice::System => split(light, dark),
            ThemeChoice::Light => whole(light),
            ThemeChoice::Dark => whole(dark),
        };
        let (by_key, by_click, focus) = (pick.clone(), pick.clone(), focus.clone());
        shell(
            ("settings-theme", ix),
            &focus[ix],
            preview,
            label.into(),
            picked == choice,
            palette,
        )
        .debug_selector(move || format!("theme-{choice:?}"))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let next = match event.keystroke.key.as_str() {
                "left" | "up" => (ix + 2) % 3,
                "right" | "down" => (ix + 1) % 3,
                _ => return,
            };
            by_key(CHOICES[next].0, window, cx);
            focus[next].focus(window, cx);
            cx.stop_propagation();
        })
        .on_click(move |_, window, cx| by_click(choice, window, cx))
    });
    h_flex().w_full().max_w(px(720.)).gap(px(12.)).children(cards)
}

/// A card: its preview in a ring slot, then its disc and label. Keyboard focus shows as a ring.
pub fn shell(
    id: (&'static str, usize),
    focus: &FocusHandle,
    preview: Div,
    label: SharedString,
    picked: bool,
    palette: Palette,
) -> Stateful<Div> {
    v_flex()
        .id(id)
        .track_focus(focus)
        .tab_index(0)
        .flex_1()
        .min_w(px(0.))
        .p(px(6.))
        .gap(px(4.))
        .rounded(px(12.))
        // A ring for the keyboard only: transparent until the card has visible focus, so nothing shifts.
        .border_2()
        .border_color(transparent_black())
        .focus_visible(|style| style.border_color(palette.muted))
        .bg(if picked { palette.selected } else { palette.hover })
        .cursor_pointer()
        .when(!picked, |card| card.hover(|style| style.bg(palette.selected)))
        .active(|style| style.opacity(0.85))
        // The picked preview wears a 2px strong ring at a 2px offset; the slot is always there, so nothing shifts.
        .child(
            div()
                .w_full()
                .p(px(2.))
                .rounded(px(10.))
                .border_2()
                .border_color(if picked { palette.strong } else { transparent_black() })
                .child(
                    div()
                        .h(px(PREVIEW_HEIGHT))
                        .w_full()
                        // The window inside rounds to 6; this clip box matches it, so the corners agree.
                        .rounded(px(6.))
                        .overflow_hidden()
                        .child(preview),
                ),
        )
        .child(
            h_flex()
                .h(px(32.))
                .px(px(6.))
                .gap(px(8.))
                .child(radio(picked, palette))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(if picked { palette.strong } else { palette.foreground })
                        .when(picked, |text| text.font_weight(FontWeight::MEDIUM))
                        .child(label),
                ),
        )
}

/// A light and a dark window in miniature, side by side.
pub fn split(light: Palette, dark: Palette) -> Div {
    h_flex()
        .size_full()
        .child(window(light).w_1_2().rounded_r(px(0.)))
        .child(window(dark).w_1_2().rounded_l(px(0.)))
}

/// One window in miniature, the card's full width.
pub fn whole(theme: Palette) -> Div {
    h_flex().size_full().child(window(theme).w_full())
}

/// A window in miniature, in `theme`'s colors: the sidebar's lines, and a page with a heading and two lines.
fn window(theme: Palette) -> Div {
    let line = |width: Length, color: Hsla| div().h(px(4.)).w(width).flex_none().rounded(px(2.)).bg(color);
    h_flex()
        .h_full()
        .items_start()
        .gap(px(6.))
        .pt(px(8.))
        .pl(px(8.))
        // Concentric with the card's ring: 10, less its 2 border and 2 padding.
        .rounded(px(6.))
        .overflow_hidden()
        .bg(theme.sidebar)
        .child(
            v_flex()
                .w(px(28.))
                .flex_none()
                .pt(px(4.))
                .gap(px(5.))
                .child(line(px(22.).into(), theme.faint))
                .child(line(relative(1.).into(), theme.selected))
                .child(line(relative(1.).into(), theme.selected))
                .child(line(px(18.).into(), theme.selected)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .p(px(10.))
                .gap(px(6.))
                .rounded_tl(px(6.))
                .bg(theme.background)
                .child(div().h(px(5.)).w(relative(0.5)).rounded(px(2.)).bg(theme.muted))
                .child(line(relative(0.8).into(), theme.selected))
                .child(line(relative(0.65).into(), theme.selected)),
        )
}

/// The card's disc: a faint 1.5px ring when off, a filled disc around the card's fill when on.
fn radio(on: bool, palette: Palette) -> Div {
    div()
        .size(px(14.))
        .flex_none()
        .rounded_full()
        .when(on, |disc| {
            disc.bg(palette.strong)
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(px(6.)).rounded_full().bg(palette.selected))
        })
        .when(!on, |disc| disc.border(px(1.5)).border_color(palette.faint))
}
