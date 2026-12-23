//! The Changes tab of an open Code session: the files that changed and their diffs, drawn as Desktop's tab draws them.
//! The server keeps the list; this view reads each file's diff when the list comes, and again when it changes.
//!
//! It only shows changes. Desktop's commit box, path filter, find, line comments, and the picks of one turn or one
//! commit are not here: README.md lists them.

use std::time::Duration;

use futures::StreamExt;
use futures::stream;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::diff::{Diff, DiffFile, DiffParseOptions, DiffSide, DiffState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::menu::{menu_box, menu_row};
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::pane_parts::{INSET, empty_state, error_note, icon_button};
use nexus_desktop_ui::tokens;
use nexus_desktop_ui::tooltip::Tip;
use nexus_protocol::ops::{GetSessionDiff, GetSessionGit};
use nexus_protocol::workspace::{
    Against, ChangedFile, DiffTotal, GetSessionDiffAnswer, GetSessionDiffArgs, GetSessionGitArgs, SessionChanges,
    WatchSessionChangesArgs,
};
use nexus_protocol_client::{CallError, Client, WatchItem};
use nexus_view_models::patch;

use crate::notice;

/// The most files whose diffs are read. Past it the tab says that it is cut short, as Desktop does for a large diff.
const MOST_FILES: usize = 100;
/// The diffs on their way at once.
const AT_ONCE: usize = 6;
/// The least time between two readings: an agent that writes many files moves the list with each one.
const SETTLE: Duration = Duration::from_millis(600);

type DiffAnswer = Result<GetSessionDiffAnswer, CallError>;

pub struct Changes {
    client: Client,
    session: String,
    against: Against,
    /// Whether the pick's menu is open.
    picking: bool,
    /// The branch the session started from, such as `origin/main`.
    base: Option<SharedString>,
    /// False: the session's folder has no git repository. None: not known yet.
    repository: Option<bool>,
    /// The changed files. None until the list came.
    files: Option<Vec<ChangedFile>>,
    /// The pages of a list that is not whole yet.
    coming: Vec<ChangedFile>,
    total: DiffTotal,
    /// Whether `diff` holds a reading of the pick.
    shown: bool,
    /// Some files' diffs are not shown: there are too many, or they are too large.
    cut: bool,
    error: Option<SharedString>,
    /// The patch `diff` shows, so a reading with the same text does not move the view.
    patch: String,
    diff: Entity<DiffState>,
    /// The reading that runs, then its pause. A change that comes meanwhile sets `again`.
    reading: Option<Task<()>>,
    again: bool,
    _watch: Task<()>,
    _git: Task<()>,
}

impl Changes {
    pub fn new(client: Client, session: String, cx: &mut Context<Self>) -> Changes {
        let diff = cx.new(|cx| DiffState::new(Vec::new(), cx));
        let mut this = Changes {
            client,
            session,
            against: Against::Base,
            picking: false,
            base: None,
            repository: None,
            files: None,
            coming: Vec::new(),
            total: DiffTotal::default(),
            shown: false,
            cut: false,
            error: None,
            patch: String::new(),
            diff,
            reading: None,
            again: false,
            _watch: Task::ready(()),
            _git: Task::ready(()),
        };
        this.watch(cx);
        this
    }

    /// Follows the pick's list, from its start. What shows stays until the new list is read.
    fn watch(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.reading = None;
        self.again = false;
        let mut pushes = self.client.watch_changes(WatchSessionChangesArgs {
            session: self.session.clone(),
            against: self.against.clone(),
            repo: None,
        });
        self._watch = cx.spawn(async move |this, cx| {
            while let Some(item) = pushes.next().await {
                let heard = this.update(cx, |this, cx| match item {
                    WatchItem::Push(push) => this.listed(push, cx),
                    WatchItem::Ended(error) => this.failed(notice::said(&error), cx),
                    // The list comes again, from a page with `reset`.
                    WatchItem::Started { .. } | WatchItem::Restarted(_) => {}
                });
                if heard.is_err() {
                    return;
                }
            }
        });
        let git = self.client.call::<GetSessionGit>(&GetSessionGitArgs {
            session: self.session.clone(),
            repo: None,
        });
        // It names the base branch, and tells a folder with no git from one with no changes. It also says why no list
        // comes from a machine that sleeps: the client asks for the list again and again, and says nothing.
        self._git = cx.spawn(async move |this, cx| {
            let git = git.await;
            this.update(cx, |this, cx| match git {
                Ok(git) => {
                    this.repository = Some(git.repository);
                    this.base = git.base.map(|base| base.name.into());
                    cx.notify();
                }
                Err(error) if this.files.is_none() => this.failed(notice::refused(&error), cx),
                Err(_) => {}
            })
            .ok();
        });
        cx.notify();
    }

    /// A page of the list.
    fn listed(&mut self, push: SessionChanges, cx: &mut Context<Self>) {
        if push.reset {
            self.coming.clear();
        }
        self.coming.extend(push.files);
        if push.more {
            return;
        }
        self.files = Some(std::mem::take(&mut self.coming));
        self.total = push.total;
        self.error = None;
        self.read(cx);
        cx.notify();
    }

    /// The server ended the list. Refresh asks again.
    fn failed(&mut self, why: String, cx: &mut Context<Self>) {
        self.error = Some(why.into());
        self.reading = None;
        cx.notify();
    }

    /// Reads the diff of every file in the list, after the reading that runs. Also for an edit that the list does not
    /// show.
    pub fn read(&mut self, cx: &mut Context<Self>) {
        // The list comes first.
        let Some(files) = &self.files else { return };
        if self.reading.is_some() {
            self.again = true;
            return;
        }
        let files: Vec<ChangedFile> = files.iter().take(MOST_FILES).cloned().collect();
        let (client, session, against) = (self.client.clone(), self.session.clone(), self.against.clone());
        let answers = stream::iter(files)
            .map(move |file| {
                let args = GetSessionDiffArgs {
                    session: session.clone(),
                    path: file.path.clone(),
                    against: against.clone(),
                    repo: None,
                };
                let answer = client.call::<GetSessionDiff>(&args);
                async move { (file, answer.await) }
            })
            .buffered(AT_ONCE)
            .collect::<Vec<_>>();
        self.reading = Some(cx.spawn(async move |this, cx| {
            let answers = answers.await;
            if this.update(cx, |this, cx| this.show(answers, cx)).is_err() {
                return;
            }
            cx.background_executor().timer(SETTLE).await;
            this.update(cx, |this, cx| {
                this.reading = None;
                if std::mem::take(&mut this.again) {
                    this.read(cx);
                }
            })
            .ok();
        }));
    }

    fn show(&mut self, answers: Vec<(ChangedFile, DiffAnswer)>, cx: &mut Context<Self>) {
        let read = Reading::of(answers);
        cx.notify();
        self.error = read.error;
        if self.error.is_some() {
            return;
        }
        self.shown = true;
        self.cut = read.cut || self.files.as_ref().is_some_and(|files| files.len() > MOST_FILES);
        if self.patch != read.patch {
            self.patch = read.patch;
            self.diff.update(cx, |diff, cx| {
                // The person's place, when its line is still there.
                let at = diff.top_visible_line(DiffSide::Modified);
                diff.set_files(read.files, cx);
                if let Some(at) = at.filter(|at| diff.has_line(at)) {
                    diff.scroll_to_line(at, cx);
                }
            });
        }
    }

    fn pick(&mut self, against: Against, cx: &mut Context<Self>) {
        self.picking = false;
        if self.against != against {
            self.against = against;
            self.files = None;
            self.coming.clear();
            self.shown = false;
            self.watch(cx);
        }
        cx.notify();
    }

    /// Desktop's names for the picks.
    fn label(&self, against: &Against) -> SharedString {
        match (against, &self.base) {
            (Against::Turn { .. }, _) => "A turn".into(),
            (Against::Base, Some(base)) => format!("Against {base}").into(),
            (Against::Base, None) => "Against the base branch".into(),
            (Against::Head, _) => "Uncommitted changes".into(),
            // The picker offers neither.
            (Against::Session, _) => "The whole session".into(),
            (Against::Commit { .. }, _) => "A commit".into(),
        }
    }

    fn render_picker(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let label = self.label(&self.against);
        let trigger = h_flex()
            .id("changes-source")
            .debug_selector(|| "changes-source".into())
            .h(px(26.))
            .px(px(8.))
            .gap(px(4.))
            .rounded(px(6.))
            .text_size(px(12.))
            .cursor_pointer()
            .text_color(palette.foreground)
            .when(self.picking, |trigger| trigger.bg(palette.selected))
            .when(!self.picking, |trigger| trigger.hover(|style| style.bg(palette.hover)))
            .child(div().max_w(px(240.)).truncate().child(label.clone()))
            .child(Icon::new(Lucide::ChevronDown).size(px(12.)).text_color(palette.muted));
        let trigger = focusable(trigger, palette)
            .aria_label(label)
            .on_click(cx.listener(|this, _, _, cx| {
                this.picking = !this.picking;
                cx.notify();
            }));
        let menu = self.picking.then(|| {
            let rows = [Against::Base, Against::Head]
                .into_iter()
                .enumerate()
                .map(|(n, against)| {
                    let picked = against == self.against;
                    menu_row(("changes-pick", n), self.label(&against), None, picked, palette)
                        .debug_selector(move || format!("changes-pick-{n}"))
                        .on_click(cx.listener(move |this, _, _, cx| this.pick(against.clone(), cx)))
                });
            let menu = menu_box("changes-source-menu", 260., palette)
                .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.picking = false;
                    cx.notify();
                }))
                .children(rows);
            let menu = anchored()
                .anchor(Anchor::TopLeft)
                .snap_to_window_with_margin(px(8.))
                .child(menu);
            div()
                .absolute()
                .left_0()
                .top(px(28.))
                .child(deferred(menu).with_priority(1))
        });
        div().relative().child(trigger).children(menu)
    }

    /// The pick, how many files changed, and Refresh.
    fn render_bar(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let count = match (&self.error, &self.files) {
            (Some(_), _) => None,
            (None, None) => Some("Reading…".to_owned()),
            (None, Some(_)) => Some(match self.total.files {
                1 => "1 file".to_owned(),
                files => format!("{files} files"),
            }),
        };
        let lines = (self.error.is_none() && self.files.is_some() && self.total.files > 0).then(|| {
            h_flex()
                .gap(px(6.))
                .child(
                    div()
                        .text_color(Palette::added())
                        .child(format!("+{}", self.total.added)),
                )
                .child(
                    div()
                        .text_color(palette.destructive)
                        .child(format!("−{}", self.total.removed)),
                )
        });
        h_flex()
            .flex_none()
            .h(px(40.))
            .pl(px(INSET - 8.))
            .pr(px(INSET - 6.))
            .gap(px(8.))
            .text_size(px(12.))
            .child(self.render_picker(palette, cx))
            .child(div().flex_1())
            .children(count.map(|count| div().text_color(palette.faint).child(count)))
            .children(lines)
            .child(
                focusable(icon_button("changes-refresh", Lucide::RefreshCw, palette), palette)
                    .tip_icon("Refresh")
                    .on_click(cx.listener(|this, _, _, cx| this.watch(cx))),
            )
    }

    fn render_body(&self, palette: Palette) -> AnyElement {
        if let Some(error) = self.error.clone() {
            return error_note("changes-error", error, palette).into_any_element();
        }
        if self.files.as_ref().is_some_and(Vec::is_empty) {
            let state = match &self.against {
                Against::Head => empty_state(Some(Lucide::FileDiff), None, "Nothing uncommitted.", palette),
                _ => empty_state(
                    Some(Lucide::FileDiff),
                    Some("No changes yet"),
                    "Edits the agent makes show here, file by file.",
                    palette,
                ),
            };
            return state.debug_selector(|| "changes-empty".into()).into_any_element();
        }
        // The last pick's diff must not stand under this one's name.
        if !self.shown {
            return div().into_any_element();
        }
        v_flex()
            .flex_1()
            .min_h(px(0.))
            .when(self.cut, |body| {
                body.child(
                    div()
                        .debug_selector(|| "changes-cut".into())
                        .px(px(INSET))
                        .py(px(6.))
                        .text_size(px(12.))
                        .text_color(palette.muted)
                        .child("The diff is too large to show whole; it is cut short."),
                )
            })
            .child(
                div()
                    .debug_selector(|| "changes-diff".into())
                    .flex_1()
                    .min_h(px(0.))
                    .child(Diff::new(&self.diff).size_full().text_size(px(12.5))),
            )
            .into_any_element()
    }

    /// The paths shown, for the tests.
    #[cfg(test)]
    pub fn paths(&self, cx: &App) -> Vec<String> {
        let files = self.diff.read(cx).files().iter();
        files.map(|file| file.path().to_string()).collect()
    }
}

impl Render for Changes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::shell::palette(window, cx);
        let pane = v_flex()
            .size_full()
            .font_family(tokens::UI_FONT)
            .debug_selector(|| "changes".into())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && std::mem::take(&mut this.picking) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }));
        // Outside a repository there is nothing git here to show, and nothing to pick.
        if self.repository == Some(false) {
            return pane.child(empty_state(
                Some(Lucide::GitBranch),
                Some("Not a git repository"),
                "Changes show once this folder is in a git repository.",
                palette,
            ));
        }
        pane.child(self.render_bar(palette, cx))
            .child(self.render_body(palette))
    }
}

/// What a reading of every diff gives.
#[derive(Default)]
struct Reading {
    files: Vec<DiffFile>,
    patch: String,
    cut: bool,
    /// Why nothing could be read.
    error: Option<SharedString>,
}

impl Reading {
    fn of(answers: Vec<(ChangedFile, DiffAnswer)>) -> Reading {
        let mut read = Reading::default();
        for (listed, answer) in answers {
            let (file, hunks) = match answer {
                Ok(GetSessionDiffAnswer {
                    file: Some(file),
                    hunks,
                }) => (file, hunks),
                // It went back to what it was. The list says so next.
                Ok(GetSessionDiffAnswer { file: None, .. }) => continue,
                // Its name still shows.
                Err(CallError::Refused(error)) if error.code == "diff_too_large" => {
                    read.cut = true;
                    (listed, Vec::new())
                }
                // Gone since the list was made.
                Err(CallError::Refused(error)) if error.code == "file_not_found" => continue,
                Err(error) => {
                    read.error = Some(notice::refused(&error).into());
                    return read;
                }
            };
            let options = DiffParseOptions::new().truncated_hunks(true);
            let mut text = patch::text(&file, &hunks);
            let parsed = DiffFile::parse_with(&text, options).or_else(|error| {
                // One file that does not read must not hide the others.
                log::warn!("a diff did not parse: {error}");
                read.cut = true;
                text = patch::text(&file, &[]);
                DiffFile::parse_with(&text, options)
            });
            read.files.extend(parsed.unwrap_or_default());
            read.patch.push_str(&text);
        }
        read
    }
}
