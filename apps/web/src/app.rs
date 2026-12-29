//! The app's one window: Desktop's frame, head and sidebar (`shell.rs`), and the open chat with its composer beside
//! them (`chat.rs`).
//!
//! Each chat has its own address (`route`): opening one adds it to the tab's history, Back and Forward reopen it,
//! and a reload or a copied link opens it again.
//!
//! Sign-in, sign-up, onboarding and sign-out stay nexus.inc's own pages: the page that serves this app is behind
//! nexus.inc's sign-in, and its boot data says where Sign out goes (`route::Links`). Served anywhere else (a static
//! preview), the app has no sign-in and offers a preview with sample chats instead.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, FontWeight, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, TaskExt as _, Window, div, px,
};

use crate::assistant_place::AssistantOpen;
#[cfg(target_family = "wasm")]
use crate::browser;
use crate::channels::ChannelsOpen;
use crate::chat::{ASK, hold_focus};
use crate::chats::KeptSidebar;
use crate::cloud::settings::{Settings, Subject};
use crate::cloud::{Cloud, Listed, Unsent};
use crate::code::{Asked, CodeSession, Tab};
use crate::composer::{Drafts, Kept};
use crate::conversation::{Conversation, State, Waiting};
use crate::elsewhere::NOT_AVAILABLE;
use crate::fonts;
#[cfg(target_family = "wasm")]
use crate::gateway;
use crate::gateway::{Account, Failure, Session};
use crate::images::Message;
use crate::inbox::Inbox;
use crate::lines::{Kind, Line};
use crate::model_menu::{self, ModelMenu};
use crate::route::{self, History, Links, PREVIEW_ORG, Route};
use crate::search;
use crate::settings::SettingsOpen;
use crate::skills::Skills;
use crate::transcript::Transcript;
use nexus_desktop_ui::floating_dock::DockHeight;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::{buttons, kit_theme, tokens};
use nexus_view_models::sidebar::{Arrangement, DEFAULT_SECTION, Sidebar, project_key};

/// Where the app stands with the person's sign-in.
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// Asking nexus.inc for a token.
    Starting,
    /// No nexus.inc sign-in on this origin.
    SignedOut,
    /// Signed in, but the organization in the address is not one of the person's.
    NoAccess,
    /// Signed in, or the preview with sample chats.
    Ready,
}

/// The chat on the right, as the window draws it now ([`Conversation`] holds it).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OpenChat {
    /// None: a new chat, made on its first message.
    pub id: Option<String>,
    /// A Code session: [`CodeSession`] draws it.
    pub code: bool,
    pub title: String,
    pub messages: Vec<Line>,
    /// The answer that streams, as much as shows now. Empty while Nexus only thinks.
    pub streaming: Option<SharedString>,
    /// Nexus has no chat with this id (deleted, or a wrong link).
    pub missing: bool,
    /// Its messages are on their way.
    pub loading: bool,
    /// Nexus answers here, and can be told to stop.
    pub stoppable: bool,
    /// The messages that wait for this answer to end.
    pub waiting: Vec<Waiting>,
    /// Why it did not open, its last message did not go out, or its last answer failed.
    pub trouble: Option<SharedString>,
    /// "Try again" does something: it opens the chat, or asks the last question once more.
    pub again: bool,
}

impl OpenChat {
    /// A new chat with nothing sent yet: the page draws its question and the composer in the middle. A chat that did not
    /// load is not one.
    pub fn is_empty(&self) -> bool {
        self.id.is_none() && self.rows() == 0
    }

    /// The rows of the transcript: the messages, and the answer that streams.
    pub fn rows(&self) -> usize {
        self.messages.len() + usize::from(self.streaming.is_some())
    }

    /// The first row that differs in `other`. None: they show the same rows.
    fn first_change(&self, other: &OpenChat) -> Option<usize> {
        let row = |chat: &OpenChat, at: usize| match chat.messages.get(at) {
            Some(line) => Some((false, line.clone())),
            None if at < chat.rows() => {
                let text = chat.streaming.clone().unwrap_or_default();
                Some((true, Line::new(Kind::Answer, text)))
            }
            None => None,
        };
        (0..self.rows().max(other.rows())).find(|at| row(self, *at) != row(other, *at))
    }
}

pub struct NexusWeb {
    phase: Phase,
    session: Option<Session>,
    /// The preview: sample chats, answers written here.
    pub(crate) preview: bool,
    /// The connection to Nexus, the chat list and the chats.
    pub(crate) cloud: Entity<Cloud>,
    chat: Entity<Conversation>,
    /// `chat` as a Code session, when it is one.
    pub(crate) code: Option<Entity<CodeSession>>,
    /// Hears `chat` change, and what `code` asks for.
    _chat_changes: Vec<Subscription>,
    open: OpenChat,
    /// The sidebar as it draws, and [`Self::whole`].
    drawn_sidebar: KeptSidebar,
    whole_sidebar: KeptSidebar,
    /// The base path of the app's addresses (`route::base`).
    base: String,
    /// nexus.inc's sign-in, sign-out and session route for this page. Native builds sign in nowhere.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) links: Links,
    /// The org slug in the address. None until nexus.inc names it.
    pub(crate) org: Option<String>,
    /// Reads the person's accounts for the switcher (`accounts.rs`). None: nobody signed in here.
    pub(crate) read_orgs: Option<crate::gateway::ReadOrgs>,
    /// The switcher's list on its way. A new read drops the one before.
    pub(crate) reading_orgs: Option<Task<()>>,
    /// Where the switcher went: a native build has no page to load.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) went_to: Option<String>,
    /// The tab's title as last set.
    shown_title: String,
    /// In a narrow window, whether the chat list fills it (else the open chat does). It starts true on a home
    /// address, so a phone draws the list's empty column from the first frame, the same as the page's loading shell.
    pub(crate) list_open: bool,
    /// Where the page is in the tab's history, for the head's Back and Forward.
    pub(crate) history: History,
    /// The window's text for screen readers and the browser's find.
    #[cfg(target_family = "wasm")]
    mirror: Option<crate::a11y::Mirror>,
    /// What is wrong now, in a sentence: the connection, else the open chat.
    pub(crate) error: Option<SharedString>,
    /// Why a paste gave nothing (`paste.rs`, `images.rs`).
    pub(crate) paste_note: Option<SharedString>,
    pub(crate) composer: Entity<TextareaState>,
    /// The model of the open chat (`model_menu.rs`).
    pub(crate) model_menu: Entity<ModelMenu>,
    /// The composer's `/` menu (`skills.rs`).
    pub(crate) skills: Skills,
    /// The search over the page, while it is open (`search.rs`).
    pub(crate) search: Option<search::Open>,
    /// The person drags files over the page.
    pub(crate) files_over: bool,
    /// How many pastes, drops and picks are being read, and whether the message goes out after them.
    pub(crate) attaching: usize,
    pub(crate) send_when_ready: bool,
    /// The person signs out, so this page leaves nothing behind.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    signing_out: bool,
    /// The field is about to get the text that was copied with an image.
    pub(crate) words_follow: bool,
    /// The composer's placeholder as last set.
    pub(crate) placeholder: &'static str,
    /// Whether the composer's text has wrapped, so its button has a row of its own.
    pub(crate) composer_stacked: Rc<Cell<bool>>,
    /// The unsent text of the other chats, and the unsent images of all.
    pub(crate) drafts: Drafts,
    pub(crate) transcript: Transcript,
    /// The next frame puts the caret in the composer: a chat opened, so typing goes to it with no click first. Not in
    /// a narrow window, where it would raise a phone's keyboard over the chat.
    pub(crate) wants_caret: bool,
    /// The height of the composer floating over the transcript's foot.
    pub(crate) dock: DockHeight,
    /// The message just copied: its button shows a check until the reset runs.
    pub(crate) copied: Option<usize>,
    pub(crate) _copied_reset: Option<Task<()>>,
    /// Desktop's frame and sidebar (`shell.rs`).
    pub(crate) shell: crate::shell::Shell,
    /// The Inbox, over the open chat (`inbox.rs`).
    pub(crate) inbox: Inbox,
    /// Channels, over the open chat (`channels.rs`).
    pub(crate) channels: ChannelsOpen,
    /// The Assistant, over the open chat (`assistant_place.rs`).
    pub(crate) assistant: AssistantOpen,
    /// Settings, over the open chat or channel (`settings.rs`).
    pub(crate) settings: SettingsOpen,
    /// The address names a page this app does not have (`elsewhere.rs`).
    pub(crate) elsewhere: Option<String>,
    /// The organization's Usage, when that is the page (`usage.rs`).
    pub(crate) usage: crate::usage::UsageOpen,
    /// What the next new session starts with (`start.rs`).
    pub(crate) start: crate::start::Start,
    /// Takes focus from the composer when a drag starts between messages, so Ctrl or Cmd + C copies what it selects.
    pub(crate) transcript_focus: FocusHandle,
    #[cfg(target_family = "wasm")]
    _sign_in: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl NexusWeb {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // As Desktop's: it grows with its text up to ten lines, Enter sends and Shift + Enter starts a line.
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(ASK)
                .submit_on_enter(true)
                .auto_grow(1, 10)
        });
        let subscription = cx.subscribe_in(
            &composer,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { shift: false, .. } => this.submit(window, cx),
                InputEvent::Change => {
                    // The text of a paste does not take away what the app says of its image.
                    if !std::mem::take(&mut this.words_follow) {
                        this.paste_note = None;
                    }
                    this.keep_drafts(cx);
                    cx.notify();
                }
                // Send follows the text, and the ring follows the focus.
                InputEvent::Focus | InputEvent::Blur => cx.notify(),
                InputEvent::PressEnter { .. } => {}
            },
        );
        let model_menu = cx.new(|_| ModelMenu::default());
        let picks = cx.subscribe_in(&model_menu, window, Self::on_model_menu);
        // The caret moves with no change to the text.
        let caret = cx.observe(&composer, |this, _, cx| this.follow_skills(cx));
        let (shell, sidebar_events) = crate::shell::Shell::new(window, cx);
        let transcript = Transcript::new();
        let transcript_focus = cx.focus_handle();
        let focus = transcript_focus.clone();
        transcript
            .list
            .set_scroll_handler(move |_, window, cx| hold_focus(&focus, window, cx));
        let (base, route, links) = address();
        let page = route.board || route.inbox || route.agent.is_some() || route.elsewhere.is_some();
        let list_open = route.chat.is_none() && !page;
        let cloud = cx.new(Cloud::new);
        let chat = cloud.update(cx, |cloud, cx| cloud.new_chat(cx));
        let cloud_changes = cx.observe(&cloud, |this, _, cx| this.sync(cx));
        let unsent = cx.subscribe(&cloud, |this, _, unsent: &Unsent, cx| {
            this.drafts.give_back(unsent.chat.clone(), unsent.message.clone());
            this.keep_drafts(cx);
            cx.notify();
        });
        let mut this = NexusWeb {
            phase: Phase::Starting,
            session: None,
            preview: false,
            _chat_changes: vec![cx.observe(&chat, |this, _, cx| this.sync(cx))],
            cloud,
            chat,
            code: None,
            open: OpenChat::default(),
            drawn_sidebar: KeptSidebar::default(),
            whole_sidebar: KeptSidebar::default(),
            base,
            links,
            org: None,
            read_orgs: None,
            reading_orgs: None,
            #[cfg(not(target_family = "wasm"))]
            went_to: None,
            shown_title: String::new(),
            list_open,
            history: History::new(place()),
            #[cfg(target_family = "wasm")]
            mirror: Self::mirror(cx),
            error: None,
            paste_note: None,
            composer,
            model_menu,
            skills: Skills::default(),
            search: None,
            files_over: false,
            attaching: 0,
            send_when_ready: false,
            signing_out: false,
            words_follow: false,
            placeholder: ASK,
            composer_stacked: Rc::default(),
            drafts: Drafts::default(),
            transcript,
            wants_caret: false,
            dock: DockHeight::from_room(crate::chat::RESTING_DOCK),
            copied: None,
            _copied_reset: None,
            shell,
            inbox: Inbox::default(),
            channels: ChannelsOpen::default(),
            assistant: AssistantOpen::default(),
            settings: SettingsOpen::new(cx),
            elsewhere: None,
            usage: crate::usage::UsageOpen::default(),
            start: crate::start::Start::default(),
            transcript_focus,
            #[cfg(target_family = "wasm")]
            _sign_in: None,
            _subscriptions: vec![subscription, picks, caret, sidebar_events, cloud_changes, unsent],
        };
        this.follow_history(cx);
        Self::follow_search_key(window, cx);
        #[cfg(target_family = "wasm")]
        {
            Self::follow_file_pastes(window, cx);
            Self::follow_files(window, cx);
        }
        this.start(route, cx);
        this
    }

    /// The page's accessibility copy. A chat link in it opens the chat as a press on its row does.
    #[cfg(target_family = "wasm")]
    fn mirror(cx: &mut Context<Self>) -> Option<crate::a11y::Mirror> {
        let view = cx.entity().downgrade();
        let cx = cx.to_async();
        crate::a11y::Mirror::new(move |href| {
            view.update(&mut cx.clone(), |this, cx| {
                // Sign out and nexus.inc's other pages are not this app's.
                if this
                    .pages()
                    .iter()
                    .any(|page| page.href == href && page.title != "Settings")
                {
                    return false;
                }
                match Route::parse(&this.base, &href) {
                    Route { settings: true, .. } => this.open_settings(cx),
                    Route { board: true, .. } => this.open_channels(cx),
                    Route { inbox: true, .. } => this.open_inbox(cx),
                    Route { agent: Some(_), .. } => this.open_assistant(cx),
                    Route { chat: Some(id), .. } => this.open_chat(id, cx),
                    _ => this.start_chat(cx),
                }
                true
            })
            .unwrap_or_default()
        })
    }

    /// Back and Forward reopen the chat their address names.
    #[cfg(target_family = "wasm")]
    fn follow_history(&mut self, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let mut cx = cx.to_async();
        browser::on_history(move || {
            view.update(&mut cx, |this, cx| {
                this.history.moved(browser::place());
                cx.notify();
                let route = Route::parse(&this.base, &browser::path());
                this.show(route, cx);
            })
            .ok();
        });
    }

    #[cfg(not(target_family = "wasm"))]
    fn follow_history(&mut self, _: &mut Context<Self>) {}

    /// Whether the sidebar shows. A narrow window has room for it or the chat, not both.
    pub(crate) fn sidebar_open(&self, window: &Window) -> bool {
        if narrow(window) {
            self.list_open
        } else {
            self.shell.open
        }
    }

    pub(crate) fn toggle_sidebar(&mut self, window: &Window, cx: &mut Context<Self>) {
        let open = if narrow(window) {
            &mut self.list_open
        } else {
            &mut self.shell.open
        };
        *open = !*open;
        cx.notify();
    }

    /// Shows what `route` names, a chat, a new chat, Channels or the Assistant, with no change to the address.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn show(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.phase != Phase::Ready {
            return;
        }
        if route.settings {
            return self.want_settings(cx);
        }
        let left_settings = self.leave_settings();
        if route.board {
            return self.want_channels(cx);
        }
        if route.inbox {
            return self.show_inbox_page(cx);
        }
        if let Some(conversation) = route.agent {
            return self.want_assistant(conversation, cx);
        }
        if let Some(page) = route.elsewhere {
            return self.want_elsewhere(page, cx);
        }
        let left = self.uncover_chat() | left_settings;
        if self.open.id == route.chat {
            if left {
                self.list_open = route.chat.is_none();
                self.wants_caret = true;
                cx.notify();
            }
            return;
        }
        match route.chat {
            Some(id) => self.show_chat(id, cx),
            None => {
                self.new_chat_draft(cx);
                self.list_open = true;
                cx.notify();
            }
        }
    }

    /// The address of the open chat.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn route_path(&self) -> Option<String> {
        self.route_to(Route {
            chat: self.open.id.clone(),
            board: self.channels.active(),
            inbox: self.inbox.open,
            agent: self.assistant.place(),
            settings: self.settings.open,
            elsewhere: self.elsewhere.clone(),
            org: None,
        })
    }

    /// The window's text for the accessibility copy (`a11y`).
    #[cfg(target_family = "wasm")]
    fn snapshot(&self, cx: &App) -> crate::a11y::Snapshot {
        use crate::a11y::{Line, Link, Snapshot};
        let error = self.error.as_ref().map(|error| error.to_string());
        if self.phase != Phase::Ready {
            return Snapshot {
                title: self.no_access_title().unwrap_or_else(|| "Nexus".into()),
                pages: self.pages(),
                error,
                ..Snapshot::default()
            };
        }
        let error = error
            .or_else(|| self.paste_note.as_ref().map(|note| note.to_string()))
            .or_else(|| self.open.missing.then(|| NOT_FOUND_TEXT.to_string()));
        let whole = self.whole(cx);
        let channels = self.channels.active().then(|| self.channels.spoken(cx));
        let settings = self.settings.open;
        let board = self.channels.offered().then(|| Link {
            href: self
                .route_to(Route {
                    board: true,
                    ..Route::default()
                })
                .unwrap_or_default(),
            title: "Board".into(),
            current: channels.is_some(),
        });
        let chats = crate::chats::listed(&whole).map(|chat| Link {
            href: self.chat_path(&chat.id).unwrap_or_default(),
            title: chat.title.clone(),
            current: chat.open,
        });
        let inbox = self.inbox.offered().then(|| Link {
            href: self
                .route_to(Route {
                    inbox: true,
                    ..Route::default()
                })
                .unwrap_or_default(),
            title: "Inbox".into(),
            current: self.inbox.open,
        });
        let assistant = self.assistant.offered().then(|| Link {
            href: self
                .route_to(Route {
                    agent: Some(None),
                    ..Route::default()
                })
                .unwrap_or_default(),
            title: "Nexus".into(),
            current: self.assistant.active(),
        });
        let places = assistant.into_iter().chain(inbox).chain(board);
        let chats = places.chain(chats).collect();
        if settings {
            return Snapshot {
                title: "Settings".into(),
                new_chat: self.path(None),
                pages: self.pages(),
                chats,
                chat: Some("settings".into()),
                ..Snapshot::default()
            };
        }
        if self.inbox.open {
            return Snapshot {
                title: "Inbox".into(),
                new_chat: self.path(None),
                pages: self.pages(),
                chats,
                chat: Some("inbox".into()),
                messages: self
                    .inbox
                    .spoken()
                    .into_iter()
                    .map(|(about, text)| Line {
                        mine: false,
                        from: Some(about),
                        text,
                    })
                    .collect(),
                ..Snapshot::default()
            };
        }
        if let Some(page) = self.assistant.page().filter(|_| self.assistant.active()) {
            let page = page.read(cx);
            return Snapshot {
                title: "Nexus".into(),
                new_chat: self.path(None),
                pages: self.pages(),
                chats,
                chat: Some(format!("agent {}", page.conversation().unwrap_or_default())),
                messages: page
                    .spoken()
                    .into_iter()
                    .map(|(mine, text)| Line { mine, from: None, text })
                    .collect(),
                error: page.trouble(),
                ..Snapshot::default()
            };
        }
        if let Some(channels) = channels {
            return Snapshot {
                title: channels.title,
                new_chat: self.path(None),
                pages: self.pages(),
                chats,
                chat: Some(format!("board {}", channels.place)),
                messages: channels
                    .messages
                    .into_iter()
                    .map(|said| Line {
                        mine: false,
                        from: Some(said.who),
                        text: said.text,
                    })
                    .collect(),
                field: Some("Message"),
                ..Snapshot::default()
            };
        }
        if let Some(usage) = &self.usage.shown {
            return Snapshot {
                title: "Usage".into(),
                new_chat: self.path(None),
                pages: self.pages(),
                chats,
                usage: Some(usage.clone()),
                error: usage.trouble().map(Into::into),
                ..Snapshot::default()
            };
        }
        if self.elsewhere.is_some() {
            return Snapshot {
                title: NOT_AVAILABLE.into(),
                new_chat: self.path(None),
                pages: self.pages(),
                chats,
                error: Some(crate::elsewhere::NOT_AVAILABLE_TEXT.into()),
                ..Snapshot::default()
            };
        }
        Snapshot {
            title: self.open.title.clone(),
            usage: None,
            new_chat: self.path(None),
            pages: self.pages(),
            chats,
            chat: self.open.id.clone(),
            messages: self
                .open
                .messages
                .iter()
                .map(|message| Line {
                    mine: message.mine(),
                    from: None,
                    text: message.words(),
                })
                .collect(),
            field: None,
            attached: crate::images::names(self.drafts.images(&self.open.id)).map(|names| names.to_string()),
            error,
        }
    }

    /// nexus.inc's pages this window's buttons lead to, for the accessibility copy.
    #[cfg(target_family = "wasm")]
    fn pages(&self) -> Vec<crate::a11y::Link> {
        let pages = match self.phase {
            Phase::Starting => vec![],
            _ if self.preview => vec![],
            Phase::SignedOut => vec![("Sign in", self.links.sign_in(&browser::here()))],
            Phase::NoAccess => vec![
                ("Go to your workspace", self.links.app()),
                ("Choose an account", self.links.choose_account()),
                ("Sign out", self.links.sign_out()),
            ],
            Phase::Ready => vec![
                ("Settings", self.settings_path().unwrap_or_default()),
                ("Switch account", self.links.choose_account()),
                ("Sign out", self.links.sign_out()),
            ],
        };
        let link = |(title, href): (&str, String)| crate::a11y::Link {
            href,
            title: title.into(),
            current: title == "Settings" && self.settings.open,
        };
        pages.into_iter().map(link).collect()
    }

    /// The organization's part of the address.
    pub(crate) fn org(&self) -> Option<&str> {
        self.org.as_deref()
    }

    pub(crate) fn links(&self) -> &Links {
        &self.links
    }

    /// The address of chat `id`.
    fn chat_path(&self, id: &str) -> Option<String> {
        self.path(Some(id.to_string()))
    }

    /// The address of a chat, or of a new one. None while nexus.inc has not named the org.
    fn path(&self, chat: Option<String>) -> Option<String> {
        self.route_to(Route {
            chat,
            ..Route::default()
        })
    }

    /// The address of `route` in the person's organization.
    pub(crate) fn route_to(&self, route: Route) -> Option<String> {
        let org = if self.preview {
            PREVIEW_ORG.to_string()
        } else {
            self.org.clone()?
        };
        Some(
            Route {
                org: Some(org),
                ..route
            }
            .path(&self.base),
        )
    }

    /// Adds the open chat's address to the tab's history (`push`), or puts it in place of the current one.
    #[cfg_attr(not(target_family = "wasm"), allow(unused_variables))]
    pub(crate) fn set_address(&mut self, push: bool) {
        #[cfg(target_family = "wasm")]
        if let Some(path) = self.route_path()
            && path != browser::path()
        {
            if push {
                browser::push(&path, self.history.push())
            } else {
                browser::replace(&path, self.history.at())
            }
        }
    }

    #[cfg(target_family = "wasm")]
    fn start(&mut self, route: Route, cx: &mut Context<Self>) {
        if route.org.as_deref() == Some(PREVIEW_ORG) {
            self.start_preview(cx);
            self.show(route, cx);
            // The samples took the address of a new chat.
            self.set_address(false);
            return;
        }
        let org = route.org.clone().or_else(|| gateway::query("org"));
        let (sign_in, mut answers) = gateway::SignIn::new(self.links.session(), org);
        let socket = self.links.core(&browser::origin());
        if let Some(board) = self.links.board(&browser::origin()) {
            self.channels = ChannelsOpen::served_by(board, sign_in.ask());
        }
        if let Some(base) = self.links.agent() {
            self.assistant = AssistantOpen::served_by(gateway::assistant(base));
        }
        let config = nexus_protocol_client::Config::new("web-gpui", env!("CARGO_PKG_VERSION"), sign_in.clone());
        let hold = crate::hold::Hold::default();
        let transport = crate::hold::Held {
            inner: nexus_protocol_client::transport::BrowserTransport::new(&socket),
            hold: hold.clone(),
        };
        let client = nexus_desktop_protocol::connect_over(config, transport, cx);
        self.cloud
            .update(cx, |cloud, cx| cloud.connect(client.clone(), sign_in.make_chat(), cx));
        self.read_orgs = Some(sign_in.read_orgs());
        self.inbox = Inbox::served_by(sign_in.caller());
        self.usage.read = Some(sign_in.read_usage());
        self.look_for_protocol(client, hold, cx);
        self.follow_network(cx);
        self._sign_in = Some(cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while let Some(answer) = answers.next().await {
                if this.update(cx, |this, cx| this.asked(answer, &route, cx)).is_err() {
                    return;
                }
            }
        }));
    }

    /// Until the first connection: when a try fails, finds out whether this Gateway has the core protocol at all. A
    /// Gateway without it is left alone for an hour (`hold`), and the try that the hold refuses asks nothing.
    #[cfg(target_family = "wasm")]
    fn look_for_protocol(
        &self,
        client: nexus_protocol_client::Client,
        hold: crate::hold::Hold,
        cx: &mut Context<Self>,
    ) {
        use futures::StreamExt as _;
        use nexus_protocol_client::Status;
        let cloud = self.cloud.downgrade();
        cx.spawn(async move |_, cx| {
            // Not the client itself: a handle kept here would keep the connection.
            let mut changes = client.status_changes();
            drop(client);
            while let Some(status) = changes.next().await {
                match status {
                    Status::Up | Status::Closed => return,
                    Status::Waiting { .. }
                        if hold.left(web_time::Instant::now()).is_none() && gateway::lacks_protocol().await =>
                    {
                        hold.start(web_time::Instant::now());
                        cloud.update(cx, |cloud, cx| cloud.unsupported(cx)).ok();
                    }
                    _ => {}
                }
            }
        })
        .detach();
    }

    /// Connects at once when the network is back or the person looks at the tab again, and says when it is gone.
    #[cfg(target_family = "wasm")]
    fn follow_network(&self, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let (mut now, mut then) = (cx.to_async(), cx.to_async());
        let left = view.clone();
        browser::on_network(move || {
            view.update(&mut now, |this, cx| {
                this.cloud.read(cx).connect_now();
                if !browser::hidden() {
                    this.refresh_inbox(cx);
                }
                this.sync(cx);
            })
            .ok();
        });
        browser::on_leave(move || {
            left.update(&mut then, |this, cx| {
                if this.phase == Phase::Ready && !this.signing_out {
                    this.keep_drafts(cx);
                }
            })
            .ok();
        });
    }

    /// nexus.inc answered: with a token, the first one or a new one, or why not.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn asked(&mut self, answer: Result<Session, Failure>, route: &Route, cx: &mut Context<Self>) {
        // It is for the sign-in from before the sample chats.
        if self.preview {
            return;
        }
        match answer {
            Ok(mut session) => {
                self.cloud.update(cx, |cloud, cx| cloud.signed_in(None, cx));
                let first = self.session.is_none();
                session.account = self.session.take().and_then(|session| session.account);
                self.session = Some(session);
                if first {
                    self.enter(route, cx);
                }
                #[cfg(target_family = "wasm")]
                self.load_account(cx);
            }
            Err(Failure::SignedOut) => {
                let ended = self.session.is_some();
                self.leave(Phase::SignedOut, cx);
                // nexus.inc's sign-in page comes back to this chat. A page that opens signed out offers it with a button,
                // so the two never send the person around.
                if ended {
                    self.sign_in(cx);
                }
            }
            Err(Failure::NoAccess) => {
                self.org = route.org.clone();
                self.leave(Phase::NoAccess, cx);
            }
            // nexus.inc's invitation page, as its own workspace does. The loading frame stays meanwhile.
            Err(Failure::InviteRequired) => {
                #[cfg(target_family = "wasm")]
                gateway::go(&self.links.invite());
            }
            // The person is signed in, as far as anyone knows. The client asks again.
            Err(failure) => self.cloud.update(cx, |cloud, cx| cloud.signed_in(Some(failure), cx)),
        }
        cx.notify();
    }

    /// Signed in: opens what the address names.
    fn enter(&mut self, route: &Route, cx: &mut Context<Self>) {
        // nexus.inc's answer names the org; an address that named another one gives way to it.
        let slug = self.session.as_ref().and_then(|session| session.tenant.slug.clone());
        self.org = slug.or_else(|| route.org.clone());
        self.phase = Phase::Ready;
        self.watch_inbox(cx);
        #[cfg(target_family = "wasm")]
        if let Some(kept) = self.org.as_deref().and_then(browser::drafts) {
            self.start_from(Kept::read(&kept), cx);
        }
        self.new_chat_draft(cx);
        let same_org = route.org.is_none() || route.org == self.org;
        match route.chat.clone().filter(|_| same_org) {
            Some(id) => self.show_chat(id, cx),
            None => {
                if same_org {
                    if route.settings {
                        self.want_settings(cx);
                    } else if route.board {
                        self.want_channels(cx);
                    } else if route.inbox {
                        self.show_inbox_page(cx);
                    } else if let Some(conversation) = route.agent.clone() {
                        self.want_assistant(conversation, cx);
                    } else if let Some(page) = route.elsewhere.clone() {
                        self.want_elsewhere(page, cx);
                    }
                }
                self.set_address(false)
            }
        }
    }

    /// The sign-in ended, or does not reach here. What did not go out waits in the tab's storage for the next one.
    fn leave(&mut self, phase: Phase, cx: &mut Context<Self>) {
        let ended = self.session.take().is_some();
        self.phase = phase;
        self.channels.sign_out();
        self.inbox.sign_out();
        self.assistant.sign_out();
        self.leave_settings();
        self.leave_elsewhere();
        self.cloud.update(cx, |cloud, cx| cloud.close(cx));
        self.error = (ended && self.phase == Phase::SignedOut)
            .then(|| crate::notice::explain(&Failure::SignedOut, online()).into());
    }

    /// Takes over what the page before kept.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn start_from(&mut self, kept: Kept, cx: &mut Context<Self>) {
        self.drafts = Drafts::restore(kept.texts);
        self.start.project = kept.project;
        self.cloud.update(cx, |cloud, _| cloud.pick_next(kept.next));
    }

    /// What the next page of this tab needs of this one.
    pub(crate) fn to_keep(&self, cx: &App) -> Kept {
        Kept {
            texts: self
                .drafts
                .save(&self.composer.read(cx).value(), self.cloud.read(cx).sending(cx)),
            project: self.start.project.clone(),
            next: self.cloud.read(cx).next().clone(),
        }
    }

    /// Keeps what the composers hold in the tab's storage: sign-in loads the page again.
    pub(crate) fn keep_drafts(&self, cx: &App) {
        let kept = self.to_keep(cx);
        #[cfg(target_family = "wasm")]
        if let Some(org) = &self.org {
            browser::keep_drafts(org, kept.json().as_deref());
        }
        #[cfg(not(target_family = "wasm"))]
        let _ = kept;
    }

    #[cfg(not(target_family = "wasm"))]
    fn start(&mut self, _: Route, _: &mut Context<Self>) {
        self.phase = Phase::SignedOut;
    }

    /// The preview: sample chats and written answers, no Gateway.
    pub fn start_preview(&mut self, cx: &mut Context<Self>) {
        self.forget_sign_in();
        self.preview = true;
        self.phase = Phase::Ready;
        self.cloud.update(cx, |cloud, cx| cloud.show_samples(cx));
        self.new_chat_draft(cx);
        self.set_address(false);
        cx.notify();
    }

    /// Drops what a sign-in on this page left, so that the preview is as on a page where nobody signed in. The unsent
    /// text stays in the tab's storage for the next sign-in: with no `org`, the preview does not write there.
    fn forget_sign_in(&mut self) {
        #[cfg(target_family = "wasm")]
        {
            self._sign_in = None;
        }
        self.session = None;
        self.org = None;
        self.read_orgs = None;
        self.reading_orgs = None;
        self.shell.org_menu = None;
        self.inbox = Inbox::default();
        self.channels = ChannelsOpen::default();
        self.assistant = AssistantOpen::default();
        self.usage = crate::usage::UsageOpen::default();
        self.start = crate::start::Start::default();
        self.skills = Skills::default();
        self.search = None;
        self.paste_note = None;
        self.error = None;
        self.drafts = Drafts::emptied();
    }

    /// An empty chat on the right, made on Gateway with its first message.
    fn new_chat_draft(&mut self, cx: &mut Context<Self>) {
        let chat = self.cloud.update(cx, |cloud, cx| cloud.new_chat(cx));
        self.show_conversation(chat, cx);
    }

    /// Puts `chat` on the right, at its end.
    pub(crate) fn show_conversation(&mut self, chat: Entity<Conversation>, cx: &mut Context<Self>) {
        self._chat_changes = vec![cx.observe(&chat, |this, _, cx| this.sync(cx))];
        self.chat = chat;
        self.uncover_chat();
        self.code = None;
        self.paste_note = None;
        self.shell.launch = None;
        self.send_when_ready = false;
        self.follow_code(cx);
        self.open = self.read_open(cx);
        self.transcript.show(self.open.rows());
        self.wants_caret = true;
        self.sync(cx);
    }

    /// Reads the open chat as a Code session once the list says that it is one.
    fn follow_code(&mut self, cx: &mut Context<Self>) {
        let cloud = self.cloud.read(cx);
        let Some(id) = self.chat.read(cx).id(cx).map(str::to_owned) else {
            return;
        };
        if cloud.listed(&id) != Listed::Code {
            return;
        }
        let row = cloud.row(&id).cloned();
        let listed: Vec<String> = cloud.rows().iter().map(|row| row.id.clone()).collect();
        let code = match &self.code {
            Some(code) => code.clone(),
            None => {
                let chat = self.chat.clone();
                let code = cx.new(|cx| CodeSession::new(chat, cx));
                // It follows the chat, and says when it changed.
                self._chat_changes = vec![
                    cx.observe(&code, |this, _, cx| this.sync(cx)),
                    cx.subscribe(&code, |this, _, asked: &Asked, cx| match asked {
                        Asked::Open(id) => this.open_chat(id.clone(), cx),
                        Asked::TryAgain => this.try_again(cx),
                    }),
                ];
                self.code.insert(code).clone()
            }
        };
        let offered = self.chat.read(cx).client(cx).and_then(|(client, _)| client.hello());
        // What the server has offered once stays through a reconnect.
        if let Some(hello) = offered {
            self.shell.side_tabs = Tab::ALL
                .into_iter()
                .filter(|tab| hello.features.contains(&tab.needs()))
                .collect();
        }
        let side = self.shell.side.then(|| self.shell.offered_tab()).flatten();
        code.update(cx, |code, cx| {
            code.listed_as(row.as_ref(), listed.into_iter(), cx);
            code.show_side(side, cx);
        });
    }

    /// The open chat as its conversation is now.
    fn read_open(&self, cx: &App) -> OpenChat {
        let chat = self.chat.read(cx);
        let id = chat.id(cx).map(str::to_owned);
        let listed = id.as_deref().map_or(Listed::Chat, |id| self.cloud.read(cx).listed(id));
        let state = match (listed, chat.state(cx)) {
            (Listed::Elsewhere, _) => State::Missing,
            // How to draw it is not known yet.
            (Listed::Waiting, State::Open) => State::Loading,
            (_, state) => state,
        };
        let code = self.code.as_ref().map(|code| code.read(cx));
        let row = id.as_deref().and_then(|id| self.cloud.read(cx).row(id));
        let title = match &state {
            State::Missing => NOT_FOUND,
            _ => match (&id, row) {
                (None, _) => NEW_CHAT,
                // The list says the title. It can come after the chat.
                (Some(_), None) => "",
                (Some(_), Some(row)) if row.title.trim().is_empty() => NEW_CHAT,
                (Some(_), Some(row)) => row.title.trim(),
            },
        };
        let failed = matches!(state, State::Failed(_));
        OpenChat {
            title: title.to_owned(),
            code: code.is_some(),
            messages: match code {
                Some(code) => code.lines(),
                None => chat.lines().collect(),
            },
            streaming: chat.streaming(cx).filter(|_| code.is_none()),
            // As on Desktop, an agent that waits for the person has nothing to stop.
            stoppable: chat.is_stoppable(cx) && code.is_none_or(|code| !code.waits()),
            waiting: match code {
                Some(code) => code.waiting(cx),
                None => chat.waiting(),
            },
            missing: state == State::Missing,
            loading: state == State::Loading,
            // A Code session's transcript says why its last turn failed.
            again: failed || (code.is_none() && chat.failed_question(cx).is_some()),
            trouble: match state {
                State::Failed(why) => Some(why),
                _ if code.is_some() => chat.refusal(),
                _ => chat.trouble(cx),
            },
            id,
        }
    }

    /// The chat, the list or the connection changed: draws what differs.
    pub(crate) fn sync(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if !matches!(self.phase, Phase::Ready | Phase::Starting) {
            return;
        }
        self.follow_start(cx);
        self.follow_code(cx);
        let now = self.read_open(cx);
        let was = std::mem::replace(&mut self.open, now);
        if let (None, Some(id)) = (&was.id, self.open.id.clone()) {
            // The new chat's address takes the place of the empty chat's.
            self.drafts.started(&id);
            self.set_address(false);
        }
        if was.loading && !self.open.loading {
            self.transcript.show(self.open.rows());
        } else if let Some(first) = was.first_change(&self.open) {
            self.transcript.changed(first, self.open.rows());
        }
        self.offer_models(cx);
        let notice = self.cloud.read(cx).notice(online(), cx);
        self.error = notice.or_else(|| self.open.trouble.clone());
        if let Some(code) = &self.code {
            let again = self.open.again && self.error == self.open.trouble;
            let error = self.error.clone();
            code.update(cx, |code, _| code.say(error, again));
        }
    }

    /// The composer's picker follows the open chat.
    pub(crate) fn offer_models(&mut self, cx: &mut Context<Self>) {
        let subject = self.subject(cx);
        self.cloud.update(cx, |cloud, cx| cloud.ask_choices(&subject, cx));
        let offer = self.cloud.read(cx).offer(&subject).unwrap_or_default();
        self.model_menu.update(cx, |menu, cx| menu.offer(offer, cx));
    }

    /// What the composer's picker changes.
    pub(crate) fn subject(&self, cx: &App) -> Subject {
        match (&self.open.id, self.start_project(cx)) {
            (Some(id), _) if self.open.code => Subject::Code(id.clone()),
            (None, Some(project)) => Subject::NewCode(project.id.clone()),
            (id, _) => Subject::Chat(id.clone()),
        }
    }

    /// Whether the open session has a model to pick.
    pub(crate) fn picks_model(&self, cx: &App) -> bool {
        !self.preview && !self.open.missing && self.cloud.read(cx).offer(&self.subject(cx)).is_some()
    }

    fn on_model_menu(
        &mut self,
        _: &Entity<ModelMenu>,
        told: &model_menu::Told,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let change = match told {
            model_menu::Told::Opened => return self.cloud.update(cx, |cloud, cx| cloud.read_models(cx)),
            model_menu::Told::Closed => {
                return self.composer.update(cx, |composer, cx| composer.focus(window, cx));
            }
            model_menu::Told::Picked(None) => Settings {
                model: Some(String::new()),
                ..Settings::default()
            },
            model_menu::Told::Picked(Some(model)) => Settings {
                model: Some(model.id.clone()),
                agent: model.agent.as_ref().map(|(id, _)| id.clone()),
                ..Settings::default()
            },
            model_menu::Told::Effort(effort) => Settings {
                effort: Some(effort.clone()),
                ..Settings::default()
            },
            model_menu::Told::Mode(mode) => Settings {
                mode: Some(mode.clone()),
                ..Settings::default()
            },
        };
        let subject = self.subject(cx);
        self.cloud.update(cx, |cloud, cx| cloud.configure(&subject, change, cx));
    }

    /// The sidebar with nothing folded and every session shown.
    pub(crate) fn whole(&self, cx: &App) -> Rc<Sidebar> {
        let mut all = Arrangement::default();
        all.show_all.insert(format!("section:{DEFAULT_SECTION}"));
        let projects = self.cloud.read(cx).projects(cx).iter();
        all.show_all.extend(projects.map(|project| project_key(&project.id)));
        self.kept(&self.whole_sidebar, &all, cx)
    }

    /// The sidebar with the person's folds.
    pub(crate) fn arranged(&self, arrangement: &Arrangement, cx: &App) -> Rc<Sidebar> {
        self.kept(&self.drawn_sidebar, arrangement, cx)
    }

    fn kept(&self, kept: &KeptSidebar, arrangement: &Arrangement, cx: &App) -> Rc<Sidebar> {
        let cloud = self.cloud.read(cx);
        let now = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .map_or(0, |now| i64::try_from(now.as_millis()).unwrap_or(i64::MAX));
        kept.read(
            cloud.rows(),
            cloud.projects(cx),
            arrangement,
            self.open.id.as_deref().filter(|_| !self.covered()),
            now,
        )
    }

    /// Opens the chat again when it did not open, or asks the question again whose answer failed.
    pub(crate) fn try_again(&mut self, cx: &mut Context<Self>) {
        if matches!(self.chat.read(cx).state(cx), State::Failed(_)) {
            self.chat.update(cx, |chat, cx| chat.open_again(cx));
        } else if let Some(question) = self.chat.read(cx).failed_question(cx) {
            self.send(question, cx);
        }
    }

    /// Reads who is signed in, for the sidebar. A failed read only keeps the stand-in names: the chats' own read says
    /// what is wrong with the sign-in or the connection.
    #[cfg(target_family = "wasm")]
    fn load_account(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_ref().filter(|session| session.account.is_none()) else {
            return;
        };
        let token = session.token.clone();
        cx.spawn(async move |this, cx| match gateway::account(&token).await {
            Ok(account) => _ = this.update(cx, |this, cx| this.set_account(&token, account, cx)),
            Err(error) => {
                log::warn!("account: {error}");
                // Channels need to know who the person is. The chats do not.
                this.update(cx, |this, cx| {
                    if this.leave_channels() {
                        this.set_address(false);
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
        let token = session.token.clone();
        let cloud = self.cloud.downgrade();
        cx.spawn(async move |_, cx| match gateway::web_search(&token).await {
            Ok(on) => _ = cloud.update(cx, |cloud, _| cloud.set_web_search(on)),
            // New chats then answer without it.
            Err(error) => log::warn!("organization settings: {error}"),
        })
        .detach();
    }

    /// Shows who `token` is signed in as, unless that sign-in has ended.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn set_account(&mut self, token: &str, account: Account, cx: &mut Context<Self>) {
        if let Some(session) = self.session.as_mut().filter(|session| session.token == token) {
            session.account = Some(account);
            cx.notify();
        }
    }

    pub(crate) fn new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_chat(cx);
        self.composer.update(cx, |composer, cx| composer.focus(window, cx));
    }

    pub(crate) fn start_chat(&mut self, cx: &mut Context<Self>) {
        self.new_chat_draft(cx);
        self.set_address(true);
        self.list_open = false;
        cx.notify();
    }

    /// Opens chat `id` and adds its address to the tab's history.
    pub(crate) fn open_chat(&mut self, id: String, cx: &mut Context<Self>) {
        if self.open.id.as_deref() == Some(id.as_str()) {
            if self.uncover_chat() {
                self.wants_caret = true;
                self.set_address(true);
            }
            // In a narrow window the list covers the chat: a press on the open chat goes back to it.
            self.list_open = false;
            // The same row again is what a person tries first when the chat did not open.
            if matches!(self.chat.read(cx).state(cx), State::Failed(_)) {
                self.try_again(cx);
            }
            cx.notify();
            return;
        }
        self.show_chat(id, cx);
        self.set_address(true);
    }

    /// Opens chat `id` in a new browser tab: a Ctrl- or Cmd-click, or a middle click, as on a link.
    pub(crate) fn open_chat_in_new_tab(&self, id: &str, cx: &mut Context<Self>) {
        if let Some(path) = self.chat_path(id) {
            cx.open_url(&path);
        }
    }

    /// Shows chat `id` with no change to the address. An answer that streams in the chat before it goes on.
    fn show_chat(&mut self, id: String, cx: &mut Context<Self>) {
        self.list_open = false;
        let chat = self.cloud.update(cx, |cloud, cx| cloud.chat(&id, cx));
        self.show_conversation(chat, cx);
    }

    pub(crate) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().trim().to_string();
        let blocked = self.open.missing || self.composer_waits() || self.phase != Phase::Ready;
        if blocked || matches!(self.chat.read(cx).state(cx), State::Failed(_)) {
            return;
        }
        if self.attaching > 0 {
            self.send_when_ready = true;
            return;
        }
        if self.start_id(cx).is_some() && !self.drafts.images(&self.open.id).is_empty() {
            // The message stays, for the person to take the images out or pick no project.
            self.paste_note = Some(crate::images::NOT_IN_CODE.into());
            cx.notify();
            return;
        }
        let images = self.drafts.take_images(&self.open.id);
        if text.is_empty() && images.is_empty() {
            // Enter in an empty box is Resume while messages wait for the person.
            self.chat.update(cx, |chat, cx| chat.resume_waiting(cx));
            return;
        }
        self.composer
            .update(cx, |composer, cx| composer.set_value("", window, cx));
        self.send(Message { text, images }, cx);
        self.keep_drafts(cx);
    }

    /// Whether the composer holds its message until the answer ends. Nexus takes one at any time and puts it in line.
    /// The sample chats have no line.
    pub(crate) fn composer_waits(&self) -> bool {
        self.preview && self.open.streaming.is_some()
    }

    pub(crate) fn chat(&self) -> &Entity<Conversation> {
        &self.chat
    }

    fn send(&mut self, message: Message, cx: &mut Context<Self>) {
        let chat = self.chat.clone();
        let project = self.start_id(cx);
        self.cloud
            .update(cx, |cloud, cx| cloud.send(&chat, message, project, cx));
        self.sync(cx);
        // The end shows, wherever the person was reading.
        self.transcript.to_end();
        if let Some(code) = &self.code {
            code.read(cx).to_end();
        }
    }

    fn sign_in(&mut self, _: &mut Context<Self>) {
        #[cfg(target_family = "wasm")]
        gateway::go(&self.links.sign_in(&browser::here()));
    }

    pub(crate) fn sign_out(&mut self, cx: &mut Context<Self>) {
        if self.preview {
            self.preview = false;
            self.phase = Phase::SignedOut;
            self.cloud.update(cx, |cloud, cx| cloud.close(cx));
            self.error = None;
            #[cfg(target_family = "wasm")]
            browser::replace(&Route::default().path(&self.base), self.history.at());
            cx.notify();
        } else {
            #[cfg(target_family = "wasm")]
            {
                // The next person on this computer does not read it.
                self.signing_out = true;
                if let Some(org) = &self.org {
                    browser::keep_drafts(org, None);
                }
                gateway::go(&self.links.sign_out());
            }
        }
    }

    /// Opens one of nexus.inc's pages (`route::Links`) with a full page load.
    #[cfg_attr(not(target_family = "wasm"), allow(unused_variables))]
    fn go(&self, target: String) {
        #[cfg(target_family = "wasm")]
        gateway::go(&target);
    }

    /// The heading when the address names someone else's organization. None in any other phase.
    fn no_access_title(&self) -> Option<String> {
        (self.phase == Phase::NoAccess).then(|| match &self.org {
            Some(org) => format!("You don't have access to {org}"),
            None => "You don't have access to this organization".to_string(),
        })
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn open(&self) -> &OpenChat {
        &self.open
    }

    pub(crate) fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    pub(crate) fn is_preview(&self) -> bool {
        self.preview
    }
}

impl Render for NexusWeb {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.phase == Phase::Ready {
            self.drafts.open(&self.open.id, &self.composer, window, cx);
            if let Some(code) = &self.code {
                self.wants_caret |= code.update(cx, |code, _| code.take_caret());
            }
            self.follow_channels(window, cx);
            self.follow_assistant(window, cx);
            self.follow_settings(window, cx);
            if std::mem::take(&mut self.wants_caret) && !narrow(window) && !self.open.missing && !self.covered() {
                self.composer.update(cx, |composer, cx| composer.focus(window, cx));
            }
        }
        self.transcript.settle(fonts::loaded(), self.open.loading, &self.error);
        let title = match self.phase {
            Phase::Ready if self.settings.open => route::title(Some("Settings")),
            Phase::Ready if self.inbox.open => route::title(Some("Inbox")),
            Phase::Ready if self.channels.active() => route::title(Some("Board")),
            Phase::Ready if self.assistant.active() => route::title(None),
            Phase::Ready if self.usage.shown.is_some() => route::title(Some("Usage")),
            Phase::Ready if self.elsewhere.is_some() => route::title(Some(NOT_AVAILABLE)),
            Phase::Ready => route::title(Some(self.open.title.as_str())),
            _ => route::title(self.no_access_title().as_deref()),
        };
        if title != self.shown_title {
            window.set_window_title(&title);
            self.shown_title = title;
        }
        #[cfg(target_family = "wasm")]
        {
            let snapshot = self.snapshot(cx);
            if let Some(mirror) = self.mirror.as_mut() {
                mirror.sync(snapshot);
            }
        }
        let palette = crate::shell::palette(window, cx);
        // The kit draws Markdown, inputs and scrollbars from its own theme.
        kit_theme::apply(crate::shell::is_dark(window, cx), window, cx);
        self.sync_placeholder(window, cx);
        let root = div()
            .relative()
            .size_full()
            .flex()
            .bg(palette.background)
            .text_color(palette.foreground)
            .font_family(tokens::UI_FONT)
            .text_sm();
        match self.phase {
            // The empty workspace frame, the same as the page's loading shell (web/index.html), so the page shows one
            // steady frame from first paint until the chats arrive.
            Phase::Starting => root
                .items_center()
                .justify_center()
                .child(crate::shell::empty_frame(
                    palette,
                    self.sidebar_open(window).then(|| crate::shell::sidebar_width(window)),
                ))
                // The sign-in or the connection takes long: why, over the frame.
                .children(
                    self.error
                        .clone()
                        .map(|error| div().relative().max_w(px(360.)).px_4().text_center().child(error)),
                ),
            Phase::SignedOut => root.items_center().justify_center().child(self.signed_out(palette, cx)),
            Phase::NoAccess => root.items_center().justify_center().child(self.no_access(palette, cx)),
            Phase::Ready => {
                // A narrow window shows one column: the sidebar, or the open chat.
                let main = (!narrow(window) || !self.list_open).then(|| {
                    if self.settings.open {
                        self.render_settings(narrow(window), palette, cx)
                    } else if self.inbox.open {
                        self.render_inbox(narrow(window), palette, cx)
                    } else if self.channels.active() {
                        self.channels.element()
                    } else if self.assistant.active() {
                        self.assistant.element()
                    } else if self.elsewhere.is_some() {
                        self.render_elsewhere(narrow(window), palette, cx)
                    } else {
                        self.render_chat(palette, window, cx)
                    }
                });
                root.child(self.render_frame(palette, main, window, cx))
                    .children(self.search.as_ref().map(|open| open.search.clone()))
            }
        }
    }
}

impl NexusWeb {
    fn signed_out(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(360.))
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child("Nexus"))
            .child(
                div()
                    .text_color(palette.muted)
                    .child("Sign in on nexus.inc to open your sessions here. This page draws the Nexus desktop app's interface in your browser."),
            )
            .children(self.error.clone().map(|error| div().text_color(palette.destructive).child(error)))
            .child(button("sign-in", "Sign in", true, palette).on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))))
            .child(
                button("preview", "Look around with sample sessions", false, palette)
                    .on_click(cx.listener(|this, _, _, cx| this.start_preview(cx))),
            )
    }

    /// The address names an organization that is not the person's. The same words as nexus.inc's own page for it.
    fn no_access(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(360.))
            .px_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.no_access_title().unwrap_or_default()),
            )
            .child(
                div()
                    .text_color(palette.muted)
                    .child("Switch to one of yours, or ask an admin there to invite you."),
            )
            .child(
                button("workspace", "Go to your workspace", true, palette)
                    .on_click(cx.listener(|this, _, _, _| this.go(this.links.app()))),
            )
            .child(
                button("choose-account", "Choose an account", false, palette)
                    .on_click(cx.listener(|this, _, _, _| this.go(this.links.choose_account()))),
            )
            .child(
                button("no-access-sign-out", "Sign out", false, palette)
                    .on_click(cx.listener(|this, _, _, _| this.go(this.links.sign_out()))),
            )
    }

    /// The open chat's address names a chat Gateway does not have.
    pub(crate) fn not_found(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .pt_24()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .text_center()
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(NOT_FOUND))
            .child(div().max_w(px(360.)).text_color(palette.muted).child(NOT_FOUND_TEXT))
            .child(
                button("not-found-new-chat", "New session", true, palette)
                    .on_click(cx.listener(|this, _, window, cx| this.new_chat(window, cx))),
            )
    }
}

/// A chat without a title, as the sidebar names it.
const NEW_CHAT: &str = "New session";

/// The heading and the sentence for a chat that is not there.
const NOT_FOUND: &str = "Session not found";
const NOT_FOUND_TEXT: &str = "It may have been deleted, or the link is wrong. Your other sessions are in the list.";

/// Where the page is in the tab's history, kept across a reload.
fn place() -> u32 {
    #[cfg(target_family = "wasm")]
    return browser::place();
    #[cfg(not(target_family = "wasm"))]
    0
}

/// Whether the browser thinks it is online. Native builds (the tests) are.
pub(crate) fn online() -> bool {
    #[cfg(target_family = "wasm")]
    return browser::online();
    #[cfg(not(target_family = "wasm"))]
    true
}

/// The base path and the route the page's address names, and nexus.inc's pages for it.
#[cfg(target_family = "wasm")]
fn address() -> (String, Route, Links) {
    let (path, meta, boot) = (browser::path(), browser::base_meta(), browser::boot_json());
    route::Page {
        meta: meta.as_deref(),
        boot: boot.as_deref(),
        path: &path,
    }
    .read()
}

#[cfg(not(target_family = "wasm"))]
fn address() -> (String, Route, Links) {
    route::Page::default().read()
}

/// The width under which the window shows one column: the page's loading shell switches at the same width.
pub const NARROW: f32 = 640.;

/// Whether the window is narrower than [`NARROW`], such as a phone held upright.
pub(crate) fn narrow(window: &Window) -> bool {
    window.viewport_size().width < px(NARROW)
}

/// Desktop's text buttons (`nexus_desktop_ui::buttons`).
pub(crate) fn button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    palette: Palette,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    if primary {
        buttons::primary_button(id, label, palette)
    } else {
        buttons::button(id, label, palette)
    }
}

/// Opens the app's window, filling the page's canvas.
pub fn open(cx: &mut App) {
    let options = gpui_kit::WindowOptions {
        titlebar: None,
        ..Default::default()
    };
    // The window opens on the next tick. Nothing here needs its handle.
    cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| NexusWeb::new(window, cx));
        cx.new(|cx| gpui_kit::base::Root::new(view, window, cx))
    })
    .detach_and_log_err(cx);
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
