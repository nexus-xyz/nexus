use super::*;
use gpui_kit::component::input::InputContent;
use nexus_board_client::Attachment;
use platform::Picked;

pub(super) const MAX_FILES: usize = 10;

pub(super) struct Draft {
    content: InputContent,
    pub files: Vec<Attachment>,
    pub choice: Option<nexus_board_client::ThreadChoice>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            content: InputContent::new(""),
            files: Vec::new(),
            choice: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Editor {
    pub completing: bool,
    pub draft: Draft,
    pub edit: Option<(String, u64)>,
    pub picker: Option<char>,
    pub formatting: bool,
    pub highlighted: usize,
    pub scroll: UniformListScrollHandle,
    pub uploading: bool,
    uploads: std::collections::VecDeque<Picked>,
    pub problem: Option<String>,
}

impl Editor {
    pub fn reset_highlight(&mut self) {
        self.highlighted = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Nearest);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pane {
    Channel,
    Thread,
}

pub(super) struct Composer {
    pub input: Entity<TextareaState>,
    pub editor: Editor,
    _typing: Subscription,
}

/// A mention being typed at the caret. Leave addresses, source code, quoted material
/// and completed handles alone. Ranges are UTF-8 byte offsets, like TextareaState.
pub(super) fn mention_prefix(value: &str, end: usize) -> Option<usize> {
    let left = value.get(..end)?;
    let start = left.rfind('@')?;
    let word = &left[start + 1..];
    if word.len() > 48
        || !word.chars().all(|c| c.is_alphanumeric() || "._-".contains(c))
        || (start > 0 && !left[..start].ends_with(char::is_whitespace))
    {
        return None;
    }
    let line = left.rsplit('\n').next().unwrap_or_default();
    if line.trim_start().starts_with('>')
        || line.starts_with("    ")
        || line.starts_with('\t')
        || left.matches("```").count() % 2 == 1
        || left.matches("~~~").count() % 2 == 1
        || line.matches('`').count() % 2 == 1
    {
        return None;
    }
    Some(start)
}

impl Composer {
    pub(super) fn new(pane: Pane, window: &mut Window, cx: &mut Context<Channels>) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 4)
                .submit_on_enter(true)
                .placeholder("Write a message")
        });
        let typing = cx.subscribe_in(
            &input,
            window,
            move |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { shift: false, .. } => this.send(pane, window, cx),
                InputEvent::Change => {
                    let input = input.read(cx);
                    let range = input.selected_range();
                    let prefix = range.is_empty()
                        && mention_prefix(&input.value(), range.end).is_some()
                        && !input.tokens().iter().any(|span| span.range().end == range.end);
                    let command = this
                        .has_model_controls(pane)
                        .then(|| settings::command(&input.value()).map(|(kind, _)| kind))
                        .flatten();
                    let editor = &mut this.pane_mut(pane).editor;
                    if let Some(kind) = command {
                        editor.picker = Some(kind);
                        editor.problem = None;
                        editor.completing = false;
                        editor.reset_highlight();
                    } else if editor.picker.is_some_and(settings::is_menu) {
                        editor.picker = None;
                    } else if prefix && editor.picker != Some(':') {
                        editor.picker = Some('@');
                        editor.completing = true;
                        editor.reset_highlight();
                    } else if editor.completing {
                        if editor.picker == Some('@') {
                            editor.picker = None;
                        }
                        editor.completing = false;
                    }
                    if pane == Pane::Thread
                        && this.conversations.mode == Some(crate::conversations::Mode::Threads)
                        && this.draft_at(&this.destination, cx) != this.activity.active_draft
                    {
                        this.reconcile_activity(cx);
                    }
                    cx.notify();
                }
                _ => {}
            },
        );
        Self {
            input,
            editor: Editor::default(),
            _typing: typing,
        }
    }

    pub fn has_draft(&self, cx: &App) -> bool {
        !self.editor.draft.files.is_empty() || !self.input.read(cx).value().trim().is_empty()
    }
}

enum Action {
    Edit(String, u64, String),
    Delete(String, u64),
    React(String, String, bool),
    Upload(Picked),
}

enum Written {
    Uploaded(Attachment),
    Updated,
}

async fn upload(board: &Board, picked: Picked) -> Result<Attachment, String> {
    let (name, data) = picked.read().await?;
    if data.len() as u64 > nexus_board_client::MAX_ATTACHMENT_BYTES {
        return Err("Files can be up to 4 MB.".into());
    }
    let mime = nexus_desktop_ui::message_file::image_type(&name)
        .or_else(|| media::video_type(&name).map(VideoFormat::mime))
        .or_else(|| nexus_desktop_ui::message_file::data_file_type(&name))
        .unwrap_or("application/octet-stream");
    board.upload(&name, mime, data).await.map_err(|e| e.to_string())
}

async fn run(board: Board, action: Action) -> Result<Written, String> {
    let result = match action {
        Action::Edit(id, revision, text) => board.edit(&id, &text, Some(revision)).await,
        Action::Delete(id, revision) => board.delete(&id, Some(revision)).await,
        Action::React(id, emoji, true) => board.unreact(&id, &emoji).await,
        Action::React(id, emoji, false) => board.react(&id, &emoji).await,
        Action::Upload(file) => return upload(&board, file).await.map(Written::Uploaded),
    };
    result.map(|_| Written::Updated).map_err(|e| e.to_string())
}

impl Channels {
    pub(super) fn pane(&self, pane: Pane) -> &Composer {
        match pane {
            Pane::Channel => &self.channel_box,
            Pane::Thread => &self.reply_box,
        }
    }

    pub(super) fn pane_mut(&mut self, pane: Pane) -> &mut Composer {
        match pane {
            Pane::Channel => &mut self.channel_box,
            Pane::Thread => &mut self.reply_box,
        }
    }

    pub(super) fn active_pane(&self) -> Pane {
        if self.destination.root.is_some() {
            Pane::Thread
        } else {
            Pane::Channel
        }
    }

    pub(super) fn focus_current(&self, w: &mut Window, cx: &mut Context<Self>) {
        self.pane(self.active_pane()).input.update(cx, |s, cx| s.focus(w, cx));
    }

    pub(super) fn target(&self, pane: Pane) -> Destination {
        Destination {
            path: self.destination.path.clone(),
            root: if pane == Pane::Thread {
                self.destination.root.clone()
            } else {
                None
            },
        }
    }

    pub(super) fn save_draft(&mut self, pane: Pane, cx: &App) {
        let field = self.pane_mut(pane);
        if field.editor.edit.is_none() {
            let mut draft = std::mem::take(&mut field.editor.draft);
            draft.content = field.input.read(cx).content();
            if !draft.content.text().trim().is_empty() || !draft.files.is_empty() || draft.choice.is_some() {
                self.drafts.insert(self.target(pane), draft);
            }
        }
    }

    pub(super) fn restore_draft(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        // A hidden thread has no destination. It must never consume a stashed channel draft.
        let draft = if pane == Pane::Thread && self.destination.root.is_none() {
            Draft::default()
        } else {
            self.drafts.remove(&self.target(pane)).unwrap_or_default()
        };
        let placeholder = self.placeholder(pane);
        let field = self.pane_mut(pane);
        field.input.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
            state.set_value(draft.content.clone(), window, cx);
        });
        field.editor = Editor {
            draft,
            ..Default::default()
        };
        cx.notify()
    }

    pub(super) fn edit(&mut self, pane: Pane, message: &Message, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing.is_some() {
            return;
        }
        self.save_draft(pane, cx);
        let text = self.editable(&message.text);
        let field = self.pane_mut(pane);
        field.editor = Editor {
            edit: Some((message.id.clone(), message.revision)),
            ..Default::default()
        };
        field.input.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.focus(window, cx)
        });
        cx.notify()
    }

    pub(super) fn can_send(&self, pane: Pane, cx: &App) -> bool {
        self.writing.is_none()
            && self.destination.path.is_some()
            && self.visible(cx)
            && self.showing_pane(pane)
            && (pane == Pane::Channel || self.destination.root.is_some())
    }

    pub(super) fn send(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        if self.consume_command(pane, window, cx) || !self.can_send(pane, cx) {
            return;
        }
        let field = self.pane_mut(pane);
        let text = mentions::message_text(field.input.read(cx));
        if text.chars().count() > 10000 {
            field.editor.problem = Some("Limit messages to 10,000 characters.".into());
            cx.notify();
            return;
        }
        if let Some((id, revision)) = &field.editor.edit {
            if text.trim().is_empty() {
                return;
            }
            let edit = Action::Edit(id.clone(), *revision, text);
            self.write(pane, edit, window, cx);
        } else {
            self.post(pane, &text, window, cx);
        }
    }

    pub(super) fn remove(&mut self, message: &Message, window: &mut Window, cx: &mut Context<Self>) {
        if self.deleting.as_ref() == Some(&message.id) {
            self.write(
                self.active_pane(),
                Action::Delete(message.id.clone(), message.revision),
                window,
                cx,
            );
        } else {
            self.deleting = Some(message.id.clone());
            cx.notify();
        }
    }
    pub(super) fn react(&mut self, message: &Message, emoji: String, window: &mut Window, cx: &mut Context<Self>) {
        self.reacting = None;
        let emoji = view::reaction_key(message, &emoji).to_owned();
        let reacted = message
            .reactions
            .get(&emoji)
            .is_some_and(|ids| self.session.as_ref().is_some_and(|s| ids.contains(&s.actor)));
        self.write(
            self.active_pane(),
            Action::React(message.id.clone(), emoji, reacted),
            window,
            cx,
        );
    }

    pub(super) fn attach_files(&mut self, pane: Pane, files: Vec<Picked>, w: &mut Window, cx: &mut Context<Self>) {
        if files.is_empty() {
            return;
        }
        let editor = &self.pane(pane).editor;
        let count = editor.draft.files.len() + editor.uploads.len() + usize::from(editor.uploading);
        let problem = if editor.edit.is_some() {
            "Attachments can only be added to a new message."
        } else if count + files.len() > MAX_FILES {
            "A message can have up to 10 files."
        } else if self.writing.is_some() && !editor.uploading {
            "Wait for the current change to finish, then try again."
        } else {
            // Consecutive pastes belong to this same draft, even when the first file is still uploading.
            let editor = &mut self.pane_mut(pane).editor;
            editor.uploads.extend(files);
            if !editor.uploading {
                editor.problem = None;
                self.upload_next(pane, w, cx);
            }
            return;
        };
        self.pane_mut(pane).editor.problem = Some(problem.into());
        cx.notify();
    }

    fn upload_next(&mut self, pane: Pane, w: &mut Window, cx: &mut Context<Self>) {
        let editor = &mut self.pane_mut(pane).editor;
        editor.uploading = false;
        if let Some(file) = editor.uploads.pop_front() {
            self.write(pane, Action::Upload(file), w, cx);
        }
    }

    pub(super) fn attach(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        let editor = &self.pane(pane).editor;
        if self.writing.is_some() || editor.edit.is_some() || editor.draft.files.len() >= MAX_FILES {
            return;
        }
        let picked = platform::files::pick(cx);
        let to = self.target(pane);
        cx.spawn_in(window, async move |this, cx| {
            let Some(picked) = picked.await else { return };
            if this
                .update_in(cx, |this, w, cx| {
                    if this.target(pane) == to && this.pane(pane).editor.edit.is_none() {
                        this.attach_files(pane, vec![picked], w, cx)
                    }
                })
                .is_err()
            {
                log::debug!("Board closed during file selection")
            }
        })
        .detach();
    }

    fn write(&mut self, pane: Pane, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing.is_some() {
            return;
        }
        let editing = matches!(action, Action::Edit(..));
        let uploading = matches!(action, Action::Upload(_));
        let Some(board) = self.board() else {
            if uploading {
                let editor = &mut self.pane_mut(pane).editor;
                editor.uploads.clear();
                editor.problem = Some("Check your sign-in and attach the file again.".into());
                cx.notify();
            }
            return;
        };
        let to = self.target(pane);
        let job = start(run(board, action));
        let editor = &mut self.pane_mut(pane).editor;
        if uploading {
            editor.uploading = true;
        } else {
            editor.problem = None;
        }
        self.deleting = None;
        self.writing = Some(cx.spawn_in(window, async move |this, cx| {
            let result = job.await.unwrap_or_else(|_| Err("The request stopped.".into()));
            if this
                .update_in(cx, |this, window, cx| {
                    this.writing = None;
                    // A directory refresh can change the visible destination while a file is in flight.
                    if uploading && this.target(pane) != to {
                        if let Ok(Written::Uploaded(file)) = result {
                            this.drafts.entry(to).or_default().files.push(file);
                            this.reconcile_activity(cx);
                        }
                        cx.notify();
                        return;
                    }
                    match result {
                        Err(error) => this.pane_mut(pane).editor.problem = Some(error),
                        Ok(Written::Uploaded(file)) => this.pane_mut(pane).editor.draft.files.push(file),
                        Ok(Written::Updated) => {
                            if editing {
                                this.restore_draft(pane, window, cx);
                                if this.visible(cx) && !this.nexus.open && this.conversations.mode.is_none() {
                                    this.pane(pane).input.update(cx, |s, cx| s.focus(window, cx));
                                }
                            }
                            this.refresh(window, cx);
                        }
                    }
                    if uploading {
                        this.reconcile_activity(cx);
                        this.upload_next(pane, window, cx);
                    }
                    cx.notify();
                })
                .is_err()
            {
                log::debug!("Board closed during a write")
            }
        }));
        cx.notify()
    }
}
