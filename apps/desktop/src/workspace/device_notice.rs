//! The new-device card (`pages::read_notices`): when a device signed in to the person's account in the last 7 days,
//! each app window shows one card at its bottom center, "New device: Ada's iPhone, Mexico, 5 min ago", with "Not me,
//! remove it" and "It was me". Both sign with this computer's key. A computer that is not a trusted device says to
//! answer from one. The notices are read at sign-in and every [`POLL`] after.

use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Workspace;
use crate::pages::{ACT_ELSEWHERE, DeviceNotices, NoticeAnswer, ui};
use crate::palette::Palette;

const WIDTH: f32 = 480.;
const OFFSET: f32 = 20.;
/// How often an open window reads the notices again.
const POLL: Duration = Duration::from_secs(10 * 60);

/// The card's state in one app window.
#[derive(Default)]
pub struct DeviceNotice {
    shown: DeviceNotices,
    busy: bool,
    problem: Option<SharedString>,
    /// Whether this window's poll loop runs. It starts once and stops with the window.
    watching: bool,
    /// How many reads the window started, for tests.
    #[cfg(test)]
    reads: usize,
}

impl Workspace {
    /// Read the notices now, and start the window's one loop that reads them every [`POLL`].
    pub(super) fn read_device_notices(&mut self, cx: &mut Context<Self>) {
        self.read_device_notices_once(cx);
        if std::mem::replace(&mut self.prompts.device_notice.watching, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let open = this.update(cx, |workspace, cx| workspace.read_device_notices_once(cx));
                if open.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Read the notices once. A window with no account reads nothing.
    fn read_device_notices_once(&mut self, cx: &mut Context<Self>) {
        #[cfg(test)]
        {
            self.prompts.device_notice.reads += 1;
        }
        let Some(account) = self.account_gateway() else {
            return;
        };
        let read = crate::pages::read_notices(account, cx);
        cx.spawn(async move |this, cx| {
            // An older Gateway (404) or a failed read keeps what the card shows.
            if let Ok(shown) = read.await {
                this.update(cx, |workspace, cx| {
                    workspace.prompts.device_notice.shown = shown;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn answer_device_notice(&mut self, device_id: String, answer: NoticeAnswer, cx: &mut Context<Self>) {
        let Some(account) = self.account_gateway() else {
            return;
        };
        if self.prompts.device_notice.busy {
            return;
        }
        self.prompts.device_notice.busy = true;
        self.prompts.device_notice.problem = None;
        let sent = crate::pages::answer_notice(account, device_id.clone(), answer, cx);
        cx.spawn(async move |this, cx| {
            let sent = sent.await;
            this.update(cx, |workspace, cx| {
                let notice = &mut workspace.prompts.device_notice;
                notice.busy = false;
                match sent {
                    Ok(()) => notice.shown.notices.retain(|each| each.device_id != device_id),
                    Err(problem) => notice.problem = Some(problem.into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The newest notice, at the window's bottom center. The withdrawn-build notice goes first.
    pub(super) fn render_device_notice(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.prompts.revoked_notice.shown() {
            return None;
        }
        let state = &self.prompts.device_notice;
        let notice = state.shown.notices.first()?;
        let line = notice.line(nexus_workbench::now_ms());
        let id = notice.device_id.clone();
        let buttons = if !state.shown.can_act {
            None
        } else if state.busy {
            Some(h_flex().child(ui::disabled_button("device-notice-busy", "Sending…", palette)))
        } else {
            let (mine, not_mine) = (id.clone(), id);
            Some(
                h_flex()
                    .gap(px(8.))
                    .child(
                        ui::danger_button("device-notice-remove", "Not me, remove it", palette).on_click(cx.listener(
                            move |this, _, _, cx| this.answer_device_notice(not_mine.clone(), NoticeAnswer::NotMe, cx),
                        )),
                    )
                    .child(
                        ui::button("device-notice-mine", "It was me", palette).on_click(cx.listener(
                            move |this, _, _, cx| this.answer_device_notice(mine.clone(), NoticeAnswer::ItWasMe, cx),
                        )),
                    ),
            )
        };
        let note = match (&state.problem, state.shown.can_act) {
            (Some(problem), _) => Some((problem.clone(), true)),
            (None, false) => Some((ACT_ELSEWHERE.into(), false)),
            (None, true) => None,
        };
        let card = v_flex()
            .id("device-notice")
            .debug_selector(|| "device-notice".into())
            .occlude()
            .w(px(WIDTH))
            .gap(px(10.))
            .p(px(16.))
            .rounded(px(12.))
            .bg(palette.raised)
            .border_1()
            .border_color(palette.warning)
            .shadow(palette.pop_shadow(palette.border))
            .text_color(palette.foreground)
            .child(
                h_flex()
                    .items_start()
                    .gap(px(10.))
                    .child(
                        ui::icon(Lucide::TriangleAlert, palette.warning)
                            .size(px(16.))
                            .flex_none(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.strong)
                            .child(line),
                    ),
            )
            .when_some(note, |card, (text, error)| {
                card.child(
                    div()
                        .text_size(px(12.))
                        .text_color(if error { palette.destructive } else { palette.muted })
                        .child(text),
                )
            })
            .when_some(buttons, |card, buttons| card.child(buttons.justify_end()));
        Some(
            deferred(
                h_flex()
                    .absolute()
                    .bottom(px(OFFSET))
                    .left_0()
                    .right_0()
                    .justify_center()
                    .child(div().max_w(relative(0.94)).child(card)),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
#[path = "device_notice_tests.rs"]
mod tests;
