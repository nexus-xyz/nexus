use super::super::outbox::{Delivery, Outgoing};
use super::*;
use crate::ui::buttons::focusable;
use crate::ui::tooltip::Tip as _;
use chrono::Local;
use gpui_kit::component::text::{TextView, TextViewStyle};

/// A code sample is part of the post. Leave room at its right for Copy without a
/// separate language toolbar above it, and allow long lines to wrap with the post.
fn post_text(text: TextView, p: Palette) -> TextView {
    let block = StyleRefinement::default()
        .pl(px(14.))
        .pr(px(40.))
        .py(px(10.))
        .rounded(px(tokens::radius::CARD))
        .border_1()
        .border_color(p.control_ring(false))
        .bg(if p.dark { p.sidebar } else { p.background })
        .font_family(tokens::CODE_FONT)
        .text_size(px(12.5))
        .line_height(px(20.5));
    let mut table = StyleRefinement::default();
    table.overflow.x = Some(Overflow::Scroll);
    crate::ui::prose::prose_without_actions(text, p)
        .stream_fade(false)
        .style(TextViewStyle::default().code_block(block).table(table))
        .code_block_actions(move |block, _, _| {
            let code = block.code();
            div().relative().size(px(0.)).child(
                tool("copy-code", Lucide::Copy, "Copy code", p)
                    .absolute()
                    .top(px(-3.))
                    .right(px(-3.))
                    .on_click(move |_, _, cx| crate::ui::clipboard::write(code.to_string(), cx)),
            )
        })
}

#[derive(Clone, Copy)]
struct Space {
    width: f32,
    short: bool,
}

fn divider(text: String, new: bool, p: Palette) -> Div {
    let color = if new { p.strong } else { p.control_ring(false) };
    h_flex()
        .w_full()
        .flex_none()
        .pt(px(15.))
        .pb(px(8.))
        .gap(px(10.))
        .child(horizontal(p).bg(color))
        .child(label(text, p).when(new, |s| s.font_weight(FontWeight::MEDIUM).text_color(p.strong)))
        .child(horizontal(p).bg(color))
}

fn grouped(prev: &Message, next: &Message) -> bool {
    !prev.deleted
        && !next.deleted
        && prev.by.actor == next.by.actor
        && date_time(&next.created_at)
            .zip(date_time(&prev.created_at))
            .is_some_and(|(to, from)| {
                from.date_naive() == to.date_naive() && (0..300).contains(&(to - from).num_seconds())
            })
}

pub(super) fn reply_text(n: u64) -> String {
    match n {
        0 => "Reply".to_owned(),
        1 => "1 reply".to_owned(),
        _ => format!("{n} replies"),
    }
}

enum Row<'a> {
    Root(&'a ThreadSummary),
    Thread(&'a Message),
    Local(&'a Outgoing),
}

impl<'a> Row<'a> {
    fn message(&self) -> &'a Message {
        match self {
            Row::Root(root) => &root.message,
            Row::Thread(message) => message,
            Row::Local(post) => &post.message,
        }
    }
}

impl Channels {
    fn message_at(&self, pane: Pane, index: usize) -> Option<Row<'_>> {
        let (row, saved) = match pane {
            Pane::Channel => (self.roots.get(index).map(Row::Root), self.roots.len()),
            Pane::Thread => (self.thread.get(index).map(Row::Thread), self.thread.len()),
        };
        row.or_else(|| self.local_posts(pane).get(index - saved).map(Row::Local))
    }

    pub(super) fn messages(&self, thread: bool, width: f32, compact: bool, p: Palette, cx: &Context<Self>) -> Div {
        let space = Space { width, short: compact };
        if thread && self.condensed(compact) {
            let rows = v_flex().id("recent-replies").size_full().overflow_y_scroll().children(
                self.thread[self.thread.len() - 2..]
                    .iter()
                    .map(|m| self.message_row(Row::Thread(m), space, p, cx, false)),
            );
            return div().flex_1().min_h_0().w_full().overflow_hidden().child(rows);
        }
        let state = if thread { &self.replies } else { &self.timeline };
        let pane = if thread { Pane::Thread } else { Pane::Channel };
        let view = cx.weak_entity();
        let items = list(state.clone(), move |index, _, cx| {
            view.update(cx, |this, cx| {
                this.visible_images(pane, index, cx);
                let row = this.message_at(pane, index)?;
                let m = row.message();
                if thread && index == 0 && !this.origin_expanded {
                    // Keep the root at index zero for bookmarks, with the reference pinned above the list.
                    let mut top = v_flex().w_full().min_h(px(tokens::HAIRLINE));
                    if let Some(hit) = this.earlier_match() {
                        top = top
                            .child(label("Earlier search result", p).px(px(14.)).py(px(8.)))
                            .child(this.message_row(Row::Thread(hit), space, p, cx, false))
                            .child(divider("Latest replies".into(), false, p));
                    }
                    return Some(top.into_any_element());
                }
                let previous = index
                    .checked_sub(1)
                    .and_then(|i| this.message_at(pane, i))
                    .map(|r| r.message());
                let new = !thread && this.first_new.as_ref() == Some(&m.id);
                let today = date_time(&m.created_at).map(|dt| dt.date_naive());
                let yesterday = previous
                    .and_then(|prev| date_time(&prev.created_at))
                    .map(|dt| dt.date_naive());
                let line = if new {
                    Some(divider("New messages".into(), true, p))
                } else if thread && index < 2 {
                    None
                } else {
                    today
                        .filter(|_| today != yesterday)
                        .map(|d| divider(day(d, Local::now().date_naive()), false, p))
                };
                let compact = line.is_none()
                    && !matches!(row, Row::Local(_))
                    && !(thread && index == 1)
                    && this.conversations.matched.as_ref() != Some(&m.id)
                    && previous.is_some_and(|prev| grouped(prev, m))
                    && !this.requests_session(&m.text);
                let item = v_flex()
                    .w_full()
                    .when(thread && index == 0, |el| el.pt(px(8.)))
                    .children(line.map(|line| div().px(px(if width < 520. { 12. } else { 24. })).child(line)))
                    .child(this.message_row(row, space, p, cx, compact));
                Some(item.into_any_element())
            })
            .ok()
            .flatten()
            .unwrap_or_else(|| div().into_any_element())
        });
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(items.size_full())
    }

    fn open_reply(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.navigate(
            Destination {
                path: self.destination.path.clone(),
                root: Some(id.to_owned()),
            },
            w,
            cx,
        );
        self.focus_current(w, cx);
    }

    fn thread_summary(&self, root: &ThreadSummary, width: f32, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let id = root.message.id.clone();
        let label = reply_text(root.replies);
        let mut row = focusable(h_flex().id("thread-summary"), p)
            .aria_label(format!("Open thread, {label}"))
            .debug_selector(|| "board-open-thread".into())
            .rounded(px(tokens::radius::CONTROL))
            .cursor_pointer()
            .max_w_full()
            .h(px(26.))
            .pr(px(7.))
            .gap(px(7.))
            .mt(px(6.))
            .text_size(px(12.5))
            .text_color(p.strong)
            .hover(move |s| s.bg(p.hover))
            .on_click(cx.listener(move |this, _, w, cx| this.open_reply(&id, w, cx)));
        if let Some(last) = &root.last {
            let faces = std::iter::once(&root.message)
                .filter(|m| m.by.actor != last.by.actor)
                .chain(std::iter::once(last))
                .map(|m| (self.author_name(m), m.by.actor.as_str()));
            row = row.child(stack(faces, 21., p));
        }
        row = row.child(div().flex_none().font_weight(FontWeight::MEDIUM).child(label));
        if let Some(last) = &root.last
            && width > 365.
        {
            let time = short_date(&last.created_at);
            if !time.is_empty() {
                row = row.child(super::parts::label(time, p));
            }
        }
        row
    }

    fn show_reactions(&mut self, id: &str, cx: &mut Context<Self>) {
        self.channel_box.editor.picker = None;
        self.reply_box.editor.picker = None;
        self.reacting = (self.reacting.as_deref() != Some(id)).then(|| id.to_owned());
        cx.notify();
    }

    fn reaction_row(&self, m: &Message, p: Palette, cx: &Context<Self>) -> Div {
        let mut row = h_flex().flex_wrap().gap(px(6.)).mt(px(7.)).max_w_full();
        for (name, ids) in &m.reactions {
            if ids.is_empty() {
                continue;
            }
            let mine = self.session.as_ref().is_some_and(|s| ids.contains(&s.actor));
            let mark = emoji_mark(name);
            let message = m.clone();
            let emoji = name.clone();
            let tip = if mine {
                format!("Remove {mark}")
            } else {
                format!("React with {mark}")
            };
            let image =
                feed::emoji_image(&self.directory.emoji, name).map(|url| crate::ui::logo::logo(url.to_owned(), 16.));
            let chip = focusable(h_flex().id(SharedString::from(format!("react-{name}"))), p)
                .tip_icon(format!("{tip}, {}", ids.len()))
                .h(px(26.))
                .max_w_full()
                .px(px(9.))
                .gap(px(5.))
                .cursor_pointer()
                .rounded_full()
                .bg(p.control_fill(false))
                .text_size(px(13.))
                .border_1()
                .border_color(transparent_black())
                .when(mine, |r| {
                    r.border_color(p.strong).bg(canvas_color(p)).text_color(p.strong)
                })
                .hover(move |s| s.bg(p.selected))
                .when(image.is_none(), |r| r.child(div().truncate().child(mark.to_string())))
                .children(image)
                .child(
                    div()
                        .font_family(tokens::CODE_FONT)
                        .text_size(px(11.5))
                        .child(ids.len().to_string()),
                )
                .when(self.reading_destination(), |r| {
                    r.on_click(cx.listener(move |this, _, w, cx| this.react(&message, emoji.clone(), w, cx)))
                })
                .when(!self.reading_destination(), |r| r.cursor_default());
            row = row.child(chip);
        }
        if !self.reading_destination() {
            return row;
        }
        let id = m.id.clone();
        row.child(
            tool("more-reactions", Lucide::FaceSlightlySmiling, "Add reaction", p)
                .rounded_full()
                .size(px(26.))
                .bg(p.control_fill(false))
                .on_click(cx.listener(move |this, _, _, cx| this.show_reactions(&id, cx))),
        )
    }

    fn reaction_options(&self, m: &Message, p: Palette, cx: &Context<Self>) -> Div {
        let mut bar = h_flex()
            .flex_wrap()
            .max_w_full()
            .gap(px(2.))
            .absolute()
            .right(px(8.))
            .top_0()
            .p(px(3.))
            .occlude()
            .rounded(px(tokens::ROW_RADIUS))
            .bg(p.pop)
            .shadow(p.pop_shadow(p.pop_ring()));
        for name in ["+1", "eyes", "tada", "heart", "rocket", "white_check_mark"] {
            let msg = m.clone();
            let mark = emoji_mark(name);
            let mine = self.session.as_ref().is_some_and(|s| {
                m.reactions
                    .get(reaction_key(m, name))
                    .is_some_and(|ids| ids.contains(&s.actor))
            });
            bar = bar.child(
                action(format!("pick-{name}"), mark, p)
                    .aria_label(format!("Toggle {mark}"))
                    .text_size(px(14.5))
                    .when(mine, |r| r.bg(p.selected))
                    .on_click(cx.listener(move |this, _, w, cx| this.react(&msg, name.into(), w, cx))),
            );
        }
        bar.child(
            tool("cancel-reaction", Lucide::X, "Close reactions", p).on_click(cx.listener(|this, _, _, cx| {
                this.reacting = None;
                cx.notify()
            })),
        )
    }

    fn hover_tools(
        &self,
        m: &Message,
        root: bool,
        width: f32,
        p: Palette,
        cx: &Context<Self>,
        group: SharedString,
    ) -> Stateful<Div> {
        let mine = self.session.as_ref().is_some_and(|s| m.by.actor == s.actor);
        let id = m.id.clone();
        let mut bar = h_flex()
            .id("message-tools")
            .absolute()
            .top(px(-10.))
            .right(px(18.))
            .h(px(32.))
            .px(px(3.))
            .gap(px(1.))
            .bg(p.pop)
            .shadow(p.pop_shadow(p.pop_ring()))
            .rounded(px(tokens::ROW_RADIUS))
            .occlude()
            .opacity(0.)
            .in_focus(|s| s.opacity(1.))
            .group_hover(group, |s| s.opacity(1.))
            .child(
                tool("react", Lucide::FaceSlightlySmiling, "Add reaction", p)
                    .on_click(cx.listener(move |this, _, _, cx| this.show_reactions(&id, cx))),
            );
        if root {
            let id = m.id.clone();
            bar = bar.child(
                tool("reply", Lucide::Reply, "Reply in thread", p)
                    .when(width >= 480., |r| {
                        r.w_auto().gap(px(6.)).px(px(7.)).text_size(px(12.5)).child("Reply")
                    })
                    .debug_selector(|| "board-open-thread".into())
                    .on_click(cx.listener(move |this, _, w, cx| this.open_reply(&id, w, cx))),
            );
        }
        if !m.deleted {
            if !m.text.is_empty() {
                let body = self.readable(&m.text);
                if self.directory.room(&m.channel).is_none() && root {
                    let root_id = m.id.clone();
                    let from = format!("#{} · {}", self.directory.name(&m.channel), self.author_name(m));
                    let quote = body
                        .lines()
                        .map(|line| format!("> {line}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    bar = bar.child(rule(p)).child(
                        tool(
                            "start-session",
                            Lucide::Play,
                            if self.session_channel() {
                                "Ask Nexus in this thread"
                            } else {
                                "Start session with this message"
                            },
                            p,
                        )
                        .when(width > 615., |r| {
                            r.w_auto()
                                .gap(px(5.))
                                .px(px(7.))
                                .text_color(p.strong)
                                .text_size(px(12.5))
                                .child(if self.session_channel() {
                                    "Ask Nexus"
                                } else {
                                    "Start session"
                                })
                        })
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if this.session_channel() {
                                this.open_reply(&root_id, w, cx);
                                this.prepare_session_request(&root_id, w, cx);
                            } else {
                                this.leave(Leave::FromMessage(format!("{from}\n{quote}")), cx);
                            }
                        })),
                    );
                }
                bar = bar.child(
                    tool("copy-message", Lucide::Copy, "Copy message", p)
                        .on_click(move |_, _, cx| crate::ui::clipboard::write(body.clone(), cx)),
                );
            }
            if mine {
                let pane = if root { Pane::Channel } else { Pane::Thread };
                let edit = m.clone();
                let remove = m.clone();
                bar = bar
                    .child(rule(p))
                    .child(
                        tool("edit", Lucide::Pencil, "Edit message", p)
                            .on_click(cx.listener(move |this, _, w, cx| this.edit(pane, &edit, w, cx))),
                    )
                    .child(tool("delete", Lucide::Trash, "Delete message", p).on_click(cx.listener(
                        move |this, _, w, cx| {
                            if this.deleting.is_none() {
                                this.remove(&remove, w, cx)
                            }
                        },
                    )));
            }
        }
        bar
    }

    fn attachment_row(
        &self,
        file: &nexus_board_client::Attachment,
        space: Space,
        local: bool,
        p: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let busy = self.download.as_ref().is_some_and(|job| job.id == file.id);
        let name = download::save_name(&file.name).to_owned();
        let details = if busy {
            "Downloading…".to_owned()
        } else {
            crate::ui::format::file_size(file.size)
        };
        let preview = (!local).then(|| self.previews.get(&file.id)).flatten();
        let kind = media::kind(file);
        let playable = matches!(kind, Some(media::Kind::Video(_)));
        let hint = match kind {
            Some(media::Kind::Image(_)) => format!("View {name}"),
            Some(media::Kind::Video(_)) => format!("Play {name}"),
            None => format!("Download {name}"),
        };
        let row = v_flex()
            .id(SharedString::from(format!("file-{}", file.id)))
            .when(!local, |row| {
                let attachment = file.clone();
                focusable(row, p)
                    .aria_label(hint)
                    .debug_selector(move || {
                        if kind.is_some() {
                            "board-media-open".into()
                        } else {
                            "board-download".into()
                        }
                    })
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if kind.is_some() {
                            this.open_media(&attachment.id, window, cx);
                        } else {
                            this.download(attachment.clone(), cx);
                        }
                    }))
            })
            .mt(px(8.))
            .w_full()
            .max_w(px(460.))
            .overflow_hidden()
            .rounded(px(tokens::radius::CARD))
            .border_1()
            .border_color(p.control_ring(false))
            .when_some(preview.filter(|_| !space.short), |row, (image, w, h)| {
                let scale = ((space.width - 90.).clamp(64., 460.) / *w as f32)
                    .min(220. / *h as f32)
                    .min(1.);
                row.child(
                    h_flex()
                        .w_full()
                        .h(px((*h as f32 * scale).max(36.)))
                        .justify_center()
                        .bg(p.control_fill(false))
                        .debug_selector(|| "board-image-preview".into())
                        .child(
                            img(image.clone())
                                .w(px(*w as f32 * scale))
                                .max_w_full()
                                .h_full()
                                .object_fit(ObjectFit::Contain),
                        ),
                )
            });
        row.child(
            h_flex()
                .w_full()
                .min_w_0()
                .px(px(12.))
                .py(px(if space.short { 5. } else { 8. }))
                .gap(px(10.))
                .when_some(preview.filter(|_| space.short), |r, (image, _, _)| {
                    r.child(
                        div()
                            .size(px(36.))
                            .flex_none()
                            .debug_selector(|| "board-image-preview".into())
                            .child(img(image.clone()).size_full().object_fit(ObjectFit::Contain)),
                    )
                })
                .when(preview.is_none(), |r| {
                    if playable {
                        r.child(
                            h_flex()
                                .size(px(36.))
                                .flex_none()
                                .justify_center()
                                .rounded_full()
                                .bg(p.control_fill(false))
                                .debug_selector(|| "board-video-play".into())
                                .child(glyph(Lucide::Play, p.strong).size(px(18.))),
                        )
                    } else {
                        r.child(glyph(Lucide::FileText, p.icon).size(px(17.)))
                    }
                })
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(13.5))
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(name),
                        )
                        .child(label(details, p).font_family(tokens::CODE_FONT).text_size(px(11.))),
                )
                .when(!local, |row| {
                    if kind.is_none() {
                        return row.child(glyph(Lucide::Download, p.icon));
                    }
                    let file = file.clone();
                    row.child(
                        tool("save-file", Lucide::Download, "Download", p)
                            .debug_selector(|| "board-download".into())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.download(file.clone(), cx);
                            })),
                    )
                }),
        )
    }

    fn send_failed(&self, post: &Outgoing, reason: &'static str, p: Palette, cx: &Context<Self>) -> Div {
        let m = &post.message;
        let pane = if m.re.is_some() { Pane::Thread } else { Pane::Channel };
        let blocked = self.post_blocked(pane, post.plan);
        let retry = m.id.clone();
        let discard = m.id.clone();
        h_flex()
            .max_w_full()
            .flex_wrap()
            .child(
                label("Not sent", p)
                    .max_w_full()
                    .whitespace_normal()
                    .text_color(p.destructive),
            )
            .child(tool("delivery-info", Lucide::Info, reason, p))
            .child(
                action("retry-post", "Retry", p)
                    .debug_selector(|| "board-retry-post".into())
                    .text_color(p.strong)
                    .font_weight(FontWeight::MEDIUM)
                    .when_some(blocked, |b, reason| {
                        b.opacity(0.4).cursor_default().tip_disabled(reason)
                    })
                    .when(blocked.is_none(), |b| {
                        b.on_click(cx.listener(move |this, _, w, cx| this.retry_post(pane, &retry, w, cx)))
                    }),
            )
            .child(
                action("discard-post", "Discard", p)
                    .debug_selector(|| "board-discard-post".into())
                    .on_click(cx.listener(move |this, _, _, cx| this.discard_post(pane, &discard, cx))),
            )
    }

    fn message_row(&self, row: Row<'_>, space: Space, p: Palette, cx: &Context<Self>, compact: bool) -> Stateful<Div> {
        let width = space.width;
        let m = row.message();
        let root = matches!(row, Row::Root(_));
        let local = match row {
            Row::Local(post) => Some(post),
            _ => None,
        };
        // A member-supplied profile name alone never proves Nexus wrote this reply.
        let answer =
            m.re.as_ref()
                .and_then(|root| self.sessions.links.get(root))
                .filter(|link| m.by.profile.as_deref() == Some("nexus") && link.owns_reply(&m.id));
        let nexus_reply = answer.is_some();
        let working = answer.is_some_and(|link| link.working.contains(&m.id)) && m.edited_at.is_none();
        let name = self.author_label(m);
        let bot = is_bot(m);
        let selected = (root && self.destination.root.as_ref() == Some(&m.id))
            || (self.conversations.matched.as_ref() == Some(&m.id) && (!root || self.destination.root.is_none()));
        let group = SharedString::from(format!("{}-{}", if root { "root" } else { "reply" }, m.id));
        let face = if width < 345. { 25. } else { 32. };
        let sent = self.sent.as_ref().filter(|s| s.id == m.id && !m.deleted);
        let confirmation = |s: &crate::posting::Sent| {
            let text = label("Sent", p)
                .text_size(px(11.))
                .flex_none()
                .debug_selector(|| "board-sent".into());
            if s.fading {
                crate::motion::fade_out(text, "delivery-confirmed").into_any_element()
            } else {
                text.into_any_element()
            }
        };
        let head = h_flex()
            .items_center()
            .w_full()
            .min_w_0()
            .gap(px(8.))
            .h(px(20.))
            .child(
                div()
                    .truncate()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.strong)
                    .child(name.to_string()),
            )
            .when(bot && !nexus_reply, |h| {
                h.child(tag("bot", p)).when(width >= 510., |h| {
                    let owner =
                        m.by.principal
                            .strip_prefix("nexus:user:")
                            .and_then(|id| self.session.as_ref()?.handles.get(id));
                    h.when_some(owner, |h, owner| {
                        h.child(
                            tag(format!("agent of @{owner}"), p)
                                .bg(canvas_color(p))
                                .border_1()
                                .border_color(p.control_ring(false))
                                .max_w(relative(0.5))
                                .truncate(),
                        )
                    })
                })
            })
            .when(m.by.actor.starts_with("slack:user:"), |h| {
                h.children(crate::assets::connector("Slack").map(|(path, color)| {
                    svg()
                        .path(path)
                        .size(px(14.))
                        .flex_none()
                        .text_color(color.unwrap_or(p.muted))
                }))
            })
            .child(
                label(clock(&m.created_at), p)
                    .flex_none()
                    .font_family(tokens::CODE_FONT)
                    .text_size(px(11.)),
            )
            .when(m.edited_at.is_some() && !nexus_reply, |h| h.child(label("Edited", p)))
            .when(local.is_some_and(|post| post.delivery == Delivery::Sending), |h| {
                h.child(label("Sending…", p))
            })
            .when_some(sent, |h, s| h.child(confirmation(s)));
        let mut content = v_flex()
            .flex_1()
            .min_w_0()
            .items_start()
            .gap(px(1.))
            .when(!compact, |el| el.child(head));
        if m.deleted {
            content = content.child(label("Message deleted", p));
        } else {
            if !m.text.is_empty() {
                let text =
                    crate::external_link::message_markdown("body", self.markdown(&m.text, p).into()).selectable(true);
                content = content.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .max_w_full()
                        .text_size(px(15.))
                        .line_height(px(22.))
                        .child(post_text(text, p)),
                );
            }
            if let Some(link) = answer
                && link.cards.last().or(link.card.as_ref()) == Some(&m.id)
                && !link.pending
                && link.id.is_some()
                && self.reading_destination()
                && self.can_request_turn(Pane::Thread)
                && self.reply_box.editor.edit.is_none()
                && self.writing.is_none()
                && !self.turn_pending(Pane::Thread)
            {
                let root = link.root.clone();
                content = content.child(
                    action("answer-reply", "Reply to Nexus", p)
                        .debug_selector(|| "board-continue-session".into())
                        .mt(px(4.))
                        .on_click(cx.listener(move |this, _, w, cx| this.prepare_session_request(&root, w, cx))),
                );
            }
            content = content.children(
                m.attachments
                    .iter()
                    .map(|file| self.attachment_row(file, space, local.is_some(), p, cx)),
            );
            if self.reading_destination()
                && let Some(post) = local
                && let Delivery::Failed(reason) = post.delivery
            {
                content = content.child(self.send_failed(post, reason, p, cx));
            }
            if !m.reactions.is_empty() {
                content = content.child(self.reaction_row(m, p, cx));
            }
            if self.deleting.as_ref() == Some(&m.id) {
                let remove = m.clone();
                content = content.child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .mt(px(5.))
                        .child(label("Delete this message?", p))
                        .child(
                            action("cancel-delete", "Cancel", p).on_click(cx.listener(|this, _, _, cx| {
                                this.deleting = None;
                                cx.notify()
                            })),
                        )
                        .child(
                            action("confirm-delete", "Delete", p)
                                .text_color(p.destructive)
                                .on_click(cx.listener(move |this, _, w, cx| this.remove(&remove, w, cx))),
                        ),
                );
            }
        }
        if let Row::Root(root) = row
            && root.replies > 0
        {
            content = content.child(self.thread_summary(root, width, p, cx));
        }
        let row = h_flex()
            .id(group.clone())
            .group(group.clone())
            .relative()
            .when(selected, |r| {
                r.bg(p.selected)
                    .child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(p.strong))
                    .debug_selector(|| "board-selected-message".into())
            })
            .items_start()
            .w_full()
            .px(px(if width < 520. { 12. } else { 24. }))
            .py(px(if compact {
                2.
            } else if space.short {
                5.
            } else {
                8.
            }))
            .gap(px(if width < 420. { 8. } else { 12. }))
            .hover(move |s| s.bg(p.hover))
            .when(!compact && !nexus_reply, |r| {
                r.child(avatar(self.author_name(m), &m.by.actor, bot, face, p))
            })
            .when(!compact && nexus_reply, |r| {
                r.child(
                    h_flex()
                        .size(px(face))
                        .flex_none()
                        .justify_center()
                        .rounded(px(tokens::ROW_RADIUS))
                        .bg(p.primary)
                        .child(
                            crate::motion::breathing_mark("board-session-reply", face * 0.65, p.primary_foreground)
                                .breathing(working),
                        ),
                )
            })
            .when_some(sent.filter(|_| compact), |r, s| {
                r.child(div().w(px(face)).flex_none().child(confirmation(s)))
            })
            .when(compact && sent.is_none(), |r| {
                r.child(
                    label(clock(&m.created_at), p)
                        .w(px(face))
                        .flex_none()
                        .text_size(px(10.))
                        .opacity(0.)
                        .group_hover(group.clone(), |s| s.opacity(1.)),
                )
            })
            .child(content);
        if let Some(post) = local {
            return row.when(post.delivery == Delivery::Sending, |r| {
                r.opacity(0.65)
                    .tip_status("Sending…")
                    .debug_selector(|| "board-sending".into())
            });
        }
        row.when(!m.deleted && self.reading_destination(), |row| {
            if self.reacting.as_ref() == Some(&m.id) {
                row.child(self.reaction_options(m, p, cx))
            } else {
                row.child(self.hover_tools(m, root, width, p, cx, group))
            }
        })
    }
}
