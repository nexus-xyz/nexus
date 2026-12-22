//! The app's one window: the chat list on the left, the open chat on the right, the composer under it.
//!
//! Each chat has its own address (`route`): opening one adds it to the tab's history, Back and Forward reopen it,
//! and a reload or a copied link opens it again.
//!
//! Sign-in, sign-up, onboarding and sign-out stay nexus.inc's own pages: the page that serves this app is behind
//! nexus.inc's sign-in, and its boot data says where Sign out goes (`route::Links`). Served anywhere else (a static
//! preview), the app has no sign-in and offers a preview with sample chats instead.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{
    App, AppContext, ClickEvent, Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription,
    TaskExt as _, Window, div, px,
};

#[cfg(target_family = "wasm")]
use crate::browser;
#[cfg(target_family = "wasm")]
use crate::gateway;
use crate::gateway::{ChatSummary, Failure, Message, Session};
use crate::route::{self, Links, PREVIEW_ORG, Route};
use crate::{direction, fonts};
#[cfg(target_family = "wasm")]
use nexus_client_core::sse;
use nexus_desktop_ui::palette::{Palette, ThemeChoice};
use nexus_desktop_ui::tokens;
use nexus_desktop_ui::{buttons, chat_message, external_link};
use nexus_desktop_values::chat_width::STANDARD_PX as CHAT_WIDTH;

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
    /// The window's text for screen readers and the browser's find.
    #[cfg(target_family = "wasm")]
    mirror: Option<crate::a11y::Mirror>,
    error: Option<SharedString>,
    composer: Entity<InputState>,
    transcript: ScrollHandle,
    /// Takes focus from the composer when a drag starts between messages, so Ctrl or Cmd + C copies what it selects.
    transcript_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl NexusWeb {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let composer = cx.new(|cx| InputState::new(window, cx).placeholder("Ask Nexus anything"));
        let subscription = cx.subscribe_in(&composer, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = event {
                this.submit(window, cx);
            }
        });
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
            #[cfg(target_family = "wasm")]
            mirror: crate::a11y::Mirror::new(),
            error: None,
            composer,
            transcript: ScrollHandle::new(),
            transcript_focus: cx.focus_handle(),
            _subscriptions: vec![subscription],
        };
        this.follow_history(cx);
        this.start(route, cx);
        this
    }

    /// Back and Forward reopen the chat their address names.
    #[cfg(target_family = "wasm")]
    fn follow_history(&mut self, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let mut cx = cx.to_async();
        browser::on_history(move || {
            view.update(&mut cx, |this, cx| {
                let route = Route::parse(&this.base, &browser::path());
                this.show(route.chat, cx);
            })
            .ok();
        });
    }

    #[cfg(not(target_family = "wasm"))]
    fn follow_history(&mut self, _: &mut Context<Self>) {}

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

    /// The address of the open chat. None while nexus.inc has not named the org.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    fn route_path(&self) -> Option<String> {
        let org = if self.preview {
            PREVIEW_ORG.to_string()
        } else {
            self.org.clone()?
        };
        let route = Route {
            org: Some(org),
            chat: self.open.id.clone(),
        };
        Some(route.path(&self.base))
    }

    /// The window's text for the accessibility copy (`a11y`).
    #[cfg(target_family = "wasm")]
    fn snapshot(&self) -> crate::a11y::Snapshot {
        use crate::a11y::{Line, Link, Snapshot};
        let error = self.error.as_ref().map(|error| error.to_string());
        if self.phase != Phase::Ready {
            return Snapshot {
                title: self.no_access_title().unwrap_or_else(|| "Nexus".into()),
                error,
                ..Snapshot::default()
            };
        }
        let error = error.or_else(|| self.open.missing.then(|| NOT_FOUND_TEXT.to_string()));
        Snapshot {
            title: self.open.title.clone(),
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
                    // Answers are Markdown; a person's own text stays as they typed it.
                    let text = if mine {
                        message.content.clone()
                    } else {
                        crate::a11y::plain(&message.content)
                    };
                    Line { mine, text }
                })
                .collect(),
            error,
        }
    }

    /// The address of chat `id`.
    fn chat_path(&self, id: &str) -> Option<String> {
        let org = if self.preview {
            Some(PREVIEW_ORG.to_string())
        } else {
            self.org.clone()
        };
        let route = Route {
            org: Some(org?),
            chat: Some(id.to_string()),
        };
        Some(route.path(&self.base))
    }

    /// Adds the open chat's address to the tab's history (`push`), or puts it in place of the current one.
    #[cfg_attr(not(target_family = "wasm"), allow(unused_variables))]
    fn set_address(&self, push: bool) {
        #[cfg(target_family = "wasm")]
        if let Some(path) = self.route_path()
            && path != browser::path()
        {
            if push {
                browser::push(&path)
            } else {
                browser::replace(&path)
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
        self.open = OpenChat {
            id: None,
            title: "New chat".into(),
            ..OpenChat::default()
        };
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

    fn new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.new_chat_draft();
        self.set_address(true);
        self.list_open = false;
        self.error = None;
        self.composer.update(cx, |composer, cx| composer.focus(window, cx));
        cx.notify();
    }

    /// Opens chat `id` and adds its address to the tab's history.
    fn open_chat(&mut self, id: String, cx: &mut Context<Self>) {
        if self.open.id.as_deref() == Some(id.as_str()) {
            return;
        }
        self.show_chat(id, cx);
        self.set_address(true);
    }

    /// Opens chat `id` in a new browser tab: a Ctrl- or Cmd-click, or a middle click, as on a link.
    fn open_chat_in_new_tab(&self, id: &str, cx: &mut Context<Self>) {
        if let Some(path) = self.chat_path(id) {
            cx.open_url(&path);
        }
    }

    /// Shows chat `id` with no change to the address. An answer still streaming goes on in the background; Gateway
    /// keeps it.
    fn show_chat(&mut self, id: String, cx: &mut Context<Self>) {
        self.turn += 1;
        self.list_open = false;
        let title = self
            .chats
            .iter()
            .find(|chat| chat.id == id)
            .map(|chat| chat.title.clone())
            .unwrap_or_default();
        self.error = None;
        if self.preview {
            let missing = !self.chats.iter().any(|chat| chat.id == id);
            self.open = OpenChat {
                id: Some(id.clone()),
                title: if missing { NOT_FOUND.into() } else { title },
                messages: crate::preview::messages(&id),
                streaming: None,
                missing,
            };
            self.transcript.scroll_to_bottom();
            cx.notify();
            return;
        }
        self.open = OpenChat {
            id: Some(id.clone()),
            title,
            ..OpenChat::default()
        };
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
                match chat {
                    Ok(chat) => {
                        this.open.title = chat.summary.title;
                        this.open.messages = chat.messages;
                        this.transcript.scroll_to_bottom();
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

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().trim().to_string();
        if text.is_empty() || self.open.streaming.is_some() || self.open.missing || self.phase != Phase::Ready {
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
        self.transcript.scroll_to_bottom();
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
                        this.transcript.scroll_to_bottom();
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
                        this.transcript.scroll_to_bottom();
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

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        if self.preview {
            self.preview = false;
            self.phase = Phase::SignedOut;
            self.chats.clear();
            self.open = OpenChat::default();
            self.turn += 1;
            #[cfg(target_family = "wasm")]
            browser::replace(&Route::default().path(&self.base));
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
}

impl Render for NexusWeb {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        // Desktop's own palette, solid: the browser has no Transparency setting and no colour theme yet.
        let dark = Palette::is_dark(ThemeChoice::System, window.appearance());
        apply_kit_theme(dark, window, cx);
        let palette = Palette::nexus(dark);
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
            // A narrow window on a home address starts on the chat list's empty column; on a chat, the page colour.
            Phase::Starting if narrow(window) => root.children(self.list_open.then(|| sidebar_frame(palette).w_full())),
            Phase::Starting => root.child(sidebar_frame(palette)),
            Phase::SignedOut => root.items_center().justify_center().child(self.signed_out(palette, cx)),
            Phase::NoAccess => root.items_center().justify_center().child(self.no_access(palette, cx)),
            // A narrow window shows one column: the chat list, or the open chat with a way back to the list.
            Phase::Ready if narrow(window) && self.list_open => root.child(self.sidebar(palette, cx).w_full()),
            Phase::Ready if narrow(window) => root.child(self.main(palette, true, cx)),
            Phase::Ready => root
                .child(self.sidebar(palette, cx))
                .child(self.main(palette, false, cx)),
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

    fn sidebar(&self, palette: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let who = match (&self.session, self.preview) {
            (_, true) => "Preview".to_string(),
            (Some(session), _) => session.tenant.name.clone(),
            (None, _) => String::new(),
        };
        let rows = self.chats.iter().map(|chat| {
            let selected = self.open.id.as_deref() == Some(chat.id.as_str());
            let id = chat.id.clone();
            let title = chat_title(chat);
            div()
                .id(SharedString::from(format!("chat-{}", chat.id)))
                .h(px(tokens::ROW_HEIGHT))
                .px_2()
                .flex()
                .items_center()
                .rounded(px(tokens::ROW_RADIUS))
                .when_selected(selected, palette.selected)
                .hover(|style| style.bg(palette.hover))
                .cursor_pointer()
                .overflow_hidden()
                .child(div().truncate().child(title))
                .on_click(cx.listener({
                    let id = id.clone();
                    move |this, event: &ClickEvent, _, cx| {
                        let modifiers = event.modifiers();
                        if modifiers.control || modifiers.platform {
                            this.open_chat_in_new_tab(&id, cx);
                        } else {
                            this.open_chat(id.clone(), cx);
                        }
                    }
                }))
                .on_aux_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if event.is_middle_click() {
                        this.open_chat_in_new_tab(&id, cx);
                    }
                }))
        });
        sidebar_frame(palette)
            .child(
                div()
                    .h(px(tokens::HEAD))
                    .px_4()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Nexus"))
                    .child(div().text_xs().text_color(palette.muted).truncate().child(who)),
            )
            .child(
                div().px_2().child(
                    div()
                        .id("new-chat")
                        .h(px(tokens::ROW_HEIGHT))
                        .px_2()
                        .flex()
                        .items_center()
                        .rounded(px(tokens::ROW_RADIUS))
                        .hover(|style| style.bg(palette.hover))
                        .cursor_pointer()
                        .child("New chat")
                        .on_click(cx.listener(|this, _, window, cx| this.new_chat(window, cx))),
                ),
            )
            .child(
                div()
                    .px_4()
                    .pt_3()
                    .pb_1()
                    .text_xs()
                    .text_color(palette.muted)
                    .child("Chats"),
            )
            .child(
                div()
                    .id("chats")
                    .flex_1()
                    .overflow_y_scroll()
                    .px_2()
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .child(
                div().p_2().border_t_1().border_color(palette.border).child(
                    div()
                        .id("sign-out")
                        .h(px(tokens::ROW_HEIGHT))
                        .px_2()
                        .flex()
                        .items_center()
                        .rounded(px(tokens::ROW_RADIUS))
                        .text_color(palette.muted)
                        .hover(|style| style.bg(palette.hover))
                        .cursor_pointer()
                        .child(if self.preview { "Leave preview" } else { "Sign out" })
                        .on_click(cx.listener(|this, _, _, cx| this.sign_out(cx))),
                ),
            )
    }

    fn main(&self, palette: Palette, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows: Vec<gpui_kit::AnyElement> = self
            .open
            .messages
            .iter()
            .enumerate()
            .map(|(index, message)| message_row(index, message.role == "user", message.content.clone(), palette))
            .collect();
        if let Some(answer) = &self.open.streaming {
            let text = if answer.is_empty() {
                "…".to_string()
            } else {
                answer.clone()
            };
            rows.push(message_row(rows.len(), false, text, palette));
        }
        let empty = rows.is_empty() && !self.open.missing;
        let missing = self.open.missing;
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .min_w_0()
            .child(
                div()
                    .h(px(tokens::HEAD))
                    .px_4()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(palette.border)
                    .children(narrow.then(|| {
                        div()
                            .id("chat-list")
                            .h(px(tokens::ROW_HEIGHT))
                            .px_2()
                            .flex()
                            .flex_none()
                            .items_center()
                            .rounded(px(tokens::ROW_RADIUS))
                            .text_color(palette.muted)
                            .hover(|style| style.bg(palette.hover))
                            .cursor_pointer()
                            .child("Chats")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.list_open = true;
                                cx.notify();
                            }))
                    }))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(self.open.title.clone()),
                    ),
            )
            .child(
                div()
                    .id("transcript")
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.transcript)
                    // A press on an answer focuses its text view. A press between messages focuses the transcript:
                    // with the composer focused, Ctrl or Cmd + C would copy the composer's empty selection instead.
                    // The window's Copy then copies what the drag selected.
                    .track_focus(&self.transcript_focus)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            if !this.transcript_focus.contains_focused(window, cx) {
                                this.transcript_focus.focus(window, cx);
                            }
                        }),
                    )
                    .child(
                        div()
                            .mx_auto()
                            .max_w(px(CHAT_WIDTH))
                            .w_full()
                            .px_4()
                            .py_6()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .children(empty.then(|| {
                                div()
                                    .pt_24()
                                    .text_center()
                                    .text_lg()
                                    .text_color(palette.muted)
                                    .child("What can I help with?")
                            }))
                            .children(missing.then(|| self.not_found(palette, cx)))
                            .children(rows),
                    ),
            )
            .children(self.error.clone().map(|error| {
                div()
                    .mx_auto()
                    .max_w(px(CHAT_WIDTH))
                    .w_full()
                    .px_4()
                    .pb_2()
                    .text_color(palette.destructive)
                    .child(error)
            }))
            // A chat that is not there takes no message.
            .children((!missing).then(|| {
                div().mx_auto().max_w(px(CHAT_WIDTH)).w_full().px_4().pb_4().child(
                    div()
                        .p_2()
                        .rounded(px(tokens::radius::COMPOSER))
                        .bg(palette.raised)
                        .border_1()
                        .border_color(palette.border)
                        .child(Input::new(&self.composer).appearance(false)),
                )
            }))
    }

    /// The open chat's address names a chat Gateway does not have.
    fn not_found(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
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

/// Whether the browser thinks it is online. Native builds (the tests) are.
fn online() -> bool {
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
fn chat_title(chat: &ChatSummary) -> String {
    if chat.title.is_empty() {
        "Untitled".to_string()
    } else {
        chat.title.clone()
    }
}

/// The sidebar's empty column.
fn sidebar_frame(palette: Palette) -> gpui_kit::Div {
    div()
        .w(px(tokens::SIDEBAR))
        .h_full()
        .flex()
        .flex_col()
        .flex_none()
        .bg(palette.sidebar)
        .border_r_1()
        .border_color(palette.border)
}

/// The width under which the window shows one column: the page's loading shell switches at the same width.
pub const NARROW: f32 = 640.;

/// Whether the window is narrower than [`NARROW`], such as a phone held upright.
fn narrow(window: &Window) -> bool {
    window.viewport_size().width < px(NARROW)
}

/// One message as Desktop's chat draws it (`nexus_desktop_ui::chat_message`): the person's in its bubble on the
/// right, an answer as Markdown.
fn message_row(index: usize, mine: bool, text: String, palette: Palette) -> gpui_kit::AnyElement {
    // Right-to-left text (Arabic, Hebrew, ...) aligns right, as a browser's `dir="auto"` does (`direction`).
    let right = direction::right_to_left(&text);
    if mine {
        let bubble = chat_message::question_bubble(palette).child(text);
        div()
            .flex()
            .justify_end()
            .child(if right { bubble.text_right() } else { bubble })
            .into_any_element()
    } else {
        // A new fallback font changes the id, so the answer shapes again with it (fonts::loaded).
        let id = gpui_kit::ElementId::NamedInteger(format!("message-{}", fonts::loaded()).into(), index as u64);
        let view = external_link::message_markdown(id, text.into()).selectable(true);
        let answer = chat_message::answer(view, palette);
        if right { answer.text_right() } else { answer }.into_any_element()
    }
}

/// Set the kit's global theme (which every Markdown view, input and scrollbar reads) to the page's light or dark, with
/// Desktop's fonts, as Desktop's workspace does. Without it, answers drew in the light theme's ink on the dark page.
/// It asks the kit what it holds now, so a system switch between light and dark follows on the next frame.
fn apply_kit_theme(dark: bool, window: &mut Window, cx: &mut App) {
    if !kit_theme_is(Theme::global(cx), dark) {
        Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx);
        Theme::update(cx, |theme| {
            theme.font_family = tokens::UI_FONT.into();
            theme.mono_font_family = tokens::CODE_FONT.into();
        });
    }
}

fn kit_theme_is(theme: &Theme, dark: bool) -> bool {
    theme.mode.is_dark() == dark
        && theme.font_family.as_ref() == tokens::UI_FONT
        && theme.mono_font_family.as_ref() == tokens::CODE_FONT
}

/// Desktop's text buttons (`nexus_desktop_ui::buttons`).
fn button(id: &'static str, label: &'static str, primary: bool, palette: Palette) -> gpui_kit::Stateful<gpui_kit::Div> {
    if primary {
        buttons::primary_button(id, label, palette)
    } else {
        buttons::button(id, label, palette)
    }
}

trait StyledExt: Styled + Sized {
    fn when_selected(self, selected: bool, colour: gpui_kit::Hsla) -> Self {
        if selected { self.bg(colour) } else { self }
    }
}

impl<T: Styled> StyledExt for T {}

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
