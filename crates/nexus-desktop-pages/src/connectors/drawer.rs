//! Connector details above Settings. The gallery stays mounted with its own scroll position.

use super::*;
use crate::motion::{self, Tween, TweenExt as _};
use gpui_kit::base::FocusTrapElement as _;
use std::time::Duration;

const ENTER: Duration = Duration::from_millis(260);
const EXIT: Duration = Duration::from_millis(170);

pub(super) struct Drawer {
    focus: FocusHandle,
    restore: Option<FocusHandle>,
    scroll: ScrollHandle,
    keyboard: bool,
}

impl Drawer {
    pub(super) fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle(),
            restore: None,
            scroll: ScrollHandle::new(),
            keyboard: false,
        }
    }

    pub(super) fn restore_modal_focus(&self, window: &mut Window, cx: &mut App) {
        if self.focus.is_rendered(window) {
            self.focus.focus(window, cx);
        }
    }

    pub(super) fn open(&mut self, window: &mut Window, cx: &mut App) {
        self.restore = window.focused(cx);
        self.scroll = ScrollHandle::new();
        self.keyboard = window.last_input_was_keyboard();
        self.focus.focus(window, cx);
    }
}

/// The host intercepts keys before the focused control. A replaced control may have no focus path.
pub fn connector_details_key(view: &AnyView, key: &Keystroke, window: &mut Window, cx: &mut App) -> bool {
    let Ok(page) = view.clone().downcast::<ConnectorsPage>() else {
        return false;
    };
    let state = page.read(cx);
    if state.open.is_none() {
        return false;
    }
    let modifiers = key.modifiers;
    if key.key == "escape" {
        page.update(cx, |page, cx| page.dismiss(window, cx));
        cx.stop_propagation();
    } else if ((modifiers.platform || modifiers.control) && matches!(key.key.as_str(), "b" | "f" | "k" | "[" | "]"))
        || (modifiers.alt && matches!(key.key.as_str(), "left" | "right"))
    {
        cx.stop_propagation();
    } else if state.drawer.focus.is_rendered(window) && !state.drawer.focus.contains_focused(window, cx) {
        state.drawer.focus.clone().focus(window, cx);
    }
    true
}

impl ConnectorsPage {
    /// What closing or switching a connector does to unsaved reviews. A draft of chat permissions stays.
    pub(super) fn drop_reviews(&mut self) {
        self.access_review = None;
        if self.chat_editor.draft.is_some() {
            self.chat_editor.review = None;
        }
    }

    pub(super) fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open.take().is_none() {
            return;
        }
        self.drawer.keyboard = window.last_input_was_keyboard();
        self.drop_reviews();
        self.confirm = None;
        // The organization's page keeps what was typed: team slugs and key forms.
        if self.side == Side::Mine {
            self.key_form = None;
            self.inputs.clear();
        }
        self.abilities_open = None;
        if let Some(previous) = self.drawer.restore.take().filter(|focus| focus.is_rendered(window)) {
            previous.focus(window, cx);
        } else {
            self.filter.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    pub(super) fn footer_connect(&self, card: &Card, rights: Rights) -> bool {
        self.side == Side::Mine && quick_connect(card, rights) && self.key_form.as_ref() != Some(&card.connector.name)
    }

    pub(super) fn render_drawer(
        &mut self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let instant = self.drawer.keyboard || cx.reduce_motion();
        let out = if instant { Duration::ZERO } else { EXIT };
        let (phase, name) = motion::presence_of_for("connector-details", self.open.clone(), out, cx)?;
        let Some(shown) = self.drawer_card(&name) else {
            self.dismiss(window, cx);
            return None;
        };
        if phase.open() && self.drawer.focus.contains_focused(window, cx) && !self.drawer.focus.is_focused(window) {
            // A completed or cancelled action can replace the focused button on this frame.
            cx.on_next_frame(window, |page, window, cx| {
                if page.open.is_some() && window.focused(cx).is_none_or(|focus| !focus.is_rendered(window)) {
                    page.drawer.restore_modal_focus(window, cx);
                }
            });
        }
        let viewport = window.viewport_size();
        let inset = if viewport.width <= px(485.) { 18. } else { 26. };
        let width = viewport.width.min(px(485.));
        let close = ui::focusable(
            h_flex()
                .id("close-connector")
                .justify_center()
                .size(px(36.))
                .rounded(px(9.))
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover))
                .child(ui::icon(Lucide::X, palette.icon)),
            palette,
        )
        .aria_label("Close details")
        .on_click(cx.listener(|page, _, window, cx| page.dismiss(window, cx)));
        let header = h_flex()
            .flex_none()
            .justify_between()
            .px(px(inset))
            .h(px(60.))
            .border_b_1()
            .border_color(palette.border)
            .text_size(px(14.))
            .text_color(palette.strong)
            .font_weight(FontWeight::MEDIUM)
            .child("Connector details")
            .child(close);
        let mut body = div()
            .id("connector-details-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.drawer.scroll)
            .px(px(inset))
            .pb(px(26.));
        let mut footer = None;
        if let Some((card, rights)) = &shown {
            let title = h_flex()
                .gap(px(14.))
                .mt(px(24.))
                .mb(px(16.))
                .child(tiles::mark(card, palette))
                .child(
                    v_flex()
                        .min_w_0()
                        .flex_1()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(21.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.strong)
                                .child(card.name.clone()),
                        )
                        .children(
                            card.connector
                                .category
                                .as_ref()
                                .map(|label| ui::note(label.clone(), palette)),
                        ),
                );
            let details = match self.side {
                Side::Mine => self.render_mine_details(card, *rights, palette, cx),
                Side::Org => self.render_org_details(card, *rights, palette, cx),
            };
            body = body
                .child(title)
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(palette.muted)
                        .pb(px(24.))
                        .mb(px(22.))
                        .border_b_1()
                        .border_color(palette.border)
                        .child(card.line.clone()),
                )
                .child(details);
            footer = self.footer_connect(card, *rights).then(|| {
                let target = card.connector.name.clone();
                let text = format!("Connect {}", card.name);
                let button = if self.busy.is_some() || !self.refresh_errors.is_empty() {
                    ui::disabled_button("connect-user", text, palette)
                } else {
                    ui::primary_button("connect-user", text, palette)
                        .on_click(cx.listener(move |page, _, _, cx| page.start_oauth(target.clone(), "user", cx)))
                };
                div()
                    .flex_none()
                    .border_t_1()
                    .border_color(palette.border)
                    .px(px(inset))
                    .py(px(16.))
                    .child(button.w_full().h(px(42.)).justify_center())
            });
        } else {
            body = body.child(ui::skeleton(5, palette).mt(px(24.)));
        }
        let panel = v_flex()
            .relative()
            .w(width)
            .h_full()
            .min_h(px(0.))
            .bg(palette.pop)
            .border_l_1()
            .border_color(palette.border)
            .occlude()
            .child(header)
            .child(body)
            .children(footer);
        let scrim = div()
            .id("connector-scrim")
            .absolute()
            .inset_0()
            .bg(palette.scrim)
            .on_click(cx.listener(|page, _, window, cx| page.dismiss(window, cx)));
        let (target, duration) = if phase.open() { (1., ENTER) } else { (0., EXIT) };
        let tween = Tween::new(if instant { Duration::ZERO } else { duration }, motion::ease_out).from(1. - target);
        let panel = panel.with_tween("connector-slide", target, tween, move |panel, t| {
            panel.right(-width * (1. - t))
        });
        let scrim = scrim.with_tween("connector-shade", target, tween, |layer, t| layer.opacity(t));
        let overlay = h_flex()
            .relative()
            .justify_end()
            .w(viewport.width)
            .h(viewport.height)
            .id("connector-details")
            .debug_selector(|| "connector-details".into())
            .role(Role::Dialog)
            .aria_label("Connector details")
            .occlude()
            .overflow_hidden()
            .child(scrim)
            .child(panel)
            .when(!phase.open(), |layer| layer.child(div().absolute().inset_0().occlude()))
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .track_focus(&self.drawer.focus)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    page.dismiss(window, cx);
                }
            }))
            .focus_trap("connector-details", &self.drawer.focus);
        Some(
            deferred(anchored().position(point(px(0.), px(0.))).child(overlay))
                .with_priority(3)
                .into_any_element(),
        )
    }
}
