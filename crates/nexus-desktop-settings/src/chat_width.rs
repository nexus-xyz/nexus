//! Settings › Appearance › "Conversation width": the presets, Custom's two sliders, and a preview at this window's size.
//! What the choice means is `nexus_desktop_values::chat_width`; the window that shows this measures itself.

use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_values::chat_width::{CUSTOM_MAX_CH, CUSTOM_SHARE, ChatWidth, Preset, Widths};

use crate::kit;

/// The preview's width; the window is drawn to this scale.
const PREVIEW_WIDTH: f32 = 280.;
const PREVIEW_HEIGHT: f32 = 120.;
/// Custom's sliders: the share in steps of 5%, the most characters in steps of 4.
const SHARE_STEP: f32 = 5.;
const MAX_CH_STEP: f32 = 4.;

/// The choice, and what it gives in this window. Lengths are in logical pixels.
pub struct Shown {
    pub choice: ChatWidth,
    pub widths: Widths,
    /// The advance of "0" in the body font.
    pub ch: f32,
    pub window: f32,
    /// What the sidebar and the side pane take of the window, 0 for one that is closed.
    pub sidebar: f32,
    pub side: f32,
}

/// Custom's sliders. They exist while Custom shows.
pub struct Sliders {
    share: Entity<SliderState>,
    max_ch: Entity<SliderState>,
    _changed: [Subscription; 2],
}

impl Sliders {
    /// Sliders at `choice`. `heard` gets the choice they stand for while one moves, and then with `true` when the
    /// person lets it go.
    pub fn new<T: 'static>(
        choice: ChatWidth,
        heard: fn(&mut T, ChatWidth, bool, &mut Context<T>),
        cx: &mut Context<T>,
    ) -> Sliders {
        let (share, max_ch) = choice.custom_values();
        let share = cx.new(|_| {
            SliderState::new()
                .min(CUSTOM_SHARE.0 * 100.)
                .max(CUSTOM_SHARE.1 * 100.)
                .step(SHARE_STEP)
                .default_value(share * 100.)
        });
        let max_ch = cx.new(|_| {
            SliderState::new()
                .min(CUSTOM_MAX_CH.0)
                .max(CUSTOM_MAX_CH.1)
                .step(MAX_CH_STEP)
                .default_value(max_ch)
        });
        let changed = [&share, &max_ch].map(|moved| {
            let (share, max_ch) = (share.clone(), max_ch.clone());
            cx.subscribe(moved, move |view, _, event: &SliderEvent, cx| {
                let next = ChatWidth::custom(share.read(cx).value().start() / 100., max_ch.read(cx).value().start());
                heard(view, next, matches!(event, SliderEvent::Release(_)), cx);
            })
        });
        Sliders {
            share,
            max_ch,
            _changed: changed,
        }
    }

    /// Moves them to a choice made elsewhere.
    pub fn follow(&self, choice: ChatWidth, window: &mut Window, cx: &mut App) {
        let (share, max_ch) = choice.custom_values();
        self.share
            .update(cx, |state, cx| state.set_value(share * 100., window, cx));
        self.max_ch.update(cx, |state, cx| state.set_value(max_ch, window, cx));
    }
}

/// The setting. `pick` runs for a preset not already picked; `locked` is why it cannot change here, and `failure` why the
/// last change was not kept.
pub fn render(
    shown: &Shown,
    sliders: Option<&Sliders>,
    locked: Option<&'static str>,
    failure: Option<SharedString>,
    palette: Palette,
    pick: impl Fn(ChatWidth, &mut Window, &mut App) + 'static,
) -> Div {
    let choice = shown.choice;
    let pick = std::rc::Rc::new(pick);
    let presets = Preset::ALL.into_iter().map(|preset| {
        let picked = choice.preset == preset;
        kit::chip(
            SharedString::from(format!("chat-width-{preset:?}")),
            preset.label(),
            picked,
            palette,
        )
        .debug_selector(move || format!("chat-width-{preset:?}"))
        .when(locked.is_none() && !picked, |chip| {
            let pick = pick.clone();
            let next = match preset {
                // Custom starts from what it held last, else its defaults.
                Preset::Custom => {
                    let (share, max_ch) = choice.custom_values();
                    ChatWidth::custom(share, max_ch)
                }
                preset => ChatWidth::preset(preset),
            };
            chip.on_click(move |_, window, cx| pick(next, window, cx))
        })
    });
    let summary = tr("Preview at this window's size: column {px} px, about {chars} characters a line.")
        .replace("{px}", &shown.widths.column.round().to_string())
        .replace("{chars}", &(shown.widths.column / shown.ch).round().to_string());
    v_flex()
        .gap(px(10.))
        .child(
            v_flex()
                .gap(px(2.))
                .child(div().text_size(px(13.)).child(tr("Conversation width")))
                .child(kit::note(
                    tr(
                        "How wide the conversation and the composer are. Standard keeps one width, as most chat apps \
                        do. The wider presets grow with the window.",
                    ),
                    palette,
                )),
        )
        .child(h_flex().flex_wrap().gap(px(6.)).children(presets))
        .when_some(sliders, |row, sliders| {
            let (share, max_ch) = choice.custom_values();
            row.child(slider_row(
                tr("Share of the room"),
                format!("{}%", (share * 100.).round()),
                &sliders.share,
                palette,
            ))
            .child(slider_row(
                tr("Maximum characters"),
                format!("{max_ch}"),
                &sliders.max_ch,
                palette,
            ))
        })
        .child(render_preview(shown, palette))
        .child(kit::note(summary, palette))
        .children(locked.map(|why| kit::note(why, palette)))
        .children(failure.map(|why| kit::error_line(why, palette)))
}

/// A small drawing of this window: the sidebar, the side pane, and the column and composer in the room between.
fn render_preview(shown: &Shown, palette: Palette) -> impl IntoElement {
    let scale = if shown.window > 0. {
        PREVIEW_WIDTH / shown.window
    } else {
        0.
    };
    let sidebar = shown.sidebar * scale;
    let side = shown.side * scale;
    let line = |width: f32| {
        div()
            .h(px(4.))
            .w(px(width))
            .rounded(px(2.))
            .bg(palette.faint.opacity(0.5))
    };
    let text = shown.widths.column * scale;
    h_flex()
        .w(px(PREVIEW_WIDTH))
        .h(px(PREVIEW_HEIGHT))
        .rounded(px(8.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.background)
        .overflow_hidden()
        // The frame clips to a rectangle, not to its rounded corners: each side strip rounds its outer corners to
        // the frame's 8 less its 1 px border.
        .when(sidebar > 0., |frame| {
            frame.child(
                div()
                    .flex_none()
                    .w(px(sidebar))
                    .h_full()
                    .rounded_l(px(7.))
                    .bg(palette.sidebar),
            )
        })
        .child(
            v_flex()
                .flex_1()
                .h_full()
                .items_center()
                .justify_between()
                .py(px(12.))
                .child(
                    v_flex()
                        .w(px(text))
                        .gap(px(5.))
                        .child(line(text))
                        .child(line(text))
                        .child(line(text * 0.7))
                        .child(
                            div()
                                .h(px(14.))
                                .w(px(shown.widths.wide * scale))
                                .ml(px(-shown.widths.bleed() * scale))
                                .rounded(px(3.))
                                .bg(palette.hover),
                        )
                        .child(line(text * 0.85)),
                )
                .child(
                    div()
                        .w(px(shown.widths.composer * scale))
                        .h(px(14.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.raised),
                ),
        )
        .when(side > 0.5, |frame| {
            frame.child(
                div()
                    .flex_none()
                    .w(px(side))
                    .h_full()
                    .rounded_r(px(7.))
                    .border_l_1()
                    .border_color(palette.border)
                    .bg(palette.sidebar),
            )
        })
}

/// A slider with its name on the left and its value on the right.
fn slider_row(name: SharedString, value: String, state: &Entity<SliderState>, palette: Palette) -> impl IntoElement {
    h_flex()
        .gap(px(12.))
        .child(
            div()
                .w(px(140.))
                .text_size(px(13.))
                .text_color(palette.muted)
                .child(name),
        )
        .child(div().flex_1().max_w(px(260.)).child(Slider::new(state).horizontal()))
        .child(
            div()
                .w(px(44.))
                .text_size(px(13.))
                .text_color(palette.strong)
                .child(value),
        )
}
