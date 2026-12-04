//! The comment card over the page, as Claude's artifacts comment in place. A click with a canvas's Comment tool, a
//! click on a thread's pin or a doc's marked passage, or Comment on a doc's selection opens it at that point. A new
//! thread is written in it; a thread shows in it with its replies, Reply, Resolve and, for the page's owner, Ask
//! Nexus. Esc, its close button or a click elsewhere closes it.
//!
//! The rail (`page_comments.rs`) keeps the threads, the anchor of the thread being written and the list. The card
//! reads them from the rail and asks the rail to change them, so the two never disagree.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::glass::FloatingGround;
use super::glyph;
use super::page_comment_anchors::{self as anchors, Anchor};
use super::page_comment_rules::{self as rules, Comment, Draft, Thread};
use super::page_comments::{self as rail, PageCommentsRail};
use crate::pages::ui;
use crate::palette::Palette;

/// The card's width, as the design's pinned thread.
pub(super) const CARD_WIDTH: f32 = 300.;

/// What the card shows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CardOn {
    /// A new thread on the rail's anchor.
    Draft,
    /// Thread `id`.
    Thread(String),
}

/// Where the card opens: at a point in the page's pixels (a click, a pin, a selection), or beside the comments list,
/// for a thread opened from its row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum CardAt {
    Point(f32, f32),
    List,
}

/// What the Workspace hears: the card closed.
pub(crate) enum CardEvent {
    Close,
}

pub(crate) struct PageCommentCard {
    rail: Entity<PageCommentsRail>,
    on: CardOn,
    at: CardAt,
    field: Entity<TextareaState>,
    sending: bool,
    /// The rail's reads when the card took its thread: a thread missing from a later read is gone.
    since: u64,
    /// Why the last comment did not go.
    error: Option<String>,
    _field: Subscription,
    _rail: Subscription,
}

impl EventEmitter<CardEvent> for PageCommentCard {}

/// The field's hint for what the card shows.
fn placeholder(on: &CardOn) -> &'static str {
    match on {
        CardOn::Draft => "Add a comment…",
        CardOn::Thread(_) => "Reply…",
    }
}

impl PageCommentCard {
    pub(crate) fn new(
        rail: Entity<PageCommentsRail>,
        on: CardOn,
        at: CardAt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (field, subscription) = Self::new_field(&on, window, cx);
        let rail_reads = rail.read(cx).reads();
        // A thread deleted or gone from the page closes its card.
        let watch = cx.observe(&rail, |this: &mut Self, rail, cx| {
            if let CardOn::Thread(id) = &this.on {
                let rail = rail.read(cx);
                if rail.reads() > this.since && rail.thread(id).is_none() {
                    return cx.emit(CardEvent::Close);
                }
            }
            cx.notify();
        });
        Self {
            rail,
            on,
            at,
            field,
            sending: false,
            since: rail_reads,
            error: None,
            _field: subscription,
            _rail: watch,
        }
    }

    /// A field for `on`, with the keys: Enter sends, Shift-Enter starts a line.
    fn new_field(on: &CardOn, window: &mut Window, cx: &mut Context<Self>) -> (Entity<TextareaState>, Subscription) {
        let hint = placeholder(on);
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(hint)
                .submit_on_enter(true)
                .auto_grow(1, 6)
        });
        field.update(cx, |field, cx| field.focus(window, cx));
        let subscription = cx.subscribe_in(&field, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = event {
                this.send(window, cx);
            }
        });
        (field, subscription)
    }

    /// Where it opened.
    pub(crate) fn at(&self) -> CardAt {
        self.at
    }

    /// What it shows.
    pub(crate) fn on(&self) -> &CardOn {
        &self.on
    }

    /// Whether its field has the keys.
    #[cfg(test)]
    pub(crate) fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.field.focus_handle(cx).is_focused(window)
    }

    /// Close it: a new thread not sent drops its anchor, so the page drops the pin being placed.
    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        match &self.on {
            CardOn::Draft => self.rail.update(cx, |rail, cx| rail.clear_anchor(cx)),
            CardOn::Thread(_) => self.rail.update(cx, |rail, cx| rail.set_active(None, cx)),
        }
        cx.emit(CardEvent::Close);
    }

    /// Send what the field holds: a new thread on the anchor, or a reply in the thread shown.
    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sending {
            return;
        }
        let text = self.field.read(cx).value().to_string();
        let rail = self.rail.read(cx);
        let (thread, anchor) = match &self.on {
            CardOn::Draft => (None, rail.anchor()),
            CardOn::Thread(id) => (Some(id.as_str()), None),
        };
        let body = match rules::new_comment(&text, thread, anchor, rail.version()) {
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
        let request = rail.post(body);
        self.sending = true;
        self.error = None;
        cx.spawn_in(window, async move |this, cx| {
            let answer = request.await;
            // Fails only when the card closed meanwhile.
            this.update_in(cx, |this, window, cx| {
                this.sending = false;
                match answer {
                    Ok(answer) => this.sent(&answer, window, cx),
                    Err(error) => this.error = Some(rail::failure(&error, "Your comment was not sent.")),
                }
                this.rail.update(cx, |rail, cx| rail.reload(cx));
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Gateway took the comment (`answer` is it): a reply clears the field; a new thread shows in the card, or the card
    /// closes when Gateway named no id.
    fn sent(&mut self, answer: &serde_json::Value, window: &mut Window, cx: &mut Context<Self>) {
        if self.on != CardOn::Draft {
            return self.field.update(cx, |field, cx| field.set_value("", window, cx));
        }
        self.rail.update(cx, |rail, cx| rail.clear_anchor(cx));
        let Some(id) = answer["id"].as_str().filter(|id| anchors::thread_id(id)) else {
            return cx.emit(CardEvent::Close);
        };
        self.on = CardOn::Thread(id.to_string());
        self.since = self.rail.read(cx).reads();
        let (field, subscription) = Self::new_field(&self.on, window, cx);
        self.field = field;
        self._field = subscription;
        let id = id.to_string();
        self.rail.update(cx, |rail, cx| rail.set_active(Some(id), cx));
    }
}

impl Render for PageCommentCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::pages::palette(cx);
        let rail = self.rail.read(cx);
        let owner = rail.owner();
        let (head, thread) = match &self.on {
            CardOn::Draft => (
                rail.anchor().map_or_else(|| "New comment".to_string(), Anchor::label),
                None,
            ),
            CardOn::Thread(id) => {
                let thread = rail.thread(id).cloned();
                let place = match (rail.pin_number(id), thread.as_ref()) {
                    (Some(n), Some(thread)) => format!(
                        "{n} · {}",
                        thread.root.pin.as_ref().map(anchors::pin_place).unwrap_or_default()
                    ),
                    _ => "Comment".to_string(),
                };
                (place, thread)
            }
        };
        let asking = thread
            .as_ref()
            .is_some_and(|thread| rail.asking_thread(&thread.root.id));
        let open = thread.as_ref().is_none_or(Thread::open);
        v_flex()
            .id("page-comment-card")
            .debug_selector(|| "page-comment-card".into())
            .relative()
            .w(px(CARD_WIDTH))
            .p(px(12.))
            .gap(px(10.))
            .rounded(px(12.))
            .occlude()
            .floating_ground(12., palette.menu, true, &palette)
            .border_1()
            .border_color(palette.menu_ring())
            .shadow(palette.pop_drop())
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.close(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.close(cx);
                }
            }))
            .child(self.render_head(head, palette, cx))
            .children(
                thread
                    .as_ref()
                    .map(|thread| self.render_thread(thread, owner, palette, cx)),
            )
            .children(
                self.error
                    .clone()
                    .map(|error| ui::error_line(error, palette).into_any_element()),
            )
            .when(open, |card| {
                card.child(
                    div()
                        .debug_selector(|| "page-comment-card-field".into())
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(palette.border)
                        .child(Textarea::new(&self.field).appearance(false)),
                )
            })
            .child(self.render_actions(thread.as_ref(), owner, open, asking, palette, cx))
    }
}

impl PageCommentCard {
    fn render_head(&self, head: String, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap(px(6.))
            .children(
                matches!(self.on, CardOn::Draft)
                    .then(|| rail::pin_dot("+".into(), palette))
                    .filter(|_| matches!(self.rail.read(cx).anchor(), Some(Anchor::Pin { .. }))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_size(px(12.))
                    .text_color(palette.secondary)
                    .child(head),
            )
            .child(
                div()
                    .id("page-comment-card-close")
                    .debug_selector(|| "page-comment-card-close".into())
                    .size(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::tokens::radius::CONTROL))
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover))
                    .child(glyph(Lucide::X, palette.icon).size(px(13.)))
                    .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Close").build(window, cx))
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            )
    }

    /// The thread's comments, oldest first, each under its byline.
    fn render_thread(&self, thread: &Thread, owner: bool, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let comments = std::iter::once(&thread.root).chain(thread.replies.iter());
        v_flex()
            .id("page-comment-card-thread")
            .debug_selector(|| "page-comment-card-thread".into())
            .max_h(px(320.))
            .overflow_y_scroll()
            .gap(px(12.))
            .children(thread.root.quote.as_ref().map(|quote| {
                div()
                    .pl(px(8.))
                    .border_l_2()
                    .border_color(palette.status_waiting)
                    .text_size(px(12.))
                    .text_color(palette.secondary)
                    .line_clamp(3)
                    .child(quote.clone())
            }))
            .children(comments.map(|comment| self.render_comment(comment, owner, palette, cx)))
            .into_any_element()
    }

    fn render_comment(&self, comment: &Comment, owner: bool, palette: Palette, cx: &mut Context<Self>) -> Div {
        let name = rules::author(comment);
        let delete = rules::can_delete(comment, owner).then(|| {
            let id = comment.id.clone();
            div()
                .id(SharedString::from(format!("page-comment-card-delete-{id}")))
                .cursor_pointer()
                .child(glyph(Lucide::Trash, palette.icon).size(px(13.)))
                .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Delete").build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let id = id.clone();
                    this.rail.update(cx, |rail, cx| rail.delete(id, cx));
                }))
        });
        v_flex()
            .gap(px(4.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .text_size(px(12.5))
                    .child(rail::avatar(&name, palette))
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
                    .children(delete),
            )
            .child(
                div()
                    .pl(px(30.))
                    .text_size(px(13.))
                    .text_color(palette.foreground)
                    .child(comment.body.clone()),
            )
    }

    /// Resolve or Reopen and Ask Nexus on a thread; Cancel on a new one; then Comment or Reply.
    fn render_actions(
        &self,
        thread: Option<&Thread>,
        owner: bool,
        open: bool,
        asking: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut row = h_flex().gap(px(6.)).justify_end();
        if let Some(thread) = thread {
            let id = thread.root.id.clone();
            if rules::can_ask(thread, owner) {
                let ask_id = id.clone();
                row = row.child(
                    ui::ghost_button(
                        "page-comment-card-ask",
                        if asking { "Asking Nexus…" } else { "Ask Nexus" },
                        palette,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let id = ask_id.clone();
                        this.rail.update(cx, |rail, cx| rail.ask_thread(id, cx));
                    })),
                );
            }
            if rules::can_resolve(thread, owner) {
                row = row.child(
                    ui::ghost_button(
                        "page-comment-card-resolve",
                        if open { "Resolve" } else { "Reopen" },
                        palette,
                    )
                    .debug_selector(|| "page-comment-card-resolve".into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let id = id.clone();
                        this.rail.update(cx, |rail, cx| rail.resolve(id, open, cx));
                    })),
                );
            }
        } else {
            row = row.child(
                ui::ghost_button("page-comment-card-cancel", "Cancel", palette)
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            );
        }
        let label = match (&self.on, self.sending) {
            (_, true) => "Sending…",
            (CardOn::Draft, false) => "Comment",
            (CardOn::Thread(_), false) => "Reply",
        };
        row.when(open, |row| {
            row.child(
                ui::primary_button("page-comment-card-send", label, palette)
                    .debug_selector(|| "page-comment-card-send".into())
                    .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
            )
        })
    }
}
