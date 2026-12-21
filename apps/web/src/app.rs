//! The app's one window: the chat list on the left, the open chat on the right, the composer under it.
//!
//! Sign-in, sign-up, onboarding and sign-out stay nexus.inc's own pages: the page that serves this app is behind
//! nexus.inc's sign-in, and Sign out goes to nexus.inc's sign-out (`/app/gpui/sign-out`). Served anywhere else (a
//! static preview), the app has no sign-in and offers a preview with sample chats instead.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    App, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, TaskExt as _, Window, div, px,
};

#[cfg(target_family = "wasm")]
use crate::gateway;
use crate::gateway::{ChatSummary, Failure, Message, Session};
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
}

pub struct NexusWeb {
    phase: Phase,
    session: Option<Session>,
    /// The preview: sample chats, answers written here.
    preview: bool,
    chats: Vec<ChatSummary>,
    open: OpenChat,
    error: Option<SharedString>,
    composer: Entity<InputState>,
    transcript: ScrollHandle,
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
        let mut this = NexusWeb {
            phase: Phase::Starting,
            session: None,
            preview: false,
            chats: Vec::new(),
            open: OpenChat::default(),
            error: None,
            composer,
            transcript: ScrollHandle::new(),
            _subscriptions: vec![subscription],
        };
        this.start(cx);
        this
    }

    #[cfg(target_family = "wasm")]
    fn start(&mut self, cx: &mut Context<Self>) {
        let org = gateway::query("org");
        cx.spawn(async move |this, cx| {
            let signed_in = gateway::sign_in(org.as_deref()).await;
            this.update(cx, |this, cx| {
                match signed_in {
                    Ok(session) => {
                        this.session = Some(session);
                        this.phase = Phase::Ready;
                        this.new_chat_draft();
                        this.load_chats(cx);
                    }
                    Err(Failure::SignedOut) => this.phase = Phase::SignedOut,
                    Err(error) => {
                        this.phase = Phase::SignedOut;
                        this.error = Some(error.to_string().into());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    #[cfg(not(target_family = "wasm"))]
    fn start(&mut self, _: &mut Context<Self>) {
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
        cx.notify();
    }

    /// An empty chat on the right, made on Gateway with its first message.
    fn new_chat_draft(&mut self) {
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
        self.error = Some(error.to_string().into());
    }

    fn new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.new_chat_draft();
        self.error = None;
        self.composer.update(cx, |composer, cx| composer.focus(window, cx));
        cx.notify();
    }

    fn open_chat(&mut self, id: String, cx: &mut Context<Self>) {
        if self.open.streaming.is_some() {
            return;
        }
        let title = self
            .chats
            .iter()
            .find(|chat| chat.id == id)
            .map(|chat| chat.title.clone())
            .unwrap_or_default();
        self.error = None;
        if self.preview {
            self.open = OpenChat {
                id: Some(id.clone()),
                title,
                messages: crate::preview::messages(&id),
                streaming: None,
            };
            self.transcript.scroll_to_bottom();
            cx.notify();
            return;
        }
        self.open = OpenChat {
            id: Some(id.clone()),
            title,
            messages: Vec::new(),
            streaming: None,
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
        if text.is_empty() || self.open.streaming.is_some() || self.phase != Phase::Ready {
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
        cx.spawn(async move |this, cx| {
            for word in words {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(28))
                    .await;
                let going = this
                    .update(cx, |this, cx| {
                        if let Some(answer) = this.open.streaming.as_mut() {
                            answer.push_str(&word);
                        }
                        this.transcript.scroll_to_bottom();
                        cx.notify();
                    })
                    .is_ok();
                if !going {
                    return;
                }
            }
            this.update(cx, |this, cx| this.finish_answer(cx)).ok();
        })
        .detach();
    }

    fn finish_answer(&mut self, cx: &mut Context<Self>) {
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
        cx.spawn(async move |this, cx| {
            let id = match existing {
                Some(id) => id,
                None => match gateway::new_chat(&token).await {
                    Ok(chat) => {
                        let id = chat.id.clone();
                        let made = this.update(cx, |this, cx| {
                            this.open.id = Some(id.clone());
                            this.chats.insert(0, chat);
                            cx.notify();
                        });
                        if made.is_err() {
                            return;
                        }
                        id
                    }
                    Err(error) => {
                        this.update(cx, |this, cx| {
                            this.open.streaming = None;
                            this.fail(error);
                            cx.notify();
                        })
                        .ok();
                        return;
                    }
                },
            };
            let streamed = gateway::send_message(&token, &id, &text, |chunk| {
                let delta = sse::delta(chunk).map(str::to_string);
                let title = sse::session_title(chunk).map(str::to_string);
                this.update(cx, |this, cx| {
                    if let Some(delta) = delta
                        && let Some(answer) = this.open.streaming.as_mut()
                    {
                        answer.push_str(&delta);
                    }
                    if let Some(title) = title {
                        this.open.title = title.clone();
                        if let Some(row) = this.chats.iter_mut().find(|chat| chat.id == id) {
                            row.title = title;
                        }
                    }
                    this.transcript.scroll_to_bottom();
                    cx.notify();
                })
                .ok();
            })
            .await;
            if let Err(error) = streamed {
                this.update(cx, |this, _| this.fail(error)).ok();
            }
            this.update(cx, |this, cx| this.finish_answer(cx)).ok();
        })
        .detach();
    }

    #[cfg(not(target_family = "wasm"))]
    fn send(&mut self, _: String, _: &mut Context<Self>) {}

    fn sign_in(&mut self, _: &mut Context<Self>) {
        #[cfg(target_family = "wasm")]
        gateway::go("/app/gpui");
    }

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        if self.preview {
            self.preview = false;
            self.phase = Phase::SignedOut;
            self.chats.clear();
            self.open = OpenChat::default();
            cx.notify();
        } else {
            #[cfg(target_family = "wasm")]
            gateway::go("/app/gpui/sign-out");
        }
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
        // Desktop's own palette, solid: the browser has no Transparency setting and no colour theme yet.
        let palette = Palette::nexus(Palette::is_dark(ThemeChoice::System, window.appearance()));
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
            Phase::Starting => root.children((!narrow(window)).then(|| sidebar_frame(palette))),
            Phase::SignedOut => root.items_center().justify_center().child(self.signed_out(palette, cx)),
            Phase::Ready => root
                .child(self.sidebar(palette, cx))
                .child(self.main(palette, window, cx)),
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

    fn sidebar(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let who = match (&self.session, self.preview) {
            (_, true) => "Preview".to_string(),
            (Some(session), _) => session.tenant.name.clone(),
            (None, _) => String::new(),
        };
        let rows = self.chats.iter().map(|chat| {
            let selected = self.open.id.as_deref() == Some(chat.id.as_str());
            let id = chat.id.clone();
            let title = if chat.title.is_empty() {
                "Untitled".to_string()
            } else {
                chat.title.clone()
            };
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
                .on_click(cx.listener(move |this, _, _, cx| this.open_chat(id.clone(), cx)))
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

    fn main(&self, palette: Palette, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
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
        let empty = rows.is_empty();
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
                    .border_b_1()
                    .border_color(palette.border)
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
            .child(
                div().mx_auto().max_w(px(CHAT_WIDTH)).w_full().px_4().pb_4().child(
                    div()
                        .p_2()
                        .rounded(px(tokens::radius::COMPOSER))
                        .bg(palette.raised)
                        .border_1()
                        .border_color(palette.border)
                        .child(Input::new(&self.composer).appearance(false)),
                ),
            )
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
    if mine {
        div()
            .flex()
            .justify_end()
            .child(chat_message::question_bubble(palette).child(text))
            .into_any_element()
    } else {
        let view = external_link::message_markdown(("message", index), text.into()).selectable(true);
        chat_message::answer(view, palette).into_any_element()
    }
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
