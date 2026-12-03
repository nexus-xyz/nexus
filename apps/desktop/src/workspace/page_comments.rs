//! The open page's comments rail in the Artifacts tab (`page_panel.rs`): its threads, Open, Resolved and All,
//! Reply, Resolve and Delete, and the field that adds a comment on the whole page or a reply. It reads Gateway's
//! `GET /v1/pages/{id}/comments` when the page opens and again after each change of ours; Gateway sends no stream.
//! The rules it draws by are in `page_comment_rules.rs`.
//!
//! A new thread may be on a doc's passage or a canvas's pin (`page_comment_anchors.rs`): the page reports them, and
//! the rail hands the Workspace the scripts that draw the threads' pins and marks in the page. A pin or passage is
//! written and read in the comment card over the page (`page_comment_card.rs`), which reads its threads from here.
//!
//! In full view the rail sits beside the page. A narrower Workbench shows it as a drawer over the page, so the page
//! keeps its width and does not lay itself out again.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::{Value, json};

use super::gateway_access::AccountGateway;
use super::glyph;
use super::page_canvas;
use super::page_comment_anchors::{self as anchors, Anchor};
use super::page_comment_rules::{self as rules, Comment, Comments, Draft, Filter, Thread};
use crate::gateway::Verb;
use crate::model::SessionSummary;
use crate::pages::ui;
use crate::palette::Palette;

/// The rail's width beside the page, as the design's comment margin.
pub(super) const RAIL_WIDTH: f32 = 264.;
/// The drawer's width over a narrow Workbench.
pub(super) const DRAWER_WIDTH: f32 = 320.;
/// Below this Workbench width the rail is a drawer over the page.
pub(super) const DRAWER_BELOW: f32 = 900.;

/// What the rail has read.
enum Load {
    Loading,
    Ready {
        comments: Comments,
        threads: Vec<Thread>,
    },
    Failed(String),
    /// Comments are not for you on this page (404, or pages turned off): the rail and its button hide.
    Hidden,
}

/// What the Workspace hears: the threads, the open count or the button's place changed (and with them the page's pins
/// and marks), the person closed the rail, asked to see a thread's passage or pin in the page, or Ask Nexus opened a
/// chat on the page, with the instruction to send there.
pub(crate) enum RailEvent {
    Changed,
    Close,
    Focus(String),
    Asked {
        session: SessionSummary,
        instruction: String,
    },
}

/// What Ask Nexus is running on: one thread, or every open thread.
#[derive(Clone, PartialEq)]
enum Asking {
    Thread(String),
    AllOpen,
}

pub(crate) struct PageCommentsRail {
    gateway: AccountGateway,
    page_id: String,
    /// The version shown, for a new thread on the whole page.
    version: Option<u32>,
    load: Load,
    /// How many reads of the comments finished.
    reads: u64,
    filter: Filter,
    /// The thread a reply goes to, while Reply is picked.
    reply_to: Option<String>,
    /// What a new thread is on: a passage selected in a doc or a pin placed on a canvas; else the whole page.
    anchor: Option<Anchor>,
    /// The thread the page marks: the one whose pin or passage the person clicked.
    active: Option<String>,
    field: Entity<TextareaState>,
    sending: bool,
    asking: Option<Asking>,
    /// Why the last change of ours did not go through.
    error: Option<String>,
    scroll: ScrollHandle,
    _field: Subscription,
}

impl EventEmitter<RailEvent> for PageCommentsRail {}

impl PageCommentsRail {
    pub(crate) fn new(
        gateway: AccountGateway,
        page_id: String,
        version: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Comment on this page…")
                .submit_on_enter(true)
                .auto_grow(1, 6)
        });
        let subscription = cx.subscribe_in(&field, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = event {
                this.send(window, cx);
            }
        });
        let mut rail = Self {
            gateway,
            page_id,
            version,
            load: Load::Loading,
            reads: 0,
            filter: Filter::default(),
            reply_to: None,
            anchor: None,
            active: None,
            field,
            sending: false,
            asking: None,
            error: None,
            scroll: ScrollHandle::new(),
            _field: subscription,
        };
        rail.reload(cx);
        rail
    }

    /// The page's open threads, for the header's button; `None` while comments are hidden or not read yet.
    pub(crate) fn open_count(&self) -> Option<usize> {
        match &self.load {
            Load::Ready { threads, .. } => Some(rules::open_count(threads)),
            _ => None,
        }
    }

    /// Whether the rail's field has the keys.
    #[cfg(test)]
    pub(crate) fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.field.focus_handle(cx).is_focused(window)
    }

    /// Whether the header shows the Comments button.
    pub(crate) fn available(&self) -> bool {
        !matches!(self.load, Load::Hidden)
    }

    /// What the page runs to draw the threads: a canvas's pins (with the one being placed and the one shown), and a
    /// doc's marked passages. Places only, never a comment's text. Empty until the comments are read.
    pub(crate) fn page_scripts(&self) -> Vec<String> {
        let Load::Ready { threads, .. } = &self.load else {
            return Vec::new();
        };
        let draft = match &self.anchor {
            Some(Anchor::Pin { pin, .. }) => Some(pin),
            _ => None,
        };
        let pins = anchors::pins_message(threads, self.version, draft, self.active.as_deref());
        vec![
            page_canvas::to_page(&pins),
            page_canvas::mark_quotes(&anchors::quote_marks(threads)),
        ]
    }

    /// The next new thread is on `anchor`, and the rail's field takes the keys to write it.
    pub(crate) fn anchor_on(&mut self, anchor: Anchor, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_anchor(anchor, cx);
        self.field.update(cx, |field, cx| field.focus(window, cx));
    }

    /// The next new thread is on `anchor`: a passage selected in a doc, or a pin placed on a canvas. The page draws a
    /// pin being placed.
    pub(crate) fn pick_anchor(&mut self, anchor: Anchor, cx: &mut Context<Self>) {
        self.anchor = Some(anchor);
        self.reply_to = None;
        self.active = None;
        self.error = None;
        cx.emit(RailEvent::Changed);
        cx.notify();
    }

    /// What the next new thread is on, if not the whole page.
    pub(crate) fn anchor(&self) -> Option<&Anchor> {
        self.anchor.as_ref()
    }

    /// The version shown, for a new thread.
    pub(crate) fn version(&self) -> Option<u32> {
        self.version
    }

    /// Whether the comments were read and the page is yours.
    pub(crate) fn owner(&self) -> bool {
        matches!(&self.load, Load::Ready { comments, .. } if comments.owner)
    }

    /// How many reads of the comments finished: a read after a change of ours has it.
    pub(crate) fn reads(&self) -> u64 {
        self.reads
    }

    /// Thread `id`, when the comments were read and it is there.
    pub(crate) fn thread(&self, id: &str) -> Option<&Thread> {
        match &self.load {
            Load::Ready { threads, .. } => threads.iter().find(|thread| thread.root.id == id),
            _ => None,
        }
    }

    /// Thread `id`'s pin number, when it is pinned.
    pub(crate) fn pin_number(&self, id: &str) -> Option<usize> {
        match &self.load {
            Load::Ready { threads, .. } => anchors::pin_number(threads, id),
            _ => None,
        }
    }

    /// `POST` a comment's `body` (`rules::new_comment`): the caller reads the answer, then `reload`s.
    pub(crate) fn post(&self, body: Value) -> impl std::future::Future<Output = nexus_client::Result<Value>> + 'static {
        self.gateway
            .request_typed(Verb::Post, nexus_client::page_comments::list(&self.page_id), Some(body))
    }

    /// Ask Nexus to make the change thread `id` asks for.
    pub(crate) fn ask_thread(&mut self, id: String, cx: &mut Context<Self>) {
        self.ask(Asking::Thread(id), cx);
    }

    /// Whether Ask Nexus is running on thread `id`.
    pub(crate) fn asking_thread(&self, id: &str) -> bool {
        matches!(&self.asking, Some(Asking::Thread(asked)) if asked == id)
    }

    /// The page marks thread `id`, or none.
    pub(crate) fn set_active(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if self.active != id {
            self.active = id;
            cx.emit(RailEvent::Changed);
            cx.notify();
        }
    }

    /// The canvas dropped the pin it was placing.
    pub(crate) fn drop_pin(&mut self, cx: &mut Context<Self>) {
        if matches!(self.anchor, Some(Anchor::Pin { .. })) {
            self.clear_anchor(cx);
        }
    }

    pub(crate) fn clear_anchor(&mut self, cx: &mut Context<Self>) {
        self.anchor = None;
        cx.emit(RailEvent::Changed);
        cx.notify();
    }

    /// The reader clicked thread `id`'s pin or passage in the page: the rail lists and marks it.
    pub(crate) fn open_thread(&mut self, id: String, cx: &mut Context<Self>) {
        if let Load::Ready { threads, .. } = &self.load
            && let Some(thread) = threads.iter().find(|thread| thread.root.id == id)
            && !self.filter.shows(thread)
        {
            self.filter = Filter::All;
        }
        self.active = Some(id);
        cx.emit(RailEvent::Changed);
        cx.notify();
    }

    /// The person clicked thread `id`'s pin or passage in the rail: the page brings it into view.
    fn show_in_page(&mut self, id: String, cx: &mut Context<Self>) {
        self.active = Some(id.clone());
        cx.emit(RailEvent::Changed);
        cx.emit(RailEvent::Focus(id));
        cx.notify();
    }

    /// Read the page's comments again.
    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        let request = self
            .gateway
            .request_typed(Verb::Get, nexus_client::page_comments::list(&self.page_id), None);
        cx.spawn(async move |this, cx| {
            let answer = request.await;
            // Fails only when the rail closed meanwhile.
            this.update(cx, |this, cx| this.loaded(answer, cx)).ok();
        })
        .detach();
    }

    fn loaded(&mut self, answer: nexus_client::Result<Value>, cx: &mut Context<Self>) {
        self.reads += 1;
        self.load = match answer {
            Ok(answer) => match serde_json::from_value::<Comments>(answer) {
                Ok(comments) => {
                    let threads = rules::threads(&comments.comments);
                    // A thread replied to may be gone.
                    if self
                        .reply_to
                        .as_deref()
                        .is_some_and(|id| !threads.iter().any(|thread| thread.root.id == id))
                    {
                        self.reply_to = None;
                    }
                    Load::Ready { comments, threads }
                }
                Err(error) => {
                    log::warn!("page comments: unreadable answer: {error}");
                    Load::Failed("Comments did not load.".into())
                }
            },
            Err(nexus_client::Error::Core(error)) if rules::hides_comments(error.status, error.code.as_deref()) => {
                Load::Hidden
            }
            Err(error) => {
                log::warn!("page comments: {error}");
                Load::Failed("Comments did not load.".into())
            }
        };
        cx.emit(RailEvent::Changed);
        cx.notify();
    }

    /// Send what the field holds: a reply in the picked thread, or a new thread on the whole page.
    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sending {
            return;
        }
        let text = self.field.read(cx).value().to_string();
        let body = match rules::new_comment(&text, self.reply_to.as_deref(), self.anchor.as_ref(), self.version) {
            Ok(body) => body,
            Err(Draft::Empty) => return,
            Err(Draft::TooLong(length)) => {
                self.error = Some(format!(
                    "A comment holds up to {} characters; this one has {length}.",
                    rules::MAX_BODY
                ));
                return cx.notify();
            }
        };
        self.sending = true;
        self.error = None;
        let request =
            self.gateway
                .request_typed(Verb::Post, nexus_client::page_comments::list(&self.page_id), Some(body));
        cx.spawn_in(window, async move |this, cx| {
            let answer = request.await;
            // Fails only when the rail closed meanwhile.
            this.update_in(cx, |this, window, cx| {
                this.sending = false;
                match answer {
                    Ok(_) => {
                        this.field.update(cx, |field, cx| field.set_value("", window, cx));
                        // A reply leaves the anchor picked for the next thread; a new thread used it.
                        if this.reply_to.take().is_none() {
                            this.anchor = None;
                        }
                    }
                    Err(error) => this.error = Some(failure(&error, "Your comment was not sent.")),
                }
                this.reload(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Resolve the thread `id` or open it again.
    pub(crate) fn resolve(&mut self, id: String, resolved: bool, cx: &mut Context<Self>) {
        let path = nexus_client::page_comments::comment(&self.page_id, &id);
        let request = self
            .gateway
            .request_typed(Verb::Patch, path, Some(json!({ "resolved": resolved })));
        self.change(request, "That thread did not change.", cx);
    }

    /// Delete the comment `id`; a thread's first comment takes its replies with it.
    pub(crate) fn delete(&mut self, id: String, cx: &mut Context<Self>) {
        let path = nexus_client::page_comments::comment(&self.page_id, &id);
        let request = self.gateway.request_typed(Verb::Delete, path, None);
        if self.reply_to.as_deref() == Some(id.as_str()) {
            self.reply_to = None;
        }
        self.change(request, "That comment was not deleted.", cx);
    }

    /// Run a change, then read the comments again, whether it went through or not.
    fn change(
        &mut self,
        request: impl std::future::Future<Output = nexus_client::Result<Value>> + 'static,
        failed: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.error = None;
        cx.spawn(async move |this, cx| {
            let answer = request.await;
            // Fails only when the rail closed meanwhile.
            this.update(cx, |this, cx| {
                if let Err(error) = answer {
                    this.error = Some(failure(&error, failed));
                }
                this.reload(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Ask Nexus to make the change one thread asks for, or every open thread. Gateway posts a reply in each thread
    /// and opens a chat of yours on the page; the Workspace goes there and sends the instruction it answers.
    fn ask(&mut self, asking: Asking, cx: &mut Context<Self>) {
        if self.asking.is_some() {
            return;
        }
        let (path, body) = match &asking {
            Asking::Thread(id) => (nexus_client::page_comments::ask(&self.page_id, id), None),
            // No thread ids: Gateway sends every open thread.
            Asking::AllOpen => (nexus_client::page_comments::ask_many(&self.page_id), Some(json!({}))),
        };
        let request = self.gateway.request_typed(Verb::Post, path, body);
        self.asking = Some(asking);
        self.error = None;
        cx.spawn(async move |this, cx| {
            let answer = request.await;
            // Fails only when the rail closed meanwhile.
            this.update(cx, |this, cx| {
                this.asking = None;
                match answer.map(|asked| asked_chat(&asked)) {
                    Ok(Some((session, instruction))) => cx.emit(RailEvent::Asked { session, instruction }),
                    Ok(None) => this.error = Some("Gateway sent no chat for it.".into()),
                    Err(error) => this.error = Some(failure(&error, "Nexus was not asked.")),
                }
                // Gateway posted a reply in each thread asked.
                this.reload(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn pick_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        cx.notify();
    }

    fn reply(&mut self, thread: String, window: &mut Window, cx: &mut Context<Self>) {
        self.reply_to = Some(thread);
        self.field.update(cx, |field, cx| field.focus(window, cx));
        cx.notify();
    }

    fn cancel_reply(&mut self, cx: &mut Context<Self>) {
        self.reply_to = None;
        cx.notify();
    }
}

/// The chat an Ask Nexus answer opened, and the instruction to send there.
fn asked_chat(asked: &Value) -> Option<(SessionSummary, String)> {
    SessionSummary::from_json(&asked["session"]).zip(crate::model::text(asked, "instruction"))
}

/// What a refused change says: Gateway's own reason when it has one we word, else `fallback`.
pub(crate) fn failure(error: &nexus_client::Error, fallback: &str) -> String {
    match error {
        nexus_client::Error::Core(error) => rules::refusal(error.code.as_deref()).unwrap_or(fallback).to_string(),
        nexus_client::Error::Transport(_) => format!("{fallback} Check your connection."),
    }
}

impl Render for PageCommentsRail {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::pages::palette(cx);
        v_flex()
            .size_full()
            .bg(palette.background)
            .child(self.render_head(palette, cx))
            .child(self.render_body(palette, cx))
            .children(
                self.error
                    .clone()
                    .map(|error| div().px(px(12.)).pb(px(8.)).child(ui::error_line(error, palette))),
            )
            .child(self.render_field(palette, cx))
    }
}

impl PageCommentsRail {
    fn render_head(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .h(px(40.))
            .flex_none()
            .px(px(12.))
            .gap(px(4.))
            .border_b_1()
            .border_color(palette.border)
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.strong)
                    .child("Comments"),
            )
            .children(Filter::ALL.map(|filter| {
                ui::chip(
                    ("page-comments-filter", filter as usize),
                    filter.label(),
                    filter == self.filter,
                    palette,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.pick_filter(filter, cx)))
            }))
            .child(
                div()
                    .id("page-comments-close")
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::tokens::radius::CONTROL))
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover))
                    .child(glyph(Lucide::X, palette.icon).size(px(14.)))
                    .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Hide comments").build(window, cx))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(RailEvent::Close))),
            )
    }

    fn render_body(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let centered = |text: String| {
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .items_center()
                .justify_center()
                .p(px(24.))
                .text_size(px(13.))
                .text_color(palette.muted)
                .text_center()
                .child(text)
        };
        let (comments, threads) = match &self.load {
            Load::Loading => return centered("Loading comments…".into()).into_any_element(),
            Load::Hidden => return centered(String::new()).into_any_element(),
            Load::Failed(error) => {
                return v_flex()
                    .flex_1()
                    .min_h(px(0.))
                    .items_center()
                    .justify_center()
                    .gap(px(10.))
                    .text_size(px(13.))
                    .text_color(palette.muted)
                    .child(error.clone())
                    .child(
                        ui::button("page-comments-retry", "Try again", palette).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.load = Load::Loading;
                                this.reload(cx);
                                cx.notify();
                            },
                        )),
                    )
                    .into_any_element();
            }
            Load::Ready { comments, threads } => (comments, threads),
        };
        let owner = comments.owner;
        let shown: Vec<&Thread> = threads.iter().filter(|thread| self.filter.shows(thread)).collect();
        if shown.is_empty() {
            let text = if threads.is_empty() {
                "No comments yet. Add one below.".to_string()
            } else {
                self.filter.empty().to_string()
            };
            return centered(text).into_any_element();
        }
        div()
            .id("page-comments-threads")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                v_flex()
                    .p(px(12.))
                    .gap(px(10.))
                    .when(rules::can_ask_all(threads, owner), |list| {
                        let label = if self.asking == Some(Asking::AllOpen) {
                            "Asking Nexus…".to_string()
                        } else {
                            format!("Ask Nexus on {} open threads", rules::open_count(threads))
                        };
                        list.child(
                            ui::button("page-comments-ask-all", label, palette)
                                .on_click(cx.listener(|this, _, _, cx| this.ask(Asking::AllOpen, cx))),
                        )
                    })
                    .children(shown.into_iter().map(|thread| {
                        let pin = anchors::pin_number(threads, &thread.root.id);
                        self.render_thread(thread, pin, owner, palette, cx)
                    })),
            )
            .into_any_element()
    }

    fn render_thread(
        &self,
        thread: &Thread,
        pin: Option<usize>,
        owner: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = thread.root.id.clone();
        let open = thread.open();
        let replying = self.reply_to.as_deref() == Some(id.as_str());
        let shown = self.active.as_deref() == Some(id.as_str());
        let mut actions = h_flex().gap(px(12.)).text_size(px(12.)).text_color(palette.muted);
        if open {
            let reply_id = id.clone();
            actions = actions.child(
                action(("page-comment-reply", &id), "Reply", palette)
                    .on_click(cx.listener(move |this, _, window, cx| this.reply(reply_id.clone(), window, cx))),
            );
        }
        if rules::can_ask(thread, owner) {
            let asking = self.asking.as_ref() == Some(&Asking::Thread(id.clone()));
            let ask_id = id.clone();
            actions = actions.child(
                action(
                    ("page-comment-ask", &id),
                    if asking { "Asking Nexus…" } else { "Ask Nexus" },
                    palette,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.ask(Asking::Thread(ask_id.clone()), cx))),
            );
        }
        if rules::can_resolve(thread, owner) {
            let resolve_id = id.clone();
            actions = actions.child(
                action(
                    ("page-comment-resolve", &id),
                    if open { "Resolve" } else { "Reopen" },
                    palette,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.resolve(resolve_id.clone(), open, cx))),
            );
        }
        v_flex()
            .id(SharedString::from(format!("page-thread-{id}")))
            .p(px(12.))
            .gap(px(8.))
            .rounded(px(10.))
            .bg(palette.raised)
            .border_1()
            .border_color(if replying || shown {
                palette.muted
            } else {
                transparent_black()
            })
            .when(!open, |thread| thread.opacity(0.7))
            .child(self.render_comment(&thread.root, owner, palette, cx))
            .children(thread.root.quote.as_ref().map(|quote| {
                let focus_id = id.clone();
                div()
                    .id(SharedString::from(format!("page-thread-quote-{id}")))
                    .pl(px(8.))
                    .border_l_2()
                    .border_color(palette.status_waiting)
                    .text_size(px(12.))
                    .text_color(palette.secondary)
                    .line_clamp(3)
                    .cursor_pointer()
                    .child(quote.clone())
                    .on_click(cx.listener(move |this, _, _, cx| this.show_in_page(focus_id.clone(), cx)))
            }))
            .children(thread.root.pin.as_ref().zip(pin).map(|(place, n)| {
                let focus_id = id.clone();
                h_flex()
                    .id(SharedString::from(format!("page-thread-pin-{id}")))
                    .gap(px(6.))
                    .text_size(px(11.5))
                    .text_color(palette.secondary)
                    .cursor_pointer()
                    .child(pin_dot(n.to_string(), palette))
                    .child(anchors::pin_place(place))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_in_page(focus_id.clone(), cx)))
            }))
            .children(
                self.version
                    .filter(|version| i64::from(*version) != thread.root.version && thread.root.version > 0)
                    .map(|_| {
                        div()
                            .text_size(px(11.5))
                            .text_color(palette.muted)
                            .child(format!("On v{}", thread.root.version))
                    }),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(palette.foreground)
                    .child(thread.root.body.clone()),
            )
            .children(thread.replies.iter().map(|reply| {
                v_flex()
                    .pt(px(8.))
                    .gap(px(4.))
                    .border_t_1()
                    .border_color(palette.border)
                    .child(self.render_comment(reply, owner, palette, cx))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(palette.foreground)
                            .child(reply.body.clone()),
                    )
            }))
            .child(actions)
            .into_any_element()
    }

    /// A comment's byline: avatar, name, time and, when it may go, Delete.
    fn render_comment(
        &self,
        comment: &Comment,
        owner: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let name = rules::author(comment);
        let delete = rules::can_delete(comment, owner).then(|| {
            let id = comment.id.clone();
            div()
                .id(SharedString::from(format!("page-comment-delete-{id}")))
                .cursor_pointer()
                .child(glyph(Lucide::Trash, palette.icon).size(px(13.)))
                .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Delete").build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| this.delete(id.clone(), cx)))
        });
        h_flex()
            .gap(px(8.))
            .text_size(px(12.5))
            .child(avatar(&name, palette))
            .child(
                div()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(palette.strong)
                    .child(name),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(11.5))
                    .text_color(palette.muted)
                    .whitespace_nowrap()
                    .child(crate::pull_page::comment_time(&comment.created_at)),
            )
            .children(delete)
    }

    fn render_field(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let replying = self.reply_to.is_some();
        // A reply joins its thread's anchor; the one picked waits for the next thread.
        let anchor = self.anchor.as_ref().filter(|_| !replying).map(|anchor| {
            let dot = matches!(anchor, Anchor::Pin { .. }).then(|| pin_dot("+".into(), palette));
            h_flex()
                .gap(px(6.))
                .text_size(px(11.5))
                .text_color(palette.secondary)
                .children(dot)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(anchor.label()),
                )
                .child(
                    div()
                        .id("page-comment-drop-anchor")
                        .cursor_pointer()
                        .child(glyph(Lucide::X, palette.icon).size(px(12.)))
                        .tooltip(|window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new("Comment on the whole page").build(window, cx)
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.clear_anchor(cx))),
                )
        });
        let place = if replying {
            "Replying"
        } else if self.anchor.is_some() {
            ""
        } else {
            "On the whole page"
        };
        v_flex()
            .flex_none()
            .m(px(12.))
            .mt(px(0.))
            .p(px(10.))
            .gap(px(8.))
            .rounded(px(10.))
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .children(anchor)
            .child(
                div()
                    .debug_selector(|| "page-comments-field".into())
                    .child(Textarea::new(&self.field).appearance(false)),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .text_size(px(11.5))
                    .text_color(palette.muted)
                    .child(div().flex_1().child(place))
                    .when(replying, |row| {
                        row.child(
                            ui::ghost_button("page-comment-cancel-reply", "Cancel", palette)
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_reply(cx))),
                        )
                    })
                    .child(
                        ui::primary_button(
                            "page-comment-send",
                            if self.sending {
                                "Sending…"
                            } else if replying {
                                "Reply"
                            } else {
                                "Comment"
                            },
                            palette,
                        )
                        .debug_selector(|| "page-comment-send".into())
                        .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
                    ),
            )
    }
}

/// A comment author's initials in a round badge.
pub(super) fn avatar(name: &str, palette: Palette) -> Div {
    div()
        .size(px(22.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(palette.selected)
        .text_size(px(10.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette.foreground)
        .child(rules::initials(name))
}

/// A pin's numbered dot, as the canvas draws it: `+` for the one being placed.
pub(super) fn pin_dot(text: String, palette: Palette) -> Div {
    div()
        .size(px(18.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(9.))
        .rounded_bl(px(2.))
        .bg(palette.status_waiting)
        .text_size(px(10.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette.background)
        .child(text)
}

/// A text action under a thread: Reply, Resolve or Reopen.
fn action(id: (&'static str, &str), text: &'static str, palette: Palette) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("{}-{}", id.0, id.1)))
        .cursor_pointer()
        .hover(|style| style.text_color(palette.foreground))
        .child(text)
}
