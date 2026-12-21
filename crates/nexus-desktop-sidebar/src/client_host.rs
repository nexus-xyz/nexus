//! The sidebar's host over the core protocol (`docs/protocol`): the session rows come from a server through its
//! client, and the window still draws the panel. The app's Workspace stays the host until its rows read the feed.

use std::rc::Rc;

use gpui_kit::{AnyElement, App, Context, Entity, ScrollHandle, Subscription, Window};
use nexus_desktop_protocol::SessionsFeed;
use nexus_desktop_ui::palette::ThemeChoice;

use crate::edge_cue::{Cue, Snapshot, Target};
use crate::host::SidebarHost;
use crate::session_drop::Place;
use crate::view::Sidebar;

pub struct ClientHost {
    sessions: Entity<SessionsFeed>,
    /// What only a window can do: draw the panel and move its list.
    window: Rc<dyn SidebarHost>,
}

impl ClientHost {
    pub fn new(sessions: Entity<SessionsFeed>, window: Rc<dyn SidebarHost>) -> Self {
        ClientHost { sessions, window }
    }

    /// The live session rows, for the window that draws them.
    pub fn sessions(&self) -> &Entity<SessionsFeed> {
        &self.sessions
    }
}

impl SidebarHost for ClientHost {
    fn observe(&self, cx: &mut Context<Sidebar>) -> Option<Subscription> {
        let sessions = cx.observe(&self.sessions, |_, _, cx| cx.notify());
        Some(match self.window.observe(cx) {
            Some(window) => Subscription::join(sessions, window),
            None => sessions,
        })
    }

    fn render_panel(&self, sidebar: &Sidebar, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        self.window.render_panel(sidebar, window, cx)
    }

    fn theme(&self, cx: &App) -> Option<ThemeChoice> {
        self.window.theme(cx)
    }

    fn filtering(&self, cx: &App) -> bool {
        self.window.filtering(cx)
    }

    fn edge_cue(&self, snapshot: &Snapshot, cx: &App) -> Option<Cue> {
        self.window.edge_cue(snapshot, cx)
    }

    fn go_to_waiting(&self, target: &Target, list: &ScrollHandle, window: &mut Window, cx: &mut App) {
        self.window.go_to_waiting(target, list, window, cx);
    }

    fn unfold(&self, place: &Place, cx: &mut App) {
        self.window.unfold(place, cx);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use futures::{FutureExt as _, StreamExt as _};
    use gpui_kit::{AppContext as _, TestAppContext};
    use nexus_desktop_composer::status_marks::Marks;
    use nexus_desktop_protocol::GpuiRuntime;
    use nexus_desktop_services::paths::IsolatedAppSettings;
    use nexus_protocol::args::WatchSessionsArgs;
    use nexus_protocol_client::transport::{Incoming, ServerSide, pair};
    use nexus_protocol_client::{Client, Config};
    use serde_json::{Value, json};

    use super::*;
    use crate::edge_cue::EdgeCue;
    use crate::filter::SidebarFilter;

    /// A window with nothing of its own to tell.
    struct StillWindow;

    impl SidebarHost for StillWindow {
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

    fn answer(server: &mut ServerSide, reply: impl Fn(&Value) -> Value, cx: &mut TestAppContext) {
        cx.run_until_parked();
        let frame = server.try_receive().expect("a frame");
        let frame: Value = serde_json::from_str(&frame).expect("JSON");
        server.send(Incoming::Text(reply(&frame).to_string()));
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn the_sidebar_draws_again_when_a_server_tells_of_a_session(cx: &mut TestAppContext) {
        let _settings = IsolatedAppSettings::new();
        let (transport, mut connections) = pair();
        let config = Config::new("test", "1", "t".to_owned());
        let (client, driver) = Client::new(config, transport, GpuiRuntime::new(cx.executor()));
        cx.executor().spawn(driver.run()).detach();
        cx.run_until_parked();
        let mut server = connections.next().now_or_never().flatten().expect("a connection");
        let hello = json!({"hello": {
            "protocol": 2, "server": {"kind": "engine", "version": "1", "connection": "co_1"},
            "features": ["sessions"], "auth": null, "now": "2026-12-21T07:00:00Z",
            "limits": {
                "frameBytes": 1000, "pingIntervalMs": 20000, "quietTimeoutMs": 45000, "reconnectBaseMs": 1000,
                "reconnectMaxMs": 30000,
            },
        }});
        answer(&mut server, |_| hello.clone(), cx);

        let sessions = cx.new(|cx| SessionsFeed::new(&client, WatchSessionsArgs::default(), cx));
        let host: Rc<dyn SidebarHost> = Rc::new(ClientHost::new(sessions.clone(), Rc::new(StillWindow)));
        let sidebar = cx.update(|cx| {
            let filter = SidebarFilter::default();
            let marks = Marks::new(&filter.scroll, cx);
            let cue = EdgeCue::new(host.clone(), &marks, &filter.scroll, cx);
            cx.new(|cx| Sidebar::new(host, filter, marks, cue, cx))
        });
        let drawn = Rc::new(Cell::new(0));
        let seen = Rc::clone(&drawn);
        let _drawing = cx.update(|cx| cx.observe(&sidebar, move |_, _| seen.set(seen.get() + 1)));

        answer(&mut server, |call| json!({"id": call["id"], "ok": {"sub": 1}}), cx);
        let before = drawn.get();
        let row = json!({
            "id": "cs_a", "kind": "code", "title": "A", "state": "running", "busy": true, "openPrompts": 0,
            "queued": 0, "where": {"kind": "cloud", "machine": "cm_1"}, "org": "org_1", "project": null,
            "agent": "claude", "model": null, "parent": null, "archived": false,
            "createdAt": "2026-12-21T06:30:00Z", "updatedAt": "2026-12-21T06:59:00Z",
        });
        let push = json!({"event": "sessionsChanged", "sub": 1, "payload": {
            "reset": true, "more": false, "rows": [row], "removed": [],
        }});
        server.send(Incoming::Text(push.to_string()));
        cx.run_until_parked();
        assert_eq!(drawn.get(), before + 1);
        sessions.read_with(cx, |feed, _| assert_eq!(feed.list().rows()[0].title, "A"));
    }
}
