//! The window's side of Channels (`crates/nexus-desktop-channels`): whether the account has one, opening and closing it,
//! and where the person goes from it.
mod plan;
mod video;

use std::rc::Rc;

use gpui_kit::{prelude::*, *};
use nexus_board_client::Board;
use nexus_desktop_channels::{Channels, Host, Leave, Members, Region, Session};

use super::{Workspace, gateway_access::AccountGateway};

#[derive(Clone)]
pub(super) struct ChannelsOpen {
    entity: Entity<Channels>,
    title: Entity<Region>,
    nav: Entity<Region>,
    _events: Rc<Subscription>,
}

/// The window Channels shows in.
struct Shown(WeakEntity<Workspace>);

impl Host for Shown {
    fn video_player(
        &self,
        format: nexus_desktop_channels::VideoFormat,
        bytes: Vec<u8>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        Some(video::player(format, bytes, window, cx))
    }

    fn supports_plans(&self) -> bool {
        true
    }

    fn plan_models(&self, agent: nexus_board_client::ThreadAgent, cx: &App) -> Vec<nexus_desktop_channels::PlanModel> {
        use crate::models::effort;
        use nexus_board_client::ThreadAgent;
        use nexus_desktop_channels::PlanModel;
        use nexus_workbench::event::SessionAgent;
        let Some(owner) = self.0.upgrade() else {
            return Vec::new();
        };
        let agent = match agent {
            ThreadAgent::Codex => SessionAgent::Codex,
            ThreadAgent::Claude => SessionAgent::Claude,
        };
        let catalog = owner.read(cx).agent_catalog(agent);
        let levels = |id| {
            effort::options(agent, &catalog, id)
                .into_iter()
                .map(|(level, label)| (level.as_str(), label))
                .filter(|(value, _)| *value != "persistent")
                .collect()
        };
        let mut rows = vec![PlanModel {
            id: None,
            name: "Default model".into(),
            efforts: levels(None),
        }];
        for entry in &catalog {
            let id = effort::raw_id(&entry.id);
            if crate::code::is_default_entry(entry)
                || matches!(id, "" | "auto" | "default")
                || !id.bytes().all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
                || rows.iter().any(|m| m.id.as_deref() == Some(id))
            {
                continue;
            }
            rows.push(PlanModel {
                id: Some(id.to_owned()),
                name: if entry.name.is_empty() {
                    id.to_owned()
                } else {
                    entry.name.clone()
                },
                efforts: levels(Some(&entry.id)),
            });
        }
        rows
    }

    fn run_plan(
        &self,
        action: nexus_desktop_channels::PlanAction,
        cx: &mut Context<Channels>,
    ) -> Task<Result<(), &'static str>> {
        plan::run(self.0.clone(), action, cx)
    }

    fn visible(&self, cx: &App) -> bool {
        self.0
            .upgrade()
            .is_some_and(|owner| owner.read(cx).org_scope.active_board().is_some())
    }

    fn sidebar_width(&self, cx: &App) -> f32 {
        self.0.upgrade().map_or(0., |owner| {
            let ws = owner.read(cx);
            if ws.sidebar.open { ws.sidebar_room() } else { 0. }
        })
    }
}

impl ChannelsOpen {
    #[cfg(test)]
    pub(super) fn fixture(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self::new(None, window, cx)
    }

    fn new(session: Option<Session>, window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let host = Rc::new(Shown(cx.weak_entity()));
        let owner = cx.entity();
        let entity = cx.new(|cx| Channels::hosted(host, session, &owner, window, cx));
        let title = cx.new(|cx| Region::new(&entity, true, cx));
        let nav = cx.new(|cx| Region::new(&entity, false, cx));
        let events = cx.subscribe_in(&entity, window, |this, source, destination: &Leave, window, cx| {
            if matches!(destination, Leave::Marks) {
                cx.notify();
                return;
            }
            if matches!(destination, Leave::Show) {
                if this.org_scope.board.as_ref().is_some_and(|open| open.entity == *source)
                    && this.org_scope.active_board().is_none()
                {
                    Self::open(this, window, cx);
                }
                return;
            }
            if this.org_scope.active_board().is_none_or(|open| open.entity != *source) {
                return;
            }
            this.org_scope.board_active = false;
            match destination {
                Leave::Home | Leave::Show | Leave::Marks => {}
                Leave::FromMessage(quote) => {
                    this.start_new_session(window, cx);
                    // The user can review the quoted context and choose the project and agent before sending.
                    this.composer.text.update(cx, |input, cx| {
                        let before = input.value().len();
                        input.set_selected_range(before..before, cx);
                        let gap = if before == 0 { "" } else { "\n\n" };
                        input.insert(format!("{gap}{quote}\n\n"), window, cx);
                        input.focus(window, cx);
                    });
                }
            }
            cx.notify();
        });
        Self {
            entity,
            nav,
            title,
            _events: Rc::new(events),
        }
    }
}

/// Only send the current person's credential to their configured workspace.
fn workspace_matches(url: &str, org: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| {
        let path = u.path().strip_suffix('/').unwrap_or(u.path());
        !org.is_empty()
            && path.strip_prefix("/w/") == Some(org)
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
            && (u.scheme() == "https"
                || (u.scheme() == "http" && matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))))
    })
}

impl ChannelsOpen {
    fn target(workspace: &Workspace, cx: &App) -> Option<(AccountGateway, String)> {
        let account = workspace.org_scope.account(cx)?;
        let org = account.org_id.as_deref()?;
        let gateway = workspace.account_gateway()?;
        if account.personal || account.user_id.as_deref()?.trim().is_empty() || !gateway.current() {
            return None;
        }
        let url = crate::services::config::board_url(gateway.url(), org)?;
        workspace_matches(&url, org).then_some((gateway, url))
    }

    pub(super) fn available(workspace: &Workspace, cx: &App) -> bool {
        // A test's board has no session, and reads no server.
        #[cfg(test)]
        if let Some(board) = &workspace.org_scope.board
            && !board.entity.read(cx).signed_in()
        {
            return true;
        }
        Self::target(workspace, cx).is_some()
    }

    pub(super) fn prepare(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
        let Some((gateway, url)) = Self::target(workspace, cx) else {
            return;
        };
        let Some(account) = workspace.org_scope.account(cx) else {
            return;
        };
        let Some(user_id) = account.user_id.as_deref() else {
            return;
        };
        let actor = format!("nexus:user:{user_id}");
        let intro_key = format!("{url} {actor}");
        let members = Members::new(workspace.team_live(cx).members, user_id, &account.email);
        if let Some(open) = &workspace.org_scope.board {
            open.entity.update(cx, |view, cx| {
                view.refresh_account(&intro_key, members, window, cx);
            });
            return;
        }
        let Some(client) = gateway.live_client() else { return };
        let Some(token) = client.options().api_key.clone() else {
            return;
        };
        let Ok(board) = Board::new(&url, token) else { return };
        let session = Session {
            account: std::rc::Rc::new(gateway),
            board,
            name: account.org_name.clone(),
            own_name: account.name.clone(),
            agent: workspace.assistant_available(),
            intro_key,
            handles: members.handles,
            people: members.people,
            actor,
        };
        workspace.org_scope.board = Some(ChannelsOpen::new(Some(session), window, cx));
        cx.notify();
    }

    pub(super) fn open(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
        Self::prepare(workspace, window, cx);
        let Some(open) = workspace.org_scope.board.clone() else {
            return;
        };
        if !Self::available(workspace, cx) || !open.entity.read(cx).connected() {
            return;
        }
        workspace.close_overlay();
        workspace.org_scope.board_active = true;
        open.entity.update(cx, |this, cx| this.shown(window, cx));
        cx.notify();
    }

    pub(super) fn element(&self) -> AnyElement {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.entity.clone())
            .into_any_element()
    }

    pub(super) fn heading(&self) -> AnyElement {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.title.clone())
            .into_any_element()
    }

    pub(super) fn navigation(&self) -> AnyElement {
        self.nav.clone().into_any_element()
    }

    /// Whether a direct message waits for the person (`unread.rs` in the crate).
    pub(super) fn unread_direct(&self, cx: &App) -> bool {
        self.entity.read(cx).unread_direct()
    }

    pub(super) fn key(&self, key: &Keystroke, window: &mut Window, cx: &mut Context<Workspace>) -> bool {
        self.entity.update(cx, |this, cx| this.key(key, window, cx))
    }

    pub(super) fn toggle_nexus(&self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.entity.update(cx, |this, cx| this.toggle_nexus(window, cx));
    }

    pub(super) fn has_private_pane(&self, cx: &App) -> bool {
        self.entity.read(cx).has_private_pane()
    }
}

/// An OS notification may outlive the conversation or the sign-in it came from.
pub(crate) fn open_channel_mention(
    workspace: &mut Workspace,
    at: &nexus_desktop_services::notify::ChannelMention,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some((_, url)) = ChannelsOpen::target(workspace, cx) else {
        return;
    };
    let Some(account) = workspace.org_scope.account(cx) else {
        return;
    };
    let Some(user) = account.user_id.as_deref() else { return };
    if at.scope != format!("{url} nexus:user:{user}") {
        return;
    }
    if let Some(open) = workspace.org_scope.board.clone()
        && open.entity.update(cx, |view, cx| view.open_mention(at, window, cx))
    {
        ChannelsOpen::open(workspace, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::workspace_matches;

    #[test]
    fn board_requires_the_signed_in_workspace_and_a_trusted_transport() {
        assert!(workspace_matches("http://127.0.0.1:8080/w/test", "test"));
        assert!(workspace_matches("https://board.example/w/acme/", "acme"));
        assert!(!workspace_matches("https://board.example/w/", ""));
        for url in [
            "https://board.example/w/another",
            "https://board.example/w/acme/extra",
            "https://board.example/w/acme?query",
            "https://board.example/w/acme#fragment",
            "http://board.example/w/acme",
            "http://localhost.example/w/acme",
            "file:///w/acme",
            "https://name:password@host/w/acme",
        ] {
            assert!(!workspace_matches(url, "acme"), "{url}");
        }
    }
}
