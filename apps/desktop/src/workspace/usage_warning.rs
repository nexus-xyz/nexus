//! The usage warning over the composer, on Home and in a session's dock: the plan limit is nearly or fully used. It
//! offers Dismiss and View usage. Dismiss hides that limit's warning until the limit resets; a limit that then runs
//! out warns again (`allowance::Dismissal`).

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::allowance::{self, Allowance, Dismissal, Reading, Source};

use super::Workspace;
use super::code_dock::action_button;
use crate::palette::Palette;

/// The warnings the person dismissed in this app run.
#[derive(Default)]
pub(super) struct UsageWarnings {
    dismissed: Vec<Dismissal>,
}

impl UsageWarnings {
    fn hides(&self, source: Source, allowance: &Allowance<'_>, now: i64) -> bool {
        self.dismissed
            .iter()
            .any(|dismissal| dismissal.hides(source, allowance, now))
    }

    /// Keep `dismissal`, and drop those whose limit has reset.
    fn dismiss(&mut self, dismissal: Dismissal, now: i64) {
        self.dismissed.retain(|kept| !kept.expired(now));
        self.dismissed.push(dismissal);
    }
}

impl Workspace {
    /// The warning the composer shows now, if any, and who pays.
    fn usage_warning(&self, now: i64) -> Option<(Source, Allowance<'_>)> {
        let (source, Reading::Read(Some(remaining)), limited) = self.composer_allowance()? else {
            return None;
        };
        (allowance::warns(Some(&remaining), limited) && !self.usage_warnings.hides(source, &remaining, now))
            .then_some((source, remaining))
    }

    fn dismiss_usage_warning(&mut self, cx: &mut Context<Self>) {
        let now = crate::code::now_ms();
        let Some(dismissal) = self
            .usage_warning(now)
            .map(|(source, remaining)| Dismissal::of(source, &remaining))
        else {
            return;
        };
        self.usage_warnings.dismiss(dismissal, now);
        cx.notify();
    }

    pub(super) fn render_usage_warning(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let now = crate::code::now_ms();
        let (source, remaining) = self.usage_warning(now)?;
        Some(
            h_flex()
                .w_full()
                .gap(px(8.))
                .p(px(12.))
                .rounded(px(8.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.raised)
                .text_size(px(12.))
                .child(Icon::new(Lucide::CircleAlert).size(px(15.)))
                .child(
                    v_flex().flex_1().child(allowance::warning(source, &remaining)).child(
                        div()
                            .text_color(palette.muted)
                            .child(allowance::reset_text(&remaining, now, &chrono::Local)),
                    ),
                )
                .child(
                    action_button("plan-dismiss-usage", None, "Dismiss", false, palette)
                        .on_click(cx.listener(|this, _, _, cx| this.dismiss_usage_warning(cx))),
                )
                .child(
                    action_button("plan-view-usage", None, "View usage", false, palette).on_click(cx.listener(
                        |this, _, window, cx| this.open_native(crate::pages::PageId::Subscriptions, window, cx),
                    )),
                )
                .into_any_element(),
        )
    }
}
