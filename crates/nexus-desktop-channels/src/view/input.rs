use super::*;
use gpui_kit::component::input::Textarea;

#[derive(Clone, Copy)]
enum Format {
    Wrap(&'static str),
    List,
    Link,
}

impl Format {
    /// The selection uses byte offsets, just like TextareaState. With no selection the caret
    /// goes between the two marks. A link leaves the URL selected for the next paste.
    fn apply(self, text: &str) -> (String, std::ops::Range<usize>) {
        match self {
            Self::Wrap(mark) => {
                if let Some(inner) = text.strip_prefix(mark).and_then(|s| s.strip_suffix(mark)) {
                    return (inner.into(), 0..inner.len());
                }
                let end = mark.len() + text.len();
                let selection = if text.is_empty() { end..end } else { 0..end + mark.len() };
                (format!("{mark}{text}{mark}"), selection)
            }
            Self::List => {
                let undo = text.lines().all(|line| line.starts_with("- ")) && !text.is_empty();
                let output = text
                    .split('\n')
                    .map(|line| {
                        if undo {
                            line.strip_prefix("- ").unwrap_or(line).to_owned()
                        } else {
                            format!("- {line}")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let end = output.len();
                (output, if text.is_empty() { end..end } else { 0..end })
            }
            Self::Link => {
                let title = if text.is_empty() { "link" } else { text };
                let start = title.len() + 3;
                (format!("[{title}](https://)"), start..start + 8)
            }
        }
    }
}

impl Channels {
    fn formats(&self, pane: Pane, p: Palette, cx: &Context<Self>) -> Div {
        let mut bar = h_flex()
            .h(px(36.))
            .px(px(8.))
            .gap(px(2.))
            .w_full()
            .flex_none()
            .rounded_t(px(tokens::radius::CARD - 1.))
            .bg(p.control_fill(false))
            .border_b_1()
            .border_color(p.control_ring(false));
        let formats = [
            ("Bold", Lucide::Bold, Format::Wrap("**")),
            ("Italic", Lucide::Italic, Format::Wrap("_")),
            ("Strikethrough", Lucide::Strikethrough, Format::Wrap("~~")),
            ("Link", Lucide::Link, Format::Link),
            ("Bulleted list", Lucide::List, Format::List),
            ("Inline code", Lucide::Code, Format::Wrap("`")),
        ];
        for (title, icon, format) in formats {
            if title == "Link" {
                bar = bar.child(rule(p).mx(px(3.)))
            }
            bar = bar.child(tool(title, icon, title, p).on_click(cx.listener(move |this, _, w, cx| {
                if this.writing.is_some() {
                    return;
                }
                this.pane(pane).input.update(cx, |input, cx| {
                    let start = input.selected_range().start;
                    let (new, sel) = format.apply(&input.selected_value());
                    input.replace(new, w, cx);
                    input.set_selected_range(start + sel.start..start + sel.end, cx);
                    input.focus(w, cx)
                });
            })));
        }
        bar
    }

    fn send_bar(&self, pane: Pane, width: f32, p: Palette, cx: &Context<Self>) -> Div {
        let editing = self.pane(pane).editor.edit.is_some();
        let mentioned = !editing && sessions::tagged(&self.pane(pane).input.read(cx).value());
        let tagged = mentioned && self.can_request_turn(pane);
        let busy = self.destination.path.is_none() || self.post_blocked(pane, tagged).is_some();
        let enabled = !busy && self.pane(pane).has_draft(cx);
        let send = if busy {
            "Working…"
        } else if editing {
            "Save changes"
        } else if tagged {
            "Send and ask Nexus in this thread"
        } else if pane == Pane::Thread {
            "Reply"
        } else {
            "Send"
        };
        let mut bar = h_flex()
            .flex_none()
            .w_full()
            .px(px(8.))
            .pb(px(8.))
            .gap(px(4.))
            .when(!editing, |r| {
                r.child(
                    tool("attach", Lucide::Plus, "Attach a file", p)
                        .rounded_full()
                        .bg(p.control_fill(false))
                        .size(px(30.))
                        .debug_selector(|| "board-attach".into())
                        .on_click(cx.listener(move |this, _, w, cx| this.attach(pane, w, cx))),
                )
            });
        for (hint, icon, kind) in [
            ("Emoji", Lucide::FaceSlightlySmiling, ':'),
            ("Mention a teammate or Nexus", Lucide::AtSign, '@'),
        ] {
            bar = bar.child(
                tool(hint, icon, hint, p)
                    .when(self.pane(pane).editor.picker == Some(kind), |button| {
                        button.bg(p.selected)
                    })
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if this.writing.is_some() {
                            return;
                        }
                        this.reacting = None;
                        let editor = &mut this.pane_mut(pane).editor;
                        editor.picker = (editor.picker != Some(kind)).then_some(kind);
                        editor.completing = false;
                        editor.reset_highlight();
                        this.pane(pane).input.update(cx, |state, cx| state.focus(w, cx));
                        cx.notify();
                    })),
            );
        }
        bar = bar.child(div().flex_1());
        if editing {
            bar = bar.child(
                action("cancel-edit", "Cancel", p).on_click(cx.listener(move |this, _, w, cx| {
                    if this.writing.is_none() {
                        this.restore_draft(pane, w, cx)
                    }
                })),
            );
        } else if tagged {
            let running = pane == Pane::Thread
                && self
                    .destination
                    .root
                    .as_ref()
                    .is_some_and(|id| self.sessions.links.contains_key(id));
            let hint = match (self.sessions.target.sample, running) {
                (true, false) => "Start local sample",
                (true, true) => "Continue sample",
                (_, true) => "Continue session",
                _ if width >= 475. => "Start cloud session · Workspace credits",
                _ => "Use workspace credits",
            };
            bar = bar.child(label(hint, p).min_w_0().mr(px(6.)).text_size(px(11.5)));
        } else if mentioned {
            let hint = if self.session_channel() {
                "Only the starter can ask"
            } else {
                "Message only"
            };
            bar = bar.child(label(hint, p).min_w_0().mr(px(6.)).text_size(px(11.5)));
        } else if width >= 490. && self.pane(pane).editor.picker != Some('@') {
            bar = bar.child(
                label("Enter to send · Shift+Enter for a new line", p)
                    .text_size(px(11.5))
                    .mr(px(8.)),
            );
        }
        bar.child(
            crate::ui::buttons::focusable_filled(h_flex().id("send"), p)
                .aria_label(send)
                .debug_selector(move || {
                    if pane == Pane::Thread {
                        "board-send-reply".into()
                    } else {
                        "board-send".into()
                    }
                })
                .w(px(36.))
                .h(px(30.))
                .flex_none()
                .justify_center()
                .rounded(px(tokens::radius::CONTROL))
                .bg(p.primary)
                .when(enabled, |b| b.cursor_pointer().hover(|s| s.opacity(0.85)))
                .when(!enabled, |s| s.cursor_default())
                .child(
                    glyph(
                        if editing { Lucide::Check } else { Lucide::ArrowRight },
                        p.primary_foreground,
                    )
                    .size(px(17.)),
                )
                .on_click(cx.listener(move |this, _, w, cx| this.send(pane, w, cx))),
        )
    }

    pub(super) fn composer(&self, pane: Pane, width: f32, compact: bool, p: Palette, cx: &Context<Self>) -> Div {
        let busy = self.destination.path.is_none() || (self.writing.is_some() && self.pane(pane).editor.edit.is_some());
        let inset = if width < 520. || compact { 12. } else { 24. };
        let panel = v_flex()
            .id(if pane == Pane::Thread {
                "thread-compose"
            } else {
                "channel-compose"
            })
            .relative()
            .mx(px(inset))
            .mt(px(7.))
            .mb(px(if compact { 9. } else { 20. }))
            .flex_none()
            .min_w_0()
            .rounded(px(tokens::radius::CARD))
            .border_1()
            .border_color(p.strong.opacity(if p.dark { 0.25 } else { 0.23 }))
            .bg(p.raised)
            .when(width >= 278., |s| s.child(self.formats(pane, p, cx)))
            .children(
                self.pane(pane)
                    .editor
                    .picker
                    .map(|picker| self.picker(pane, picker, width, p, cx)),
            )
            .when(self.pane(pane).editor.edit.is_some(), |s| {
                s.child(label("Editing message", p).mx(px(12.)).mt(px(5.)))
            })
            .child(
                self.picker_keys(pane, cx).px(px(5.)).py(px(4.)).min_h(px(38.)).child(
                    Textarea::new(&self.pane(pane).input)
                        .appearance(false)
                        .disabled(busy)
                        .on_paste(self.paste_handler(pane, cx)),
                ),
            )
            .children(
                self.pane(pane)
                    .editor
                    .problem
                    .clone()
                    .map(|s| div().mx(px(12.)).text_size(px(12.)).text_color(p.destructive).child(s)),
            );
        let mut panel = panel;
        let editor = &self.pane(pane).editor;
        if editor.uploading || !editor.draft.files.is_empty() {
            let mut files = h_flex()
                .id("attached-files")
                .overflow_x_scroll()
                .px(px(8.))
                .pb(px(6.))
                .gap(px(5.))
                .flex_none();
            for (index, file) in editor.draft.files.iter().enumerate() {
                files = files.child(
                    action(format!("remove-file-{index}"), format!("{}  ×", file.name), p)
                        .aria_label(format!("Remove {}", file.name))
                        .bg(p.hover)
                        .max_w(px(200.))
                        .truncate()
                        .flex_none()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.writing.is_none() && index < this.pane_mut(pane).editor.draft.files.len() {
                                this.pane_mut(pane).editor.draft.files.remove(index);
                                cx.notify();
                            }
                        })),
                );
            }
            if editor.uploading {
                files = files.child(label("Uploading…", p).flex_none());
            }
            panel = panel.child(files);
        }
        div().flex_none().child(panel.child(self.send_bar(pane, width, p, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::Format;

    #[test]
    fn formats_utf8_selections_and_starts_inside_empty_delimiters() {
        let bold = Format::Wrap("**");
        assert_eq!(bold.apply(""), ("****".into(), 2..2));
        let (text, range) = bold.apply("ação");
        assert_eq!(&text[range], "**ação**");
        assert_eq!(bold.apply(&text).0, "ação");
        let (text, range) = Format::Link.apply("日本語");
        assert_eq!(&text[range], "https://");
        assert_eq!(Format::List.apply("first\nsecond").0, "- first\n- second");
    }
}
