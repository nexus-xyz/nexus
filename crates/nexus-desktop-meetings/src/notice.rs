//! The meeting notice: one sheet that says the person must tell the other participants that Nexus takes notes. Before
//! a capture it offers Take Notes and Cancel; opened later from the menu, it offers Close only.

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::start::{NOTICE_CANCEL, NOTICE_CONTINUE, NOTICE_LINES, NOTICE_TITLE};

/// The sheet's size, for the window the app opens around it.
pub const WIDTH: f32 = 420.;
pub const HEIGHT: f32 = 220.;

/// A press on the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeEvent {
    /// Take Notes: the person read it; start the capture.
    Continue,
    /// Cancel or Close.
    Dismiss,
}

pub struct NoticeSheet {
    /// A capture waits on this sheet.
    before_capture: bool,
}

impl EventEmitter<NoticeEvent> for NoticeSheet {}

impl NoticeSheet {
    pub fn new(before_capture: bool) -> NoticeSheet {
        NoticeSheet { before_capture }
    }
}

fn button(
    id: &'static str,
    text: &'static str,
    primary: bool,
    palette: nexus_desktop_ui::palette::Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .px(px(14.))
        .py(px(6.))
        .rounded(px(8.))
        .cursor_pointer()
        .when(primary, |button| {
            button.bg(palette.primary).text_color(palette.primary_foreground)
        })
        .when(!primary, |button| {
            button.bg(palette.control_fill(false)).text_color(palette.foreground)
        })
        .child(text)
}

impl Render for NoticeSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = nexus_desktop_ui::palette::current(cx);
        let buttons = if self.before_capture {
            div()
                .flex()
                .gap(px(8.))
                .child(
                    button("meeting-notice-cancel", NOTICE_CANCEL, false, palette)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(NoticeEvent::Dismiss))),
                )
                .child(
                    button("meeting-notice-continue", NOTICE_CONTINUE, true, palette)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(NoticeEvent::Continue))),
                )
        } else {
            div().child(
                button("meeting-notice-close", "Close", true, palette)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(NoticeEvent::Dismiss))),
            )
        };
        div()
            .id("meeting-notice")
            .debug_selector(|| "meeting-notice".into())
            .size_full()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(20.))
            .bg(palette.background)
            .text_size(px(13.))
            .text_color(palette.foreground)
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(NOTICE_TITLE),
            )
            .children(
                NOTICE_LINES
                    .iter()
                    .map(|line| div().text_color(palette.secondary).child(*line)),
            )
            .child(div().flex_1())
            .child(div().flex().justify_end().child(buttons))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext};

    use super::{NoticeEvent, NoticeSheet};

    fn open(
        before_capture: bool,
        cx: &mut TestAppContext,
    ) -> (
        Entity<NoticeSheet>,
        Rc<RefCell<Vec<NoticeEvent>>>,
        &mut VisualTestContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_global(nexus_desktop_ui::palette::Theme(
                nexus_desktop_ui::palette::Palette::for_choice(
                    nexus_desktop_ui::palette::ThemeChoice::Light,
                    gpui_kit::WindowAppearance::Light,
                ),
            ));
        });
        let (sheet, cx) = cx.add_window_view(move |_, _| NoticeSheet::new(before_capture));
        let events = Rc::new(RefCell::new(Vec::new()));
        let seen = events.clone();
        cx.update(|_, cx| {
            cx.subscribe(&sheet, move |_, event: &NoticeEvent, _| seen.borrow_mut().push(*event))
                .detach()
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        (sheet, events, cx)
    }

    #[gpui_kit::test]
    fn before_a_capture_take_notes_continues(cx: &mut TestAppContext) {
        let (_sheet, events, cx) = open(true, cx);
        assert!(cx.debug_bounds("meeting-notice-cancel").is_some());
        let take = cx.debug_bounds("meeting-notice-continue").expect("Take Notes");
        cx.simulate_click(take.center(), Modifiers::default());
        assert_eq!(events.borrow().as_slice(), [NoticeEvent::Continue]);
    }

    #[gpui_kit::test]
    fn opened_later_it_only_closes(cx: &mut TestAppContext) {
        let (_sheet, events, cx) = open(false, cx);
        assert!(cx.debug_bounds("meeting-notice-continue").is_none());
        let close = cx.debug_bounds("meeting-notice-close").expect("Close");
        cx.simulate_click(close.center(), Modifiers::default());
        assert_eq!(events.borrow().as_slice(), [NoticeEvent::Dismiss]);
    }
}
