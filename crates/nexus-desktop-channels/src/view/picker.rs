//! The mouse and keyboard pick from the same filtered list in the focused composer.
use super::*;
use crate::ui::glass::FloatingGround;
use gpui_kit::component::input::{Enter, Escape, IndentInline, InlineToken, MoveDown, MoveUp};
use std::collections::BTreeMap;

#[derive(Clone)]
struct Choice {
    label: String,
    actor: Option<String>,
    name: Option<String>,
}

impl Choice {
    fn plain(label: String) -> Self {
        Self {
            label,
            actor: None,
            name: None,
        }
    }
}

impl Channels {
    fn setting_rows(&self, pane: Pane, kind: char, cx: &App) -> Vec<Choice> {
        if !self.has_model_controls(pane) {
            return vec![];
        }
        let field = self.pane(pane);
        let text = field.input.read(cx).value();
        let filter = settings::command(&text)
            .filter(|(k, _)| *k == kind)
            .map(|(_, argument)| argument.to_lowercase())
            .unwrap_or_default();
        let chosen = self.draft_choice(pane);
        let models = self.plan_models(cx);
        let mut choices = Vec::new();
        let mut add = |value: &str, name: &str, selected: bool| {
            if value.to_lowercase().contains(&filter) || name.to_lowercase().contains(&filter) {
                choices.push(Choice {
                    label: value.to_owned(),
                    actor: None,
                    name: Some(if selected {
                        format!("{name}  ✓")
                    } else {
                        name.to_owned()
                    }),
                });
            }
        };
        match kind {
            '/' => {
                add("/model", "/model    Choose a model", false);
                add("/effort", "/effort    Set reasoning effort", false);
            }
            settings::MODEL => {
                for model in &models {
                    add(
                        model.id.as_deref().unwrap_or("default"),
                        &model.name,
                        model.id == chosen.model,
                    );
                }
            }
            settings::EFFORT => {
                add("default", "Default effort", chosen.effort.is_none());
                for &(level, label) in settings::levels(&models, &chosen) {
                    add(level, label, chosen.effort.as_deref() == Some(level));
                }
            }
            _ => {}
        }
        if !filter.is_empty() {
            choices.sort_by_key(|c| !c.label.eq_ignore_ascii_case(&filter));
        }
        choices
    }

    pub(crate) fn consume_command(&mut self, pane: Pane, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let field = self.pane(pane);
        if field.editor.edit.is_some() || !self.public_channel() {
            return false;
        }
        let text = field.input.read(cx).value();
        let Some((kind, argument)) = settings::command(&text) else {
            return false;
        };
        if !self.has_model_controls(pane) {
            if kind == '/' {
                return false;
            }
            self.pane_mut(pane).editor.problem = Some("Model controls aren’t available for this request.".into());
        } else {
            let rows = self.setting_rows(pane, kind, cx);
            if kind != '/'
                && !argument.is_empty()
                && let Some(row) = rows.iter().find(|row| row.label.eq_ignore_ascii_case(argument))
            {
                self.choose_setting(pane, kind, &row.label, w, cx);
                return true;
            }
            let field = self.pane_mut(pane);
            field.editor.picker = Some(kind);
            field.editor.reset_highlight();
            field.input.update(cx, |state, cx| state.focus(w, cx));
        }
        cx.notify();
        true
    }

    fn choices(&self, pane: Pane, picker: char, cx: &App) -> Vec<Choice> {
        if settings::is_menu(picker) {
            return self.setting_rows(pane, picker, cx);
        }
        if picker != '@' {
            return ["👍", "👀", "❤️", "🎉", "✅", "🙂", "🚀", "🔥", "👏", "😂"]
                .into_iter()
                .map(String::from)
                .chain(self.directory.emoji.keys().map(|s| format!(":{s}:")))
                .map(Choice::plain)
                .collect();
        }
        // De-duplicate by actor. Two teammates can have the same email local part.
        let mut people = BTreeMap::new();
        let room = self
            .destination
            .path
            .as_deref()
            .and_then(|path| self.directory.room(path));
        if let Some(s) = &self.session {
            for (id, handle) in &s.handles {
                if let Some(name) = s.people.get(id)
                    && room.is_none_or(|room| room.members.contains(id))
                {
                    people.insert(format!("nexus:user:{id}"), (handle, name));
                }
            }
        }
        for message in self.roots.iter().map(|r| &r.message).chain(self.thread.iter()) {
            if let Some(a) = &message.author
                && !a.handle.is_empty()
                && self.session.as_ref().is_none_or(|s| s.actor != message.by.actor)
            {
                people.entry(message.by.actor.clone()).or_insert((&a.handle, &a.name));
            }
        }
        let field = self.pane(pane);
        let input = field.input.read(cx);
        let cursor = input.selected_range().end;
        let value = input.value();
        let prefix = composer::mention_prefix(&value, cursor);
        // A caret move can leave a menu from the previous word on screen.
        if field.editor.completing && (prefix.is_none() || !input.selected_range().is_empty()) {
            return Vec::new();
        }
        let filter = prefix
            .map(|start| value[start..cursor].to_lowercase())
            .unwrap_or_default();
        let mut choices = Vec::new();
        for (id, (handle, name)) in people {
            let label = format!("@{handle}");
            if label.eq_ignore_ascii_case("@nexus") && (self.session_channel() || field.editor.edit.is_some()) {
                continue;
            }
            let query = filter.trim_start_matches('@');
            if !handle.is_empty()
                && (label.to_lowercase().starts_with(&filter)
                    || name
                        .split_whitespace()
                        .any(|word| word.to_lowercase().starts_with(query)))
            {
                let actor = (id.starts_with("nexus:user:") || id.starts_with("slack:user:")).then_some(id);
                let name = (!name.is_empty() && name != handle && !name.contains('@')).then(|| name.clone());
                choices.push(Choice { label, actor, name });
            }
        }
        choices.sort_by(|a, b| (&a.label, &a.name).cmp(&(&b.label, &b.name)));
        if self.can_request_turn(pane) && field.editor.edit.is_none() && "@nexus".starts_with(&filter) {
            // An unqualified @ should select a person first.
            let assistant = Choice::plain("@nexus".into());
            // Keep the session option visible alongside the first three teammates.
            choices.insert(if filter.len() > 1 { 0 } else { choices.len().min(3) }, assistant);
        }
        choices
    }

    fn pick(&mut self, pane: Pane, choice: &Choice, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(kind) = self.pane(pane).editor.picker.filter(|&k| settings::is_menu(k)) {
            self.choose_setting(pane, kind, &choice.label, w, cx);
            return;
        }
        let field = self.pane_mut(pane);
        let mention = field.editor.picker == Some('@');
        field.input.update(cx, |input, cx| {
            let mut range = input.selected_range();
            let value = input.value();
            if mention
                && range.is_empty()
                && let Some(start) = composer::mention_prefix(&value, range.end)
            {
                range.start = start;
            }
            let space = value[range.end..].chars().next().filter(|c| c.is_whitespace());
            let end = range.start + choice.label.len();
            if let Some(actor) = &choice.actor {
                let token = InlineToken::new(actor.clone(), choice.label.clone());
                if let Err(err) = input.replace_range_with_token(range, token, w, cx) {
                    log::warn!("Could not insert Board mention: {err}");
                    return;
                }
                input.set_selected_range(end..end, cx);
            } else {
                input.set_selected_range(range, cx);
                input.replace(choice.label.clone(), w, cx);
            }
            if space.is_none() {
                input.replace(" ".to_owned(), w, cx);
            }
            let caret = end + space.map_or(1, char::len_utf8);
            input.set_selected_range(caret..caret, cx);
            input.focus(w, cx);
        });
        field.editor.picker = None;
        field.editor.completing = false;
        cx.notify();
    }

    fn move_highlight(&mut self, pane: Pane, down: bool, cx: &mut Context<Self>) {
        let Some(kind) = self
            .pane(pane)
            .editor
            .picker
            .filter(|&k| k == '@' || settings::is_menu(k))
        else {
            return;
        };
        let n = self.choices(pane, kind, cx).len();
        if n == 0 {
            return;
        }
        let editor = &mut self.pane_mut(pane).editor;
        editor.highlighted = (editor.highlighted + if down { 1 } else { n - 1 }) % n;
        editor
            .scroll
            .scroll_to_item(editor.highlighted, ScrollStrategy::Nearest);
        cx.stop_propagation();
        cx.notify();
    }

    fn accept_mention(&mut self, pane: Pane, w: &mut Window, cx: &mut Context<Self>) {
        let editor = &self.pane(pane).editor;
        if let Some(kind) = editor.picker.filter(|&k| k == '@' || settings::is_menu(k)) {
            let choices = self.choices(pane, kind, cx);
            if let Some(choice) = choices.get(editor.highlighted.min(choices.len().saturating_sub(1))) {
                self.pick(pane, choice, w, cx);
                cx.stop_propagation();
            }
        }
    }

    pub(super) fn picker_keys(&self, pane: Pane, cx: &Context<Self>) -> Div {
        div()
            .capture_action(cx.listener(move |this, _: &MoveUp, _, cx| this.move_highlight(pane, false, cx)))
            .capture_action(cx.listener(move |this, _: &MoveDown, _, cx| this.move_highlight(pane, true, cx)))
            .capture_action(cx.listener(move |this, key: &Enter, w, cx| {
                if !key.shift && !key.secondary {
                    this.accept_mention(pane, w, cx);
                }
            }))
            .capture_action(cx.listener(move |this, _: &IndentInline, w, cx| this.accept_mention(pane, w, cx)))
            .capture_action(cx.listener(move |this, _: &Escape, _, cx| {
                let editor = &mut this.pane_mut(pane).editor;
                if editor.picker.take().is_some() {
                    editor.completing = false;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
    }

    pub(super) fn picker(&self, pane: Pane, picker: char, width: f32, p: Palette, cx: &Context<Self>) -> Div {
        let choices = self.choices(pane, picker, cx);
        let editor = &self.pane(pane).editor;
        let highlighted = editor.highlighted.min(choices.len().saturating_sub(1));
        let columns = if picker != ':' || !self.directory.emoji.is_empty() {
            1
        } else {
            ((width - 60.) / 38.).floor().clamp(1., 10.) as usize
        };
        let n = choices.len().div_ceil(columns);
        let row_height = if picker != ':' { 40. } else { 32. };
        let view = cx.weak_entity();
        let list = uniform_list("board-picker", n, move |range, _, cx| {
            view.update(cx, |this, cx| {
                range
                    .map(|i| {
                        let mut row = h_flex().w_full().h(px(row_height)).gap(px(2.));
                        for (j, choice) in choices.iter().skip(i * columns).take(columns).enumerate() {
                            let choice = choice.clone();
                            let label = choice.label.clone();
                            let person = choice.name.clone();
                            let nexus = label == "@nexus" && this.can_request_turn(pane);
                            let caption = if nexus {
                                "@Nexus".to_owned()
                            } else {
                                person.clone().unwrap_or_else(|| label.clone())
                            };
                            let image = feed::emoji_image(&this.directory.emoji, label.trim_matches(':'))
                                .map(|url| crate::ui::logo::logo(url.to_owned(), 16.));
                            row = row.child(
                                crate::ui::buttons::focusable(h_flex().id(format!("pick-{i}-{j}")), p)
                                    .aria_label(caption.clone())
                                    .cursor_pointer()
                                    .rounded(px(tokens::radius::CONTROL))
                                    .gap(px(8.))
                                    .px(px(8.))
                                    .h(px(row_height - 2.))
                                    .hover(move |row| row.bg(p.hover))
                                    .debug_selector(move || format!("board-pick-{picker}-{i}-{j}").into())
                                    .when(picker != ':' && highlighted == i, |a| a.bg(p.selected))
                                    .when(nexus, |button| {
                                        button.debug_selector(|| "board-pick-nexus".into()).child(
                                            h_flex().size(px(24.)).justify_center().flex_none().child(
                                                crate::motion::breathing_mark("picker-nexus", 16., p.strong)
                                                    .breathing(false),
                                            ),
                                        )
                                    })
                                    .when_some(choice.actor.as_deref(), |b, actor| {
                                        b.child(avatar(&caption, actor, false, 24., p))
                                    })
                                    .children(image)
                                    .child(div().min_w_0().truncate().text_color(p.strong).child(caption))
                                    .when(
                                        person.is_some()
                                            && choice.name.as_ref() != Some(&label)
                                            && !settings::is_menu(picker),
                                        |button| button.child(super::parts::label(label.clone(), p).min_w_0()),
                                    )
                                    .when(nexus, |button| {
                                        let continuing = pane == Pane::Thread
                                            && this
                                                .destination
                                                .root
                                                .as_ref()
                                                .is_some_and(|r| this.sessions.links.contains_key(r));
                                        let note = if this.sessions.target.sample {
                                            "Local sample on send"
                                        } else if continuing {
                                            "Continues the session on send"
                                        } else {
                                            "Starts a session on your plan"
                                        };
                                        button.child(super::parts::label(note, p).min_w_0())
                                    })
                                    .when(columns == 1, |a| a.flex_1().min_w_0().text_size(px(13.5)))
                                    .when(columns > 1, |a| a.text_size(px(16.)).w(px(36.)).justify_center())
                                    .on_click(cx.listener(move |this, _, w, cx| this.pick(pane, &choice, w, cx))),
                            );
                        }
                        row
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
        })
        .track_scroll(&editor.scroll);
        div()
            .absolute()
            .bottom(relative(1.))
            .left_0()
            .mb(px(6.))
            .occlude()
            .w_full()
            .max_w(px(if picker != ':' { 380. } else { 404. }))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(tokens::ROW_RADIUS))
            .floating_ground(tokens::ROW_RADIUS, p.pop, false, &p)
            .shadow(p.pop_shadow(p.pop_ring()))
            .when(n == 0, |d| {
                d.child(label(
                    if settings::is_menu(picker) {
                        "No matching option"
                    } else {
                        "No matching teammates"
                    },
                    p,
                ))
            })
            .when(n != 0, |d| {
                d.child(div().h(px(row_height * n.min(4) as f32)).child(list.size_full()))
            })
            .when(n != 0 && picker != ':', |d| {
                d.child(
                    label("↑↓ to choose · Enter to select · Esc to close", p)
                        .px(px(8.))
                        .py(px(4.)),
                )
            })
    }
}
