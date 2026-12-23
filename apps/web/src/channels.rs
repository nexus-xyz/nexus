//! Channels in the browser: Desktop's own screens (`nexus-desktop-channels`), in the places Desktop's window gives them.
//! The Board row and the channel list are in the sidebar, the open channel's name in the head, and its messages where
//! the chat is.
//!
//! The page names the organization's Board (`route::Boot`) on its own origin: nexus.inc's server passes each request on
//! with the person's sign-in. A page that names none has no Channels, and shows no row for them.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_board_client::{Ask, Board, Shared};
use nexus_desktop_channels::{Account, Channels, Host, Leave, Members, Region};
use nexus_desktop_sidebar::rows::place_row;
use nexus_desktop_sidebar::view::{Sidebar, SidebarEvent};
use nexus_desktop_ui::buttons::{focusable, glyph};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::{self, Palette};
use nexus_desktop_ui::tokens;
use nexus_desktop_ui::tooltip::Tip;
use nexus_desktop_values::presence::Member;

use crate::app::NexusWeb;

/// Whether Channels are on screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Place {
    #[default]
    Closed,
    /// The person or the address asked for them. The next frame opens them, or later, once the app knows who is signed
    /// in.
    Wanted,
    Shown,
}

/// What the window holds for Channels.
#[derive(Default)]
pub struct ChannelsOpen {
    /// The Board's address and the way to its token.
    server: Option<(String, Shared<Ask>)>,
    /// Kept while the person is signed in, so a channel they come back to is as they left it.
    open: Option<Open>,
    place: Place,
}

struct Open {
    channels: Entity<Channels>,
    title: Entity<Region>,
    list: Entity<Region>,
    shown: Rc<Shown>,
    signed_in: Rc<Cell<bool>>,
    /// The Board and the person, as Channels name the two together.
    key: String,
    /// The people of the organization are being read.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    people: Option<Task<()>>,
    _leaves: Subscription,
}

/// The window, as Channels ask about it.
#[derive(Default)]
struct Shown {
    visible: Cell<bool>,
    sidebar: Cell<f32>,
}

impl Host for Shown {
    fn visible(&self, _: &App) -> bool {
        self.visible.get()
    }

    fn sidebar_width(&self, _: &App) -> f32 {
        self.sidebar.get()
    }
}

/// The sign-in Channels opened with. It ends with [`Open`].
struct SignedIn(Rc<Cell<bool>>);

impl Account for SignedIn {
    fn current(&self) -> bool {
        self.0.get()
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.signed_in.set(false);
    }
}

/// Whether `url` is the Board of the organization `tenant`: the person's token goes to no other.
fn is_board_of(url: &str, tenant: &str) -> bool {
    !tenant.is_empty() && url.rsplit('/').next() == Some(tenant)
}

impl ChannelsOpen {
    /// The Board this page names, and who hands out the token for it.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn served_by(url: String, ask: Shared<Ask>) -> ChannelsOpen {
        ChannelsOpen {
            server: Some((url, ask)),
            ..ChannelsOpen::default()
        }
    }

    /// The sign-in ended.
    pub(crate) fn sign_out(&mut self) {
        self.open = None;
        self.place = Place::Closed;
    }

    /// The person's organization has Channels.
    #[cfg(target_family = "wasm")]
    pub(crate) fn offered(&self) -> bool {
        self.open.is_some()
    }

    /// Whether Channels have the main column, or are about to.
    pub(crate) fn active(&self) -> bool {
        self.place != Place::Closed
    }

    fn set(&mut self, place: Place) {
        self.place = place;
        if let Some(open) = &self.open {
            open.shown.visible.set(place == Place::Shown);
        }
    }

    /// How much of the window the sidebar takes now.
    pub(crate) fn sidebar_takes(&self, width: f32) {
        if let Some(open) = &self.open {
            open.shown.sidebar.set(width);
        }
    }

    /// The open channel's name and its buttons, for the head.
    pub(crate) fn heading(&self) -> Option<AnyElement> {
        let open = self.open.as_ref().filter(|_| self.active())?;
        let slot = div().flex_1().min_w(px(0.)).h_full();
        Some(slot.child(open.title.clone()).into_any_element())
    }

    /// The channel in the main column. Empty until the app knows who is signed in.
    pub(crate) fn element(&self) -> AnyElement {
        let slot = div().flex_1().min_w(px(0.)).h_full();
        let channels = self.open.as_ref().map(|open| open.channels.clone());
        slot.children(channels).into_any_element()
    }

    /// The channel list, for the sidebar.
    pub(crate) fn list(&self, sb: &Sidebar) -> Option<AnyElement> {
        let open = self.open.as_ref().filter(|_| !sb.board_folded)?;
        Some(open.list.clone().into_any_element())
    }

    /// What is open, for the page's accessibility copy.
    #[cfg(target_family = "wasm")]
    pub(crate) fn spoken(&self, cx: &App) -> nexus_desktop_channels::Spoken {
        let open = self.open.as_ref();
        open.map(|open| open.channels.read(cx).spoken()).unwrap_or_default()
    }

    pub(crate) fn key(&self, key: &Keystroke, window: &mut Window, cx: &mut App) -> bool {
        let Some(open) = self.open.as_ref().filter(|_| self.place == Place::Shown) else {
            return false;
        };
        open.channels
            .clone()
            .update(cx, |channels, cx| channels.key(key, window, cx))
    }

    #[cfg(target_family = "wasm")]
    pub(crate) fn paste_images(&self, files: Vec<crate::images::Offered>, window: &mut Window, cx: &mut App) {
        let Some(open) = self.open.as_ref().filter(|_| self.place == Place::Shown) else {
            return;
        };
        open.channels
            .update(cx, |channels, cx| channels.paste_images(files, window, cx));
    }

    /// Desktop's Board row. A press opens Channels, and folds their list while they are open.
    pub(crate) fn row(&self, sb: &Sidebar, narrow: bool, palette: Palette) -> Option<AnyElement> {
        self.open.as_ref()?;
        let active = self.active();
        let folded = sb.board_folded;
        let (hint, chevron) = if folded {
            (tr("Expand Board"), Lucide::ChevronRight)
        } else {
            (tr("Collapse Board"), Lucide::ChevronDown)
        };
        let disclosure = h_flex()
            .id("board-disclosure")
            .debug_selector(|| "board-disclosure".into())
            .tip_icon(hint)
            .size(px(24.))
            .flex_none()
            .justify_center()
            .rounded(px(tokens::radius::CONTROL))
            .hover(move |style| style.bg(palette.hover))
            .child(glyph(chevron, palette.icon).size(px(14.)));
        let disclosure = focusable(disclosure, palette).on_click(sb.on(|sb, _, _, cx| {
            cx.stop_propagation();
            sb.toggle_board_group(cx);
        }));
        let row = place_row(
            "channels",
            Lucide::MessageCircle,
            tr("Board"),
            active && folded,
            palette,
        );
        let row = focusable(row.child(disclosure), palette).on_click(sb.on(move |sb, _, _, cx| {
            // In a narrow window the list covers the open channel, so a press always goes to it.
            if active && !narrow {
                sb.toggle_board_group(cx);
            } else {
                cx.emit(SidebarEvent::OpenChannels);
            }
        }));
        Some(row.into_any_element())
    }
}

impl NexusWeb {
    /// Opens Channels as they were last open, and gives them the address.
    pub(crate) fn open_channels(&mut self, cx: &mut Context<Self>) {
        let opens = !self.channels.active();
        self.want_channels(cx);
        if opens {
            self.set_address(true);
        }
    }

    /// Opens Channels in the next frame, with no change to the address.
    pub(crate) fn want_channels(&mut self, cx: &mut Context<Self>) {
        self.leave_settings();
        self.list_open = false;
        if self.channels.place != Place::Shown {
            self.channels.set(Place::Wanted);
        }
        cx.notify();
    }

    /// Puts the chat back in the main column. False: it was there.
    pub(crate) fn leave_channels(&mut self) -> bool {
        let left = self.channels.active();
        self.channels.set(Place::Closed);
        left
    }

    /// Makes Channels once Gateway has said who the person is, and shows them when they are asked for.
    pub(crate) fn follow_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // They draw with the palette of the window, as every view of Desktop's does.
        let palette = crate::shell::palette(window);
        if cx
            .try_global::<palette::Theme>()
            .is_none_or(|theme| theme.0.dark != palette.dark)
        {
            cx.set_global(palette::Theme(palette));
        }
        if self.channels.open.is_none() {
            self.channels.open = self.make_channels(window, cx);
        }
        if self.channels.place != Place::Wanted {
            return;
        }
        if let Some(open) = &self.channels.open {
            let channels = open.channels.clone();
            self.channels.set(Place::Shown);
            self.read_people(window, cx);
            channels.update(cx, |channels, cx| channels.shown(window, cx));
        } else if self.channels.server.is_none() || self.session().is_some_and(|session| session.account.is_some()) {
            // No Channels here: the address was for another organization, or is from before they went.
            self.leave_channels();
            self.set_address(false);
        }
    }

    fn make_channels(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Open> {
        let (url, ask) = self.channels.server.as_ref()?;
        let account = self.session()?.account.as_ref()?;
        let user = account.user.as_ref()?;
        let id = user.id.as_deref().filter(|id| !id.is_empty())?;
        if account.personal() || !is_board_of(url, account.tenant.id.as_deref()?) {
            return None;
        }
        let board = Board::asking(url, ask.clone())
            .inspect_err(|error| log::warn!("Channels: {error}"))
            .ok()?;
        let actor = format!("nexus:user:{id}");
        let key = format!("{url} {actor}");
        let people = Members::new(Vec::new(), id, user.email.as_deref().unwrap_or_default());
        let signed_in = Rc::new(Cell::new(true));
        let shown = Rc::<Shown>::default();
        let session = nexus_desktop_channels::Session {
            account: Rc::new(SignedIn(signed_in.clone())),
            board,
            name: account.organization().unwrap_or_default().to_owned(),
            own_name: account.person().unwrap_or_default(),
            // The private Nexus pane is Desktop's alone for now.
            agent: false,
            intro_key: key.clone(),
            actor,
            people: people.people,
            handles: people.handles,
        };
        let host = shown.clone();
        let channels = cx.new(|cx| Channels::hosted(host, Some(session), window, cx));
        Some(Open {
            title: cx.new(|cx| Region::new(&channels, true, cx)),
            list: cx.new(|cx| Region::new(&channels, false, cx)),
            _leaves: cx.subscribe_in(&channels, window, Self::on_leave),
            channels,
            shown,
            signed_in,
            key,
            people: None,
        })
    }

    /// The person goes somewhere from Channels, or to them from their list.
    fn on_leave(&mut self, _: &Entity<Channels>, to: &Leave, window: &mut Window, cx: &mut Context<Self>) {
        match to {
            Leave::Marks => cx.notify(),
            Leave::Show => self.open_channels(cx),
            _ if !self.channels.active() => {}
            Leave::Home => {
                self.leave_channels();
                self.set_address(true);
                self.composer.update(cx, |composer, cx| composer.focus(window, cx));
                cx.notify();
            }
            Leave::OpenSession(id) => self.open_chat(id.clone(), cx),
            Leave::FromMessage(quote) => {
                self.new_chat(window, cx);
                // What was written for the new chat before stays, over the quote. The person reads both before sending.
                self.drafts.open(&None, &self.composer, window, cx);
                self.composer.update(cx, |composer, cx| {
                    let end = composer.value().len();
                    composer.set_selected_range(end..end, cx);
                    let gap = if end == 0 { "" } else { "\n\n" };
                    composer.insert(format!("{gap}{quote}\n\n"), window, cx);
                });
            }
        }
    }

    /// Reads the people of the organization, for their names and for mentions. Desktop has them from its sidebar.
    #[cfg(target_family = "wasm")]
    fn read_people(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(token) = self.session().map(|session| session.token.clone()) else {
            return;
        };
        let reading = cx.spawn_in(window, async move |this, cx| {
            let people = match crate::gateway::people(&token).await {
                Ok(people) => people,
                Err(error) => return log::warn!("people: {error}"),
            };
            this.update_in(cx, |this, window, cx| this.set_people(people, window, cx))
                .ok();
        });
        if let Some(open) = &mut self.channels.open {
            open.people = Some(reading);
        }
    }

    #[cfg(not(target_family = "wasm"))]
    fn read_people(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn set_people(&mut self, people: Vec<Member>, window: &mut Window, cx: &mut Context<Self>) {
        let user = self
            .session()
            .and_then(|session| session.account.as_ref()?.user.clone());
        if let (Some(open), Some(user)) = (&self.channels.open, user) {
            let id = user.id.unwrap_or_default();
            let people = Members::new(people, &id, user.email.as_deref().unwrap_or_default());
            open.channels.update(cx, |channels, cx| {
                channels.refresh_account(&open.key, people, window, cx);
            });
        }
    }
}
