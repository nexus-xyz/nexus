use super::chat_row;
use crate::edge_cue::{Cue, EdgeCue, Snapshot, Target};
use crate::filter::SidebarFilter;
use crate::host::SidebarHost;
use crate::session_drop::Place;
use crate::view::Sidebar;
use gpui_kit::base::Root;
use gpui_kit::component::v_flex;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyUpEvent,
    Keystroke, ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, Subscription, TestAppContext,
    VisualTestContext, Window, div, px,
};
use nexus_client_core::chat::SessionSummary;
use nexus_desktop_ui::palette::{Palette, ThemeChoice};
use nexus_desktop_ui::status_marks::Marks;
use std::cell::Cell;
use std::rc::Rc;

struct NoWindow;

impl SidebarHost for NoWindow {
    fn observe(&self, _: &mut Context<Sidebar>) -> Option<Subscription> {
        None
    }

    fn render_panel(&self, _: &Sidebar, _: &mut Window, _: &mut App) -> Option<AnyElement> {
        None
    }

    fn theme(&self, _: &App) -> Option<ThemeChoice> {
        None
    }

    fn filtering(&self, _: &App) -> bool {
        false
    }

    fn edge_cue(&self, _: &Snapshot, _: &App) -> Option<Cue> {
        None
    }

    fn go_to_waiting(&self, _: &Target, _: &ScrollHandle, _: &mut Window, _: &mut App) {}

    fn unfold(&self, _: &Place, _: &mut App) {}
}

fn chat(id: &str, title: &str) -> SessionSummary {
    SessionSummary {
        id: id.into(),
        title: title.into(),
        day: Some(0),
        at_ms: Some(0),
    }
}

fn chats() -> [SessionSummary; 3] {
    [
        chat("rest", "A chat at rest"),
        chat(
            "active",
            "A long active chat title that stays readable beside the open chat",
        ),
        chat("answering", "A long chat title while Nexus answers in this sidebar row"),
    ]
}

struct Probe {
    sidebar: Entity<Sidebar>,
    anchor: FocusHandle,
    anchor_clicks: Rc<Cell<usize>>,
    row_clicks: Rc<[Cell<usize>; 3]>,
    chats: [SessionSummary; 3],
    palette: Palette,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar = self.sidebar.read(cx);
        let palette = self.palette;
        let anchor = div()
            .id("before")
            .h(px(32.))
            .w_full()
            .track_focus(&self.anchor)
            .on_click({
                let clicks = self.anchor_clicks.clone();
                move |_, _, _| clicks.set(clicks.get() + 1)
            })
            .child("Before the chats");
        let rest = chat_row(sidebar, &self.chats[0], false, false, false, None, false, palette).on_click({
            let clicks = self.row_clicks.clone();
            move |_, _, _| clicks[0].set(clicks[0].get() + 1)
        });
        let active = chat_row(sidebar, &self.chats[1], true, false, false, None, true, palette).on_click({
            let clicks = self.row_clicks.clone();
            move |_, _, _| clicks[1].set(clicks[1].get() + 1)
        });
        let answering = chat_row(sidebar, &self.chats[2], true, true, false, None, true, palette).on_click({
            let clicks = self.row_clicks.clone();
            move |_, _, _| clicks[2].set(clicks[2].get() + 1)
        });
        v_flex()
            .size_full()
            .child(anchor)
            .child(rest)
            .child(active)
            .child(answering)
    }
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn sidebar_fixture(cx: &mut TestAppContext) -> Entity<Sidebar> {
    cx.update(|cx| {
        let host: Rc<dyn SidebarHost> = Rc::new(NoWindow);
        let filter = SidebarFilter::default();
        let marks = Marks::new(&filter.scroll, cx);
        let cue = EdgeCue::new(host.clone(), &marks, &filter.scroll, cx);
        cx.new(|cx| Sidebar::new(host, filter, marks, cue, cx))
    })
}

#[gpui_kit::test]
fn tab_reaches_each_chat_row_and_space_opens_it(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let palette = Palette::nexus(false);
    let anchor = cx.update(|cx| cx.focus_handle().tab_stop(true).tab_index(0));
    let anchor_clicks: Rc<Cell<usize>> = Rc::new(Cell::new(0));
    let row_clicks: Rc<[Cell<usize>; 3]> = Rc::new(std::array::from_fn(|_| Cell::new(0)));
    let chats = chats();
    let sidebar = sidebar_fixture(cx);
    let anchor_for_probe = anchor.clone();
    let anchor_clicks_for_probe = anchor_clicks.clone();
    let row_clicks_for_probe = row_clicks.clone();
    let (_root, cx) = cx.add_window_view(move |window, cx| {
        let probe = cx.new(|_| Probe {
            sidebar,
            anchor: anchor_for_probe,
            anchor_clicks: anchor_clicks_for_probe,
            row_clicks: row_clicks_for_probe,
            chats,
            palette,
        });
        Root::new(probe, window, cx)
    });
    cx.update(|window, cx| window.focus(&anchor, cx));
    draw(cx);
    for (index, clicks) in row_clicks.iter().enumerate() {
        cx.simulate_keystrokes("tab");
        if index == 0 {
            cx.simulate_resize(gpui_kit::size(px(860.), px(600.)));
        }
        draw(cx);
        let space = Keystroke::parse("space").expect("space key");
        cx.simulate_keystrokes("space");
        cx.simulate_event(KeyUpEvent { keystroke: space });
        draw(cx);
        assert_eq!(clicks.get(), 1, "Tab reaches chat row {index} and Space opens it");
    }
    assert_eq!(anchor_clicks.get(), 0, "Tab leaves the control before the rows");
}

#[gpui_kit::test]
fn chat_rows_expose_an_accessible_role_and_label(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let palette = Palette::nexus(false);
    let chats = chats();
    let sidebar = sidebar_fixture(cx);
    sidebar.read_with(cx, |sidebar, _| {
        for (index, session) in chats.iter().enumerate() {
            let selected = index > 0;
            let answering = index == 2;
            let row = chat_row(sidebar, session, selected, answering, false, None, true, palette);
            let role = gpui_kit::Element::a11y_role(&row);
            assert_eq!(
                role,
                Some(gpui::accesskit::Role::Button),
                "chat row {} has a Button role",
                session.id
            );
            let mut node = gpui::accesskit::Node::new(role.expect("chat row role checked"));
            gpui_kit::Element::write_a11y_info(&row, &mut node);
            assert_eq!(
                node.label(),
                Some(session.title.as_str()),
                "chat row {} label names the chat",
                session.id
            );
        }
    });
}
