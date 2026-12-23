//! The window's side of Channels (`crates/nexus-desktop-channels`): whether the account has one, opening and closing it,
//! and where the person goes from it.
use std::rc::Rc;

use gpui_kit::{prelude::*, *};
use nexus_board_client::Board;
use nexus_desktop_channels::{Channels, Host, Leave, Members, Presence, Region, Session, Teammate};

use super::{Workspace, gateway_access::AccountGateway};
use crate::pages::members_presence::{Status, Team};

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

    fn teammate(&self, user: &str, cx: &App) -> Option<Teammate> {
        teammate(&self.0.upgrade()?.read(cx).team_live(cx), user)
    }
}

fn teammate(team: &Team, id: &str) -> Option<Teammate> {
    if !team.shown() {
        return None;
    }
    let own = team.own.as_ref().is_some_and(|member| member.user_id == id);
    let person = if own {
        team.own.as_ref()?
    } else {
        team.members.iter().find(|member| member.user_id == id)?
    };
    Some(Teammate {
        email: person.email.clone(),
        status: match team.live(id, own)?.status {
            Status::Active | Status::Idle => Presence::Online,
            Status::Offline => Presence::Offline,
            Status::Hidden => Presence::Hidden,
        },
    })
}

impl ChannelsOpen {
    #[cfg(test)]
    pub(super) fn fixture(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self::new(None, window, cx)
    }

    fn new(session: Option<Session>, window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let host = Rc::new(Shown(cx.weak_entity()));
        let entity = cx.new(|cx| Channels::hosted(host, session, window, cx));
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
                Leave::OpenSession(id) => this.open_code(id, window, cx),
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
            && org
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
            && path.strip_prefix("/w/") == Some(org)
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
            && (u.scheme() == "https"
                || (u.scheme() == "http" && matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))))
    })
}

/// This computer's own address first, then Gateway's, then the beta's for the pilot organization.
fn resolve_board(
    configured: Option<String>,
    discovered: Option<&str>,
    pilot: impl FnOnce() -> Option<String>,
    org: &str,
) -> Option<String> {
    // Only a local override can opt into HTTP on loopback. Invalid overrides fail closed.
    let url = configured
        .or_else(|| discovered.filter(|url| url.starts_with("https://")).map(str::to_owned))
        .or_else(pilot)?;
    workspace_matches(&url, org).then_some(url)
}

impl ChannelsOpen {
    fn target(workspace: &Workspace, cx: &App) -> Option<(AccountGateway, String)> {
        let account = workspace.org_scope.account(cx)?;
        let gateway = workspace.account_gateway()?;
        if account.user_id.as_deref()?.trim().is_empty() || !gateway.current() {
            return None;
        }
        if let Some(configured) = crate::services::config::gateway_url()
            && configured.trim_end_matches('/') != gateway.url().trim_end_matches('/')
        {
            return None;
        }
        let org = account.org_id.as_deref()?;
        let url = resolve_board(
            crate::services::config::board_override(),
            account.board_url.as_deref(),
            || crate::services::config::board_url(gateway.url(), org).filter(|_| !account.personal),
            org,
        )?;
        Some((gateway, url))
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

#[cfg(test)]
mod tests {
    use super::{Presence, Team, resolve_board, teammate, workspace_matches};
    use nexus_desktop_core::presence::Member;

    #[test]
    fn board_requires_the_signed_in_workspace_and_a_trusted_transport() {
        assert!(workspace_matches("http://127.0.0.1:8080/w/test", "test"));
        assert!(workspace_matches("https://board.example/w/acme/", "acme"));
        assert!(!workspace_matches("https://board.example/w/", ""));
        for org in ["a/b", "..", "a%2Fb", "a?token", "a#part", "a b"] {
            assert!(!workspace_matches(&format!("https://board.example/w/{org}"), org));
        }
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

    #[test]
    fn discovers_only_the_active_board_and_respects_explicit_configuration() {
        let board = "https://board.example/w/team";
        let local = "http://localhost:4000/w/team";
        let resolve = |configured: Option<&str>, discovered, org| {
            resolve_board(configured.map(str::to_owned), discovered, || None, org)
        };
        assert_eq!(resolve(None, Some(board), "team").as_deref(), Some(board));
        assert_eq!(resolve(Some(local), Some(board), "team").as_deref(), Some(local));
        assert_eq!(resolve(Some("invalid"), Some(board), "team"), None);
        assert_eq!(resolve(None, Some(board), "other"), None);
        assert_eq!(resolve(None, Some(local), "team"), None);
        assert_eq!(resolve(None, None, "team"), None);
    }

    #[test]
    fn the_pilots_board_shows_until_gateway_names_one() {
        let pilot = || Some("https://pilot.example/w/team".to_owned());
        assert_eq!(resolve_board(None, None, pilot, "team"), pilot());
        let board = "https://board.example/w/team";
        assert_eq!(resolve_board(None, Some(board), pilot, "team").as_deref(), Some(board));
    }

    #[test]
    fn presence_requires_a_matching_visible_record() {
        let person = Member {
            user_id: "u".into(),
            name: None,
            email: None,
            online: true,
            activity: None,
        };
        let status = |team: &Team, id| teammate(team, id).map(|person| person.status);
        let mut team = Team {
            members: vec![person.clone()],
            ..Team::default()
        };
        assert_eq!(status(&team, "u"), None);
        team.loaded = true;
        assert_eq!(status(&team, "other"), None);
        assert_eq!(status(&team, "u"), Some(Presence::Online));
        team.members[0].online = false;
        assert_eq!(status(&team, "u"), Some(Presence::Offline));
        team.members.clear();
        team.own = Some(person);
        team.show_online = Some(false);
        assert_eq!(status(&team, "u"), Some(Presence::Hidden));
        team.unavailable = true;
        assert_eq!(status(&team, "u"), None);
    }
}
