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
            .min_h(px(36.))
            .flex_wrap()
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

    fn compose_tools(&self, pane: Pane, p: Palette, cx: &Context<Self>) -> Div {
        let editor = &self.pane(pane).editor;
        let mut tools = h_flex().gap(px(2.)).flex_none().child(
            action("toggle-formats", "Aa", p)
                .aria_label("Formatting")
                .aria_expanded(editor.formatting)
                .debug_selector(|| "board-format".into())
                .when(editor.formatting, |b| b.bg(p.selected).text_color(p.strong))
                .on_click(cx.listener(move |this, _, w, cx| {
                    let editor = &mut this.pane_mut(pane).editor;
                    editor.formatting = !editor.formatting;
                    editor.picker = None;
                    this.pane(pane).input.update(cx, |s, cx| s.focus(w, cx));
                    cx.notify();
                })),
        );
        let hint = if self.can_request_turn(pane) && editor.edit.is_none() {
            "Mention a teammate or Nexus"
        } else {
            "Mention a teammate"
        };
        for (help, icon, kind) in [("Emoji", Lucide::FaceSlightlySmiling, ':'), (hint, Lucide::AtSign, '@')] {
            tools = tools.child(
                tool(help, icon, help, p)
                    .when(editor.picker == Some(kind), |b| b.bg(p.selected))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.reacting = None;
                        let editor = &mut this.pane_mut(pane).editor;
                        editor.picker = (editor.picker != Some(kind)).then_some(kind);
                        editor.completing = false;
                        editor.reset_highlight();
                        this.pane(pane).input.update(cx, |s, cx| s.focus(w, cx));
                        cx.notify();
                    })),
            );
        }
        tools
    }

    fn attach_button(&self, pane: Pane, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        tool("attach", Lucide::Plus, "Attach a file", p)
            .rounded_full()
            .bg(p.control_fill(false))
            .debug_selector(|| "board-attach".into())
            .on_click(cx.listener(move |this, _, w, cx| this.attach(pane, w, cx)))
    }

    fn draft_label(&self, pane: Pane, width: f32, p: Palette, cx: &Context<Self>) -> Div {
        let edit = self.pane(pane).editor.edit.is_some();
        let destination = if edit {
            "Editing message".into()
        } else if pane == Pane::Thread {
            format!("Reply in thread  ·  {}", self.current_name())
        } else {
            self.placeholder(pane)
        };
        h_flex()
            .w_full()
            .min_w_0()
            .flex_none()
            .gap(px(8.))
            .px(px(12.))
            .pt(px(8.))
            .child(
                label(destination, p)
                    .text_color(p.text_2())
                    .min_w_0()
                    .font_weight(FontWeight::MEDIUM),
            )
            .child(div().flex_1())
            .when(self.pane(pane).has_draft(cx) && !edit, |d| {
                d.child(
                    label(
                        if width >= 580. {
                            "Shift + Enter for a new line"
                        } else {
                            "Draft"
                        },
                        p,
                    )
                    .flex_none(),
                )
            })
    }

    fn draft_files(&self, pane: Pane, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let editor = &self.pane(pane).editor;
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
                        if this.writing.is_none() && index < this.pane(pane).editor.draft.files.len() {
                            this.pane_mut(pane).editor.draft.files.remove(index);
                            this.reconcile_activity(cx);
                            cx.notify();
                        }
                    })),
            );
        }
        if editor.uploading {
            files = files.child(label("Uploading…", p).flex_none());
        }
        files
    }

    fn model_controls(&self, pane: Pane, width: f32, p: Palette, cx: &Context<Self>) -> Div {
        let choice = self.draft_choice(pane);
        let models = self.plan_models(cx);
        let model = models
            .iter()
            .find(|row| row.id == choice.model)
            .map(|row| row.name.as_str())
            .or(choice.model.as_deref())
            .unwrap_or("Default model");
        let effort = settings::levels(&models, &choice)
            .iter()
            .find(|(id, _)| Some(*id) == choice.effort.as_deref())
            .map(|(_, name)| *name)
            .or(choice.effort.as_deref())
            .unwrap_or("Default effort");
        let control = |kind: char, name: &str, category: &'static str, maximum: f32| {
            let active = self.pane(pane).editor.picker == Some(kind);
            let label = name.to_owned();
            crate::ui::buttons::focusable(h_flex().id(category), p)
                .aria_label(format!("Choose {category}, currently {label}"))
                .debug_selector(move || format!("board-{category}").into())
                .cursor_pointer()
                .min_w_0()
                .max_w(px(maximum))
                .h(px(26.))
                .px(px(6.))
                .gap(px(4.))
                .rounded(px(tokens::radius::CONTROL))
                .text_size(px(12.5))
                .text_color(p.text_2())
                .hover(move |s| s.bg(p.hover).text_color(p.strong))
                .when(active, |s| s.bg(p.selected).text_color(p.strong))
                .child(div().min_w_0().truncate().child(label))
                .child(glyph(Lucide::ChevronDown, p.icon).size(px(13.)).flex_none())
                .on_click(cx.listener(move |this, _, w, cx| {
                    if !this.has_model_controls(pane) {
                        return;
                    }
                    let field = this.pane_mut(pane);
                    field.editor.picker = (!active).then_some(kind);
                    field.editor.completing = false;
                    field.editor.reset_highlight();
                    field.input.update(cx, |input, cx| input.focus(w, cx));
                    cx.notify();
                }))
        };
        let space = (width - 72.).max(124.);
        h_flex()
            .min_w_0()
            .flex_none()
            .mx(px(6.))
            .mb(px(5.))
            .gap(px(2.))
            .child(control(settings::MODEL, model, "model", space * 0.55))
            .child(control(settings::EFFORT, effort, "effort", space * 0.45))
    }

    pub(super) fn composer(&self, pane: Pane, width: f32, compact: bool, p: Palette, cx: &Context<Self>) -> Div {
        let field = self.pane(pane);
        let editor = &field.editor;
        let inset = if width < 520. || compact { 12. } else { 24. };
        let editing = editor.edit.is_some();
        let blocked = self.destination.path.is_none() || (editing && self.writing.is_some());
        let composing =
            field.has_draft(cx) || editing || editor.uploading || editor.picker.is_some() || editor.formatting;
        let send = self.intent(pane, cx);
        let controls = self.has_model_controls(pane)
            && (send.shared()
                || editor.picker.is_some_and(settings::is_menu)
                || (pane == Pane::Thread
                    && !field.has_draft(cx)
                    && self
                        .destination
                        .root
                        .as_ref()
                        .is_some_and(|r| self.sessions.links.contains_key(r))));
        let idle = !controls && !composing && width >= 360.;
        let parked = !self.reading_destination();
        let mut panel = v_flex()
            .id(if pane == Pane::Thread {
                "thread-compose"
            } else {
                "channel-compose"
            })
            .relative()
            .mx(px(inset))
            .mt(px(7.))
            .mb(px(if compact { 9. } else { 18. }))
            .flex_none()
            .min_w_0()
            .rounded(px(tokens::radius::CARD))
            .border_1()
            .border_color(p.control_ring(composing && !parked))
            .bg(p.raised);
        if parked {
            let preview = field.input.read(cx).value().to_string();
            let preview = if preview.is_empty() {
                editor
                    .draft
                    .files
                    .first()
                    .map_or_else(|| self.placeholder(pane), |file| file.name.clone())
            } else {
                preview
            };
            return div().flex_none().child(
                panel
                    .when(composing, |s| s.child(self.draft_label(pane, width.min(500.), p, cx)))
                    .child(label(preview, p).text_size(px(14.)).mx(px(12.)).my(px(10.)).min_w_0()),
            );
        }
        let input = self
            .picker_keys(pane, cx)
            .px(px(5.))
            .py(px(4.))
            .min_h(px(38.))
            .min_w_0()
            .when(idle, |s| s.flex_1())
            .child(
                Textarea::new(&field.input)
                    .appearance(false)
                    .disabled(blocked)
                    .on_paste(self.paste_handler(pane, cx)),
            );
        let frame = div().flex_none().min_w_0();
        if idle {
            panel = panel.child(
                h_flex()
                    .px(px(8.))
                    .py(px(5.))
                    .gap(px(4.))
                    .min_w_0()
                    .child(self.attach_button(pane, p, cx))
                    .child(input)
                    .child(self.compose_tools(pane, p, cx))
                    .child(self.send_button(pane, send, false, p, cx)),
            );
        } else {
            panel = panel
                .children(editor.picker.map(|kind| self.picker(pane, kind, width, p, cx)))
                .when(editor.formatting, |s| s.child(self.formats(pane, p, cx)))
                .when(composing, |s| s.child(self.draft_label(pane, width, p, cx)))
                .child(input)
                .when(editor.uploading || !editor.draft.files.is_empty(), |s| {
                    s.child(self.draft_files(pane, p, cx))
                })
                .when(controls, |panel| panel.child(self.model_controls(pane, width, p, cx)))
                .children(self.session_notice(pane, send, p))
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .flex_none()
                        .px(px(8.))
                        .pb(px(8.))
                        .gap(px(4.))
                        .flex_wrap()
                        .when(!editing, |r| r.child(self.attach_button(pane, p, cx)))
                        .child(self.compose_tools(pane, p, cx))
                        .child(div().flex_1())
                        .when(editing, |r| {
                            r.child(
                                action("cancel-edit", "Cancel", p).on_click(cx.listener(move |this, _, w, cx| {
                                    if this.writing.is_none() {
                                        this.restore_draft(pane, w, cx);
                                    }
                                })),
                            )
                        })
                        .child(self.send_button(pane, send, width >= 310. || send.shared(), p, cx)),
                );
        }
        frame.child(panel.when_some(editor.problem.clone(), |s, error| {
            s.child(
                div()
                    .mx(px(12.))
                    .mb(px(6.))
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(p.destructive)
                    .child(error),
            )
        }))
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
