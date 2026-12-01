use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use nexus_workbench::WatchNoticeLimit;

use super::{Palette, SubsessionsPage, ui};

const LABEL: &str = "Wake-ups from finished commands";
const FIELD: &str = "watch-notice-limit";
const DETAIL: &str =
    "Set how many watched commands can wake a session before you send a message. Enter a number or Unlimited.";

pub(super) struct WatchNoticeInput {
    number: Entity<InputState>,
    problem: Option<String>,
}

impl WatchNoticeInput {
    pub(super) fn new(window: &mut Window, cx: &mut Context<SubsessionsPage>) -> (Self, Subscription) {
        let number = cx.new(|cx| InputState::new(window, cx).default_value(display(WatchNoticeLimit::default())));
        let subscription = cx.subscribe_in(
            &number,
            window,
            |page: &mut SubsessionsPage, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } | InputEvent::Blur => page.commit_watch_notice_limit(window, cx),
                InputEvent::Change => {
                    page.watch_notice.problem = None;
                    cx.notify();
                }
                _ => {}
            },
        );
        (Self { number, problem: None }, subscription)
    }

    pub(super) fn sync(&mut self, limit: WatchNoticeLimit, window: &mut Window, cx: &mut App) {
        if !self.number.read(cx).focus_handle(cx).is_focused(window) {
            self.show(limit, window, cx);
            self.problem = None;
        }
    }

    fn show(&self, limit: WatchNoticeLimit, window: &mut Window, cx: &mut App) {
        let text = display(limit);
        if self.number.read(cx).value().as_ref() != text {
            self.number.update(cx, |state, cx| state.set_value(text, window, cx));
        }
    }
}

fn display(limit: WatchNoticeLimit) -> String {
    limit.cap().map_or_else(|| "Unlimited".into(), |cap| cap.to_string())
}

fn parse(text: &str) -> Option<WatchNoticeLimit> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("Unlimited") {
        Some(WatchNoticeLimit::UNLIMITED)
    } else {
        WatchNoticeLimit::try_from(Some(text.parse().ok()?)).ok()
    }
}

impl SubsessionsPage {
    fn commit_watch_notice_limit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        let Some(limit) = parse(self.watch_notice.number.read(cx).value().as_ref()) else {
            self.watch_notice.problem = Some(format!(
                "Enter a whole number from 1 to {}, or Unlimited.",
                WatchNoticeLimit::MAX,
            ));
            cx.notify();
            return;
        };
        self.watch_notice.problem = None;
        self.watch_notice.show(limit, window, cx);
        if self.settings.watch_notice_limit != limit {
            self.save(move |settings| settings.watch_notice_limit = limit, window, cx);
        }
        cx.notify();
    }

    pub(super) fn watch_notice_row(&self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let detail = self.watch_notice.problem.as_deref().unwrap_or(DETAIL).to_owned();
        let control = div()
            .w(px(110.))
            .child(Input::new(&self.watch_notice.number).disabled(self.locked()));
        let row = ui::setting(LABEL, detail, control, palette);
        match &self.device {
            Some(device) => {
                device
                    .settings_fields
                    .field(FIELD, row, Some(self.watch_notice.number.read(cx).focus_handle(cx)), cx)
            }
            None => row,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn watch_notice_input_accepts_whole_numbers_and_unlimited() {
        for (text, cap) in [("1", Some(1)), (" 1000 ", Some(1000)), ("unlimited", None)] {
            assert_eq!(parse(text).expect("valid input").cap(), cap);
        }
        for text in ["", "0", "1001", "-1", "1.5", "one"] {
            assert_eq!(parse(text), None, "{text:?}");
        }
    }
}
