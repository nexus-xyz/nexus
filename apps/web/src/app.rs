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

#[cfg(target_family = "wasm")]
use crate::browser;
use crate::chat::{ASK, hold_focus};
use crate::composer::Drafts;
use crate::fonts;
#[cfg(target_family = "wasm")]
use crate::gateway;
use crate::gateway::{Account, ChatSummary, Failure, Message, Session};
use crate::route::{self, History, Links, PREVIEW_ORG, Route};
use crate::transcript::Transcript;
#[cfg(target_family = "wasm")]
use nexus_client_core::sse;
use nexus_desktop_ui::floating_dock::DockHeight;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::{buttons, kit_theme, tokens};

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

/// The chat on the right.
#[derive(Debug, Clone, Default)]
pub struct OpenChat {
    /// None: a new chat, made on its first message.
    pub id: Option<String>,
    pub title: String,
    pub messages: Vec<Message>,
    /// The answer as it streams.
    pub streaming: Option<String>,
    /// Gateway has no chat with this id (deleted, or a wrong link).
    pub missing: bool,
    /// Its messages are on their way.
    pub loading: bool,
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
}

pub struct NexusWeb {
    phase: Phase,
    session: Option<Session>,
    /// The preview: sample chats, answers written here.
    preview: bool,
    chats: Vec<ChatSummary>,
    open: OpenChat,
    /// Counts what the person starts and opens. An answer streams into the open chat only while the count is the one
    /// it started at, so an answer never lands in a chat opened after it began.
    turn: u64,
    /// The base path of the app's addresses (`route::base`).
    base: String,
    /// nexus.inc's sign-in, sign-out and session route for this page. Native builds sign in nowhere.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    links: Links,
    /// The org slug in the address. None until nexus.inc names it.
    org: Option<String>,
    /// The tab's title as last set.
    shown_title: String,
    /// In a narrow window, whether the chat list fills it (else the open chat does). It starts true on a home
    /// address, so a phone draws the list's empty column from the first frame, the same as the page's loading shell.
    list_open: bool,
    /// Where the page is in the tab's history, for the head's Back and Forward.
    pub(crate) history: History,
    /// The window's text for screen readers and the browser's find.
    #[cfg(target_family = "wasm")]
    mirror: Option<crate::a11y::Mirror>,
    pub(crate) error: Option<SharedString>,
    /// Why the menu's Paste gave nothing (`paste.rs`).
    pub(crate) paste_note: Option<SharedString>,
    pub(crate) composer: Entity<TextareaState>,
    /// The composer's placeholder as last set.
    pub(crate) placeholder: &'static str,
    /// Whether the composer's text has wrapped, so its button has a row of its own.
    pub(crate) composer_stacked: Rc<Cell<bool>>,
    /// The unsent text of the other chats.
    pub(crate) drafts: Drafts,
    pub(crate) transcript: Transcript,
    /// The next frame puts the caret in the composer: a chat opened, so typing goes to it with no click first. Not in
    /// a narrow window, where it would raise a phone's keyboard over the chat.
    wants_caret: bool,
    /// The height of the composer floating over the transcript's foot.
    pub(crate) dock: DockHeight,
    /// The message just copied: its button shows a check until the reset runs.
    pub(crate) copied: Option<usize>,
    pub(crate) _copied_reset: Option<Task<()>>,
    /// Desktop's frame and sidebar (`shell.rs`).
    pub(crate) shell: crate::shell::Shell,
    /// Takes focus from the composer when a drag starts between messages, so Ctrl or Cmd + C copies what it selects.
    pub(crate) transcript_focus: FocusHandle,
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
                // Send follows the text, and the ring follows the focus.
                InputEvent::Change => {
                    this.paste_note = None;
                    cx.notify();
                }
                InputEvent::Focus | InputEvent::Blur => cx.notify(),
                InputEvent::PressEnter { .. } => {}
            },
        );
        let (shell, sidebar_events) = crate::shell::Shell::new(window, cx);
        let transcript = Transcript::new();
        let transcript_focus = cx.focus_handle();
        let focus = transcript_focus.clone();
        transcript
            .list
            .set_scroll_handler(move |_, window, cx| hold_focus(&focus, window, cx));
        let (base, route, links) = address();
        let list_open = route.chat.is_none();
        let mut this = NexusWeb {
            phase: Phase::Starting,
            session: None,
            preview: false,
            chats: Vec::new(),
            open: OpenChat::default(),
            turn: 0,
            base,
            links,
            org: None,
            shown_title: String::new(),
            list_open,
            history: History::new(place()),
            #[cfg(target_family = "wasm")]
            mirror: Self::mirror(cx),
            error: None,
            paste_note: None,
            composer,
            placeholder: ASK,
            composer_stacked: Rc::default(),
            drafts: Drafts::default(),
            transcript,
            wants_caret: false,
            dock: DockHeight::from_room(crate::chat::RESTING_DOCK),
            copied: None,
            _copied_reset: None,
            shell,
            transcript_focus,
            _subscriptions: vec![subscription, sidebar_events],
        };
        this.follow_history(cx);
        this.start(route, cx);
        this
    }

    /// The page's accessibility copy. A chat link in it opens the chat as a press on its row does.
    #[cfg(target_family = "wasm")]
    fn mirror(cx: &mut Context<Self>) -> Option<crate::a11y::Mirror> {
        let view = cx.entity().downgrade();
        let cx = cx.to_async();
        crate::a11y::Mirror::new(move |href| {
            view.update(&mut cx.clone(), |this, cx| match Route::parse(&this.base, &href).chat {
                Some(id) => this.open_chat(id, cx),
                None => this.start_chat(cx),
            })
            .ok();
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
                this.show(route.chat, cx);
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

    /// Shows chat `id`, or a new chat, with no change to the address.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    fn show(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if self.phase != Phase::Ready || self.open.id == id {
            return;
        }
        match id {
            Some(id) => self.show_chat(id, cx),
            None => {
                self.new_chat_draft();
                self.error = None;
                self.list_open = true;
                cx.notify();
            }
        }
    }

    /// The address of the open chat.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    fn route_path(&self) -> Option<String> {
        self.path(self.open.id.clone())
    }

    /// The window's text for the accessibility copy (`a11y`).
    #[cfg(target_family = "wasm")]
    fn snapshot(&self) -> crate::a11y::Snapshot {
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
        Snapshot {
            title: self.open.title.clone(),
            new_chat: self.path(None),
            pages: self.pages(),
            chats: self
                .chats
                .iter()
                .map(|chat| Link {
                    href: self.chat_path(&chat.id).unwrap_or_default(),
                    title: chat_title(chat),
                    current: self.open.id.as_deref() == Some(chat.id.as_str()),
                })
                .collect(),
            chat: self.open.id.clone(),
            messages: self
                .open
                .messages
                .iter()
                .map(|message| {
                    let mine = message.role == "user";
                    Line {
                        mine,
                        text: message.content.clone(),
                    }
                })
                .collect(),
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
            Phase::Ready => vec![("Sign out", self.links.sign_out())],
        };
        let link = |(title, href): (&str, String)| crate::a11y::Link {
            href,
            title: title.into(),
            current: false,
        };
        pages.into_iter().map(link).collect()
    }

    /// The address of chat `id`.
    fn chat_path(&self, id: &str) -> Option<String> {
        self.path(Some(id.to_string()))
    }

    /// The address of a chat, or of a new one. None while nexus.inc has not named the org.
    fn path(&self, chat: Option<String>) -> Option<String> {
        let org = if self.preview {
            PREVIEW_ORG.to_string()
        } else {
            self.org.clone()?
        };
        let route = Route { org: Some(org), chat };
        Some(route.path(&self.base))
    }

    /// Adds the open chat's address to the tab's history (`push`), or puts it in place of the current one.
    #[cfg_attr(not(target_family = "wasm"), allow(unused_variables))]
    fn set_address(&mut self, push: bool) {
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
            self.show(route.chat, cx);
            return;
        }
        let org = route.org.clone().or_else(|| gateway::query("org"));
        let session = self.links.session().to_string();
        cx.spawn(async move |this, cx| {
            let signed_in = gateway::sign_in(&session, org.as_deref()).await;
            this.update(cx, |this, cx| {
                match signed_in {
                    Ok(session) => {
                        // nexus.inc's answer names the org; an address that named another one gives way to it.
                        this.org = session.tenant.slug.clone().or(route.org.clone());
                        this.session = Some(session);
                        this.phase = Phase::Ready;
                        this.new_chat_draft();
                        this.load_account(cx);
                        this.load_chats(cx);
                        let same_org = route.org.is_none() || route.org == this.org;
                        match route.chat.filter(|_| same_org) {
                            Some(id) => this.show_chat(id, cx),
                            None => this.set_address(false),
                        }
                    }
                    Err(Failure::SignedOut) => this.phase = Phase::SignedOut,
                    Err(Failure::NoAccess) => {
                        this.org = route.org.clone();
                        this.phase = Phase::NoAccess;
                    }
                    // nexus.inc's invitation page, as its own workspace does. The loading frame stays meanwhile.
                    Err(Failure::InviteRequired) => gateway::go(&this.links.invite()),
                    Err(error) => {
                        this.phase = Phase::SignedOut;
                        this.error = Some(crate::notice::explain(&error, online()).into());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    #[cfg(not(target_family = "wasm"))]
    fn start(&mut self, _: Route, _: &mut Context<Self>) {
        self.phase = Phase::SignedOut;
    }

    // Native builds (the tests) reach Gateway nowhere.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    fn token(&self) -> Option<String> {
        self.session.as_ref().map(|session| session.token.clone())
    }

    /// The preview: sample chats and written answers, no Gateway.
    pub fn start_preview(&mut self, cx: &mut Context<Self>) {
        self.preview = true;
        self.phase = Phase::Ready;
        self.chats = crate::preview::chats();
        self.new_chat_draft();
        self.set_address(false);
        cx.notify();
    }

    /// An empty chat on the right, made on Gateway with its first message.
    fn new_chat_draft(&mut self) {
        self.turn += 1;
        self.paste_note = None;
        self.open = OpenChat {
            id: None,
            title: "New chat".into(),
            ..OpenChat::default()
        };
        self.transcript.show(0);
        self.wants_caret = true;
    }

    /// Reads who is signed in, for the sidebar. A failed read only keeps the stand-in names: the chats' own read says
    /// what is wrong with the sign-in or the connection.
    #[cfg(target_family = "wasm")]
    fn load_account(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.token() else { return };
        cx.spawn(async move |this, cx| match gateway::account(&token).await {
            Ok(account) => _ = this.update(cx, |this, cx| this.set_account(&token, account, cx)),
            Err(error) => log::warn!("account: {error}"),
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

    #[cfg(target_family = "wasm")]
    fn load_chats(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.token() else { return };
        cx.spawn(async move |this, cx| {
            let chats = gateway::chats(&token).await;
            this.update(cx, |this, cx| {
                match chats {
                    Ok(chats) => this.chats = chats,
                    Err(error) => this.fail(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // Native builds (the tests) reach Gateway nowhere.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    fn fail(&mut self, error: Failure) {
        if error == Failure::SignedOut {
            self.phase = Phase::SignedOut;
            self.session = None;
        }
        self.error = Some(crate::notice::explain(&error, online()).into());
    }

    pub(crate) fn new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_chat(cx);
        self.composer.update(cx, |composer, cx| composer.focus(window, cx));
    }

    fn start_chat(&mut self, cx: &mut Context<Self>) {
        self.new_chat_draft();
        self.set_address(true);
        self.list_open = false;
        self.error = None;
        cx.notify();
    }

    /// Opens chat `id` and adds its address to the tab's history.
    pub(crate) fn open_chat(&mut self, id: String, cx: &mut Context<Self>) {
        if self.open.id.as_deref() == Some(id.as_str()) {
            // In a narrow window the list covers the chat: a press on the open chat goes back to it.
            self.list_open = false;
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

    /// Shows chat `id` with no change to the address. An answer still streaming goes on in the background; Gateway
    /// keeps it.
    fn show_chat(&mut self, id: String, cx: &mut Context<Self>) {
        self.turn += 1;
        self.wants_caret = true;
        self.list_open = false;
        let title = self
            .chats
            .iter()
            .find(|chat| chat.id == id)
            .map(|chat| chat.title.clone())
            .unwrap_or_default();
        self.error = None;
        self.paste_note = None;
        if self.preview {
            let missing = !self.chats.iter().any(|chat| chat.id == id);
            self.open = OpenChat {
                id: Some(id.clone()),
                title: if missing { NOT_FOUND.into() } else { title },
                messages: crate::preview::messages(&id),
                missing,
                ..OpenChat::default()
            };
            self.transcript.show(self.open.rows());
            cx.notify();
            return;
        }
        self.open = OpenChat {
            id: Some(id.clone()),
            title,
            loading: true,
            ..OpenChat::default()
        };
        self.transcript.show(0);
        cx.notify();
        self.fetch_chat(id, cx);
    }

    #[cfg(target_family = "wasm")]
    fn fetch_chat(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(token) = self.token() else { return };
        cx.spawn(async move |this, cx| {
            let chat = gateway::chat(&token, &id).await;
            this.update(cx, |this, cx| {
                if this.open.id.as_deref() != Some(id.as_str()) {
                    return;
                }
                this.open.loading = false;
                match chat {
                    Ok(chat) => {
                        this.open.title = chat.summary.title;
                        this.open.messages = chat.messages;
                        this.transcript.show(this.open.rows());
                    }
                    // A page of its own, at the same address, as a missing page on the web keeps its URL.
                    Err(Failure::Missing) => {
                        this.open.missing = true;
                        this.open.title = NOT_FOUND.into();
                    }
                    Err(error) => this.fail(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    #[cfg(not(target_family = "wasm"))]
    fn fetch_chat(&mut self, _: String, _: &mut Context<Self>) {}

    pub(crate) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().trim().to_string();
        if text.is_empty()
            || self.open.loading
            || self.open.streaming.is_some()
            || self.open.missing
            || self.phase != Phase::Ready
        {
            return;
        }
        self.composer
            .update(cx, |composer, cx| composer.set_value("", window, cx));
        self.error = None;
        self.open.messages.push(Message {
            role: "user".into(),
            content: text.clone(),
        });
        self.open.streaming = Some(String::new());
        self.transcript.sent(self.open.rows());
        cx.notify();
        if self.preview {
            self.write_preview_answer(cx);
        } else {
            self.send(text, cx);
        }
    }

    fn write_preview_answer(&mut self, cx: &mut Context<Self>) {
        let words: Vec<String> = crate::preview::ANSWER.split_inclusive(' ').map(String::from).collect();
        let turn = self.turn;
        cx.spawn(async move |this, cx| {
            for word in words {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(28))
                    .await;
                let going = this
                    .update(cx, |this, cx| {
                        if this.turn != turn {
                            return false;
                        }
                        if let Some(answer) = this.open.streaming.as_mut() {
                            answer.push_str(&word);
                        }
                        this.transcript.changed(this.open.rows());
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !going {
                    return;
                }
            }
            this.update(cx, |this, cx| this.finish_answer(turn, cx)).ok();
        })
        .detach();
    }

    fn finish_answer(&mut self, turn: u64, cx: &mut Context<Self>) {
        if self.turn != turn {
            return;
        }
        if let Some(answer) = self.open.streaming.take().filter(|answer| !answer.is_empty()) {
            self.open.messages.push(Message {
                role: "assistant".into(),
                content: answer,
            });
        }
        self.transcript.changed(self.open.rows());
        cx.notify();
    }

    #[cfg(target_family = "wasm")]
    fn send(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(token) = self.token() else { return };
        let existing = self.open.id.clone();
        let turn = self.turn;
        cx.spawn(async move |this, cx| {
            let id = match existing {
                Some(id) => id,
                None => match gateway::new_chat(&token).await {
                    Ok(chat) => {
                        let id = chat.id.clone();
                        let made = this.update(cx, |this, cx| {
                            this.chats.insert(0, chat);
                            if this.turn == turn {
                                // The new chat's address takes the place of the empty chat's.
                                this.open.id = Some(id.clone());
                                this.drafts.started(&id);
                                this.set_address(false);
                            }
                            cx.notify();
                        });
                        if made.is_err() {
                            return;
                        }
                        id
                    }
                    Err(error) => {
                        this.update(cx, |this, cx| {
                            if this.turn == turn {
                                this.open.streaming = None;
                                this.transcript.changed(this.open.rows());
                                this.fail(error);
                            }
                            cx.notify();
                        })
                        .ok();
                        return;
                    }
                },
            };
            let streamed = gateway::send_message(&token, &id, &text, |chunk| {
                let delta = sse::delta(chunk).map(str::to_string);
                let title = sse::session_title(chunk)
                    .filter(|title| !title.is_empty())
                    .map(str::to_string);
                this.update(cx, |this, cx| {
                    // A chat opened since this turn began keeps its own transcript; Gateway keeps this answer.
                    let here = this.turn == turn;
                    if let Some(delta) = delta
                        && here
                        && let Some(answer) = this.open.streaming.as_mut()
                    {
                        answer.push_str(&delta);
                    }
                    if let Some(title) = title {
                        if this.open.id.as_deref() == Some(id.as_str()) {
                            this.open.title = title.clone();
                        }
                        if let Some(row) = this.chats.iter_mut().find(|chat| chat.id == id) {
                            row.title = title;
                        }
                    }
                    if here {
                        this.transcript.changed(this.open.rows());
                    }
                    cx.notify();
                })
                .ok();
            })
            .await;
            if let Err(error) = streamed {
                this.update(cx, |this, _| {
                    if this.turn == turn {
                        this.fail(error);
                    }
                })
                .ok();
            }
            this.update(cx, |this, cx| this.finish_answer(turn, cx)).ok();
        })
        .detach();
    }

    #[cfg(not(target_family = "wasm"))]
    fn send(&mut self, _: String, _: &mut Context<Self>) {}

    fn sign_in(&mut self, _: &mut Context<Self>) {
        #[cfg(target_family = "wasm")]
        gateway::go(&self.links.sign_in(&browser::here()));
    }

    pub(crate) fn sign_out(&mut self, cx: &mut Context<Self>) {
        if self.preview {
            self.preview = false;
            self.phase = Phase::SignedOut;
            self.chats.clear();
            self.open = OpenChat::default();
            self.turn += 1;
            #[cfg(target_family = "wasm")]
            browser::replace(&Route::default().path(&self.base), self.history.at());
            cx.notify();
        } else {
            #[cfg(target_family = "wasm")]
            gateway::go(&self.links.sign_out());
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

    pub fn chats(&self) -> &[ChatSummary] {
        &self.chats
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
            if std::mem::take(&mut self.wants_caret) && !narrow(window) && !self.open.missing {
                self.composer.update(cx, |composer, cx| composer.focus(window, cx));
            }
        }
        self.transcript.settle(fonts::loaded(), self.open.loading, &self.error);
        let title = match self.phase {
            Phase::Ready => route::title(Some(self.open.title.as_str())),
            _ => route::title(self.no_access_title().as_deref()),
        };
        if title != self.shown_title {
            window.set_window_title(&title);
            self.shown_title = title;
        }
        #[cfg(target_family = "wasm")]
        {
            let snapshot = self.snapshot();
            if let Some(mirror) = self.mirror.as_mut() {
                mirror.sync(snapshot);
            }
        }
        let palette = crate::shell::palette(window);
        // The kit draws Markdown, inputs and scrollbars from its own theme.
        kit_theme::apply(crate::shell::is_dark(window), window, cx);
        self.sync_placeholder(window, cx);
        let root = div()
            .size_full()
            .flex()
            .bg(palette.background)
            .text_color(palette.foreground)
            .font_family(tokens::UI_FONT)
            .text_sm();
        match self.phase {
            // The empty workspace frame, the same as the page's loading shell (web/index.html), so the page shows one
            // steady frame from first paint until the chats arrive.
            Phase::Starting => root.child(crate::shell::empty_frame(
                palette,
                self.sidebar_open(window).then(|| crate::shell::sidebar_width(window)),
            )),
            Phase::SignedOut => root.items_center().justify_center().child(self.signed_out(palette, cx)),
            Phase::NoAccess => root.items_center().justify_center().child(self.no_access(palette, cx)),
            Phase::Ready => {
                // A narrow window shows one column: the sidebar, or the open chat.
                let main = (!narrow(window) || !self.list_open).then(|| self.render_chat(palette, window, cx));
                root.child(self.render_frame(palette, main, window, cx))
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
                    .child("Sign in on nexus.inc to open your chats here. This page draws the Nexus desktop app's interface in your browser."),
            )
            .children(self.error.clone().map(|error| div().text_color(palette.destructive).child(error)))
            .child(button("sign-in", "Sign in", true, palette).on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))))
            .child(
                button("preview", "Look around with sample chats", false, palette)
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
                button("not-found-new-chat", "New chat", true, palette)
                    .on_click(cx.listener(|this, _, window, cx| this.new_chat(window, cx))),
            )
    }
}

/// The heading and the sentence for a chat that is not there.
const NOT_FOUND: &str = "Chat not found";
const NOT_FOUND_TEXT: &str = "It may have been deleted, or the link is wrong. Your other chats are in the list.";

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

/// A chat's title in the list.
pub(crate) fn chat_title(chat: &ChatSummary) -> String {
    match chat.title.trim() {
        "" => "Untitled".to_string(),
        title => title.to_string(),
    }
}

/// The width under which the window shows one column: the page's loading shell switches at the same width.
pub const NARROW: f32 = 640.;

/// Whether the window is narrower than [`NARROW`], such as a phone held upright.
pub(crate) fn narrow(window: &Window) -> bool {
    window.viewport_size().width < px(NARROW)
}

/// Desktop's text buttons (`nexus_desktop_ui::buttons`).
fn button(id: &'static str, label: &'static str, primary: bool, palette: Palette) -> gpui_kit::Stateful<gpui_kit::Div> {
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
