//! The Terminal tab of an open Code session: a shell on the session's machine, drawn as Desktop's tab draws one
//! (`nexus_desktop_ui::terminal_grid`). The tab takes up the last shell that still runs, so a page that loads again, or
//! the person's other browser, comes back to it. Without one it opens a shell.
//!
//! Closing the tab leaves the shell running. README.md lists what of Desktop's tab is not here.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Point as GridPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, Term, TermMode, viewport_to_point};
use alacritty_terminal::vte::ansi::Processor;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures::StreamExt;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::menu::{menu_box, menu_row, menu_row_still};
use nexus_desktop_ui::pane_parts::INSET;
use nexus_desktop_ui::terminal_grid::{self, Frame, PADDING, Place, Scrollbar, TermColors, Wheel};
use nexus_protocol::ops::{ListTerminals, OpenTerminal, ResizeTerminal, WriteTerminal};
use nexus_protocol::terminals::{
    ListTerminalsArgs, OpenTerminalArgs, ResizeTerminalArgs, TerminalKind, TerminalOutput, TerminalPush, TerminalState,
    WriteTerminalArgs,
};
use nexus_protocol::wire::Bytes;
use nexus_protocol_client::{CallError, Client, WatchItem};

use crate::{notice, paste};

/// Tab, Shift+Tab and the copy keys belong to the shell. The page's root would take them first: Tab moves to the next
/// control, Ctrl+C copies text that is selected in the conversation instead of stopping the program, and Ctrl+K opens
/// the search instead of cutting the line.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(
        ["tab", "shift-tab", "ctrl-c", "cmd-c", "ctrl-k"].map(|key| KeyBinding::new(key, NoAction, Some("Terminal"))),
    );
}

/// Desktop's scrollback.
const SCROLLBACK_LINES: usize = 10_000;
/// How long the pane keeps one size before the shell hears of it: a window that is dragged passes through many.
const SIZE_HOLDS: Duration = Duration::from_millis(100);
/// The most bytes in one write, when the server names no limit.
const WRITE: usize = 64 * 1024;

/// What the program asked the terminal, such as the cursor's place, answered by the terminal's core.
#[derive(Clone, Default)]
struct Answers(Rc<RefCell<Vec<u8>>>);

impl EventListener for Answers {
    fn send_event(&self, event: Event) {
        if let Event::PtyWrite(text) = event {
            self.0.borrow_mut().extend(text.into_bytes());
        }
    }
}

type Screen = Rc<RefCell<Term<Answers>>>;

enum State {
    /// The pane has not been drawn yet: the shell opens at its size.
    Waiting,
    Opening,
    Runs {
        id: String,
    },
    Ended,
    Failed(SharedString),
}

pub struct Terminal {
    client: Client,
    session: String,
    state: State,
    screen: Screen,
    parser: Processor,
    answers: Answers,
    /// Where the shell's output was when the tab began to follow it. What a program asked before that, another page
    /// answered, or nobody waits for.
    live_from: Option<Bytes>,
    size: (u16, u16),
    resize: Task<()>,
    focus: FocusHandle,
    /// The text an input method composes, not sent yet.
    composing: String,
    wheel: f32,
    scrollbar: Scrollbar,
    /// Where the grid was painted.
    place: Rc<Cell<Option<Place>>>,
    selecting: bool,
    menu: Option<Point<Pixels>>,
    /// Why the last thing the person did here did not happen.
    note: Option<SharedString>,
    _shell: Task<()>,
}

fn new_screen((cols, rows): (u16, u16), answers: &Answers) -> Term<Answers> {
    let config = Config {
        scrolling_history: SCROLLBACK_LINES,
        ..Config::default()
    };
    Term::new(config, &TermSize::new(cols.into(), rows.into()), answers.clone())
}

impl Terminal {
    pub fn new(client: Client, session: String, cx: &mut Context<Self>) -> Terminal {
        let (size, answers) = ((80, 24), Answers::default());
        Terminal {
            client,
            session,
            state: State::Waiting,
            screen: Rc::new(RefCell::new(new_screen(size, &answers))),
            parser: Processor::new(),
            answers,
            live_from: None,
            size,
            resize: Task::ready(()),
            focus: cx.focus_handle(),
            composing: String::new(),
            wheel: 0.,
            scrollbar: Scrollbar::default(),
            place: Rc::default(),
            selecting: false,
            menu: None,
            note: None,
            _shell: Task::ready(()),
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Takes up a shell that runs, or opens one. `fresh`: always opens one.
    fn start(&mut self, fresh: bool, cx: &mut Context<Self>) {
        self.state = State::Opening;
        self.note = None;
        let (client, session, (cols, rows)) = (self.client.clone(), self.session.clone(), self.size);
        self._shell = cx.spawn(async move |this, cx| {
            let id = match shell(&client, &session, fresh, cols, rows).await {
                Ok(id) => id,
                Err(error) => {
                    this.update(cx, |this, cx| this.fail(notice::refused(&error), cx)).ok();
                    return;
                }
            };
            let begun = this.update(cx, |this, cx| {
                this.state = State::Runs { id: id.clone() };
                this.wipe();
                this.live_from = None;
                // A shell taken up has the size of the page that had it.
                this.tell_size(Duration::ZERO, cx);
                cx.notify();
            });
            if begun.is_err() {
                return;
            }
            let mut pushes = client.watch_terminal(session, id, Bytes(0));
            while let Some(item) = pushes.next().await {
                if this.update(cx, |this, cx| this.heard(item, cx)).is_err() {
                    return;
                }
            }
        });
        cx.notify();
    }

    fn heard(&mut self, item: WatchItem<TerminalPush>, cx: &mut Context<Self>) {
        match item {
            WatchItem::Started { head, .. } => {
                self.live_from.get_or_insert(Bytes(head.0));
            }
            WatchItem::Restarted(_) => self.wipe(),
            WatchItem::Push(TerminalPush::Output(output)) => self.print(&output, cx),
            WatchItem::Push(TerminalPush::Exit(_)) => self.state = State::Ended,
            // The client watches again by itself.
            WatchItem::Push(TerminalPush::Lagged(_) | TerminalPush::Ended(_)) => return,
            WatchItem::Ended(error) => return self.fail(notice::said(&error), cx),
        }
        cx.notify();
    }

    fn fail(&mut self, why: String, cx: &mut Context<Self>) {
        self.state = State::Failed(why.into());
        cx.notify();
    }

    /// An empty screen, for output that starts over.
    fn wipe(&mut self) {
        *self.screen.borrow_mut() = new_screen(self.size, &self.answers);
        self.parser = Processor::new();
        self.answers.0.borrow_mut().clear();
    }

    fn print(&mut self, output: &TerminalOutput, cx: &mut Context<Self>) {
        let Ok(bytes) = STANDARD.decode(&output.data) else {
            log::warn!("terminal: output that is not base64");
            return;
        };
        if output.truncated {
            self.wipe();
        }
        self.parser.advance(&mut *self.screen.borrow_mut(), &bytes);
        let answers = std::mem::take(&mut *self.answers.0.borrow_mut());
        if self.live_from.is_some_and(|from| output.at >= from) {
            self.write(answers, cx);
        }
        self.scrollbar.refresh(&self.screen.borrow());
    }

    fn runs(&self) -> Option<&String> {
        match &self.state {
            State::Runs { id } => Some(id),
            _ => None,
        }
    }

    /// Sends `bytes` to the shell. The client keeps the order of the calls, also through a reconnect.
    fn write(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        let Some(id) = self.runs().cloned().filter(|_| !bytes.is_empty()) else {
            return;
        };
        let most = self.client.hello().and_then(|hello| hello.limits.terminal_write_bytes);
        let most = most.map_or(WRITE, |most| most as usize).max(1);
        for part in bytes.chunks(most) {
            let sent = self.client.call::<WriteTerminal>(&WriteTerminalArgs {
                session: self.session.clone(),
                terminal: id.clone(),
                data: STANDARD.encode(part),
                idempotency_key: Client::new_key(),
            });
            cx.spawn(async move |this, cx| {
                if let Err(error) = sent.await {
                    this.update(cx, |this, cx| this.not_sent(&error, cx)).ok();
                }
            })
            .detach();
        }
    }

    fn not_sent(&mut self, error: &CallError, cx: &mut Context<Self>) {
        // A key that crossed the shell's end: its exit says so.
        if !matches!(error, CallError::Refused(error) if error.code == "terminal_wrong_state") {
            self.note = Some(notice::refused(error).into());
            cx.notify();
        }
    }

    /// The grid was laid out at this size.
    fn laid_out(&mut self, size: (u16, u16), cx: &mut Context<Self>) {
        let first = matches!(self.state, State::Waiting);
        if size != self.size {
            self.size = size;
            let size = TermSize::new(size.0.into(), size.1.into());
            self.screen.borrow_mut().resize(size);
            if !first {
                self.tell_size(SIZE_HOLDS, cx);
            }
        }
        if first {
            self.start(false, cx);
        }
    }

    /// Tells the shell the pane's size, once it holds for `after`.
    fn tell_size(&mut self, after: Duration, cx: &mut Context<Self>) {
        self.resize = cx.spawn(async move |this, cx| {
            if !after.is_zero() {
                cx.background_executor().timer(after).await;
            }
            let told = this.update(cx, |this, _| {
                let id = this.runs()?.clone();
                Some(this.client.call::<ResizeTerminal>(&ResizeTerminalArgs {
                    session: this.session.clone(),
                    terminal: id,
                    cols: this.size.0,
                    rows: this.size.1,
                    idempotency_key: Client::new_key(),
                }))
            });
            if let Ok(Some(told)) = told
                && let Err(error) = told.await
            {
                log::warn!("terminal: its size: {error:?}");
            }
        });
    }

    fn mode(&self) -> TermMode {
        *self.screen.borrow().mode()
    }

    /// What the person typed or pasted goes out, and the view goes to the bottom.
    fn typed(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        self.note = None;
        {
            let mut screen = self.screen.borrow_mut();
            screen.selection = None;
            screen.scroll_display(Scroll::Bottom);
        }
        self.write(bytes, cx);
        cx.notify();
    }

    fn paste_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let bracketed = self.mode().contains(TermMode::BRACKETED_PASTE);
        self.typed(terminal_grid::pasted(text, bracketed), cx);
    }

    /// The menu's Paste. The browser may ask the person first, or refuse.
    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            return self.paste_text(&text, cx);
        }
        let read = cx.read_from_clipboard_async();
        cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| match read {
                Ok(item) => {
                    if let Some(text) = item.and_then(|item| item.text()) {
                        this.paste_text(&text, cx);
                    }
                }
                Err(error) => {
                    this.note = Some(paste::refusal(&error, cx).into());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Puts the selection on the clipboard.
    fn copy(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn selected(&self) -> Option<String> {
        self.screen
            .borrow()
            .selection_to_string()
            .filter(|text| !text.is_empty())
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let modifiers = &keystroke.modifiers;
        let command = match cx.platform_info().os {
            OperatingSystem::Mac => modifiers.platform,
            _ => modifiers.control && modifiers.shift,
        };
        match keystroke.key.as_str() {
            // The browser's own paste: it hands over the text without asking the person (`paste`, below).
            "v" if command => return,
            "c" if command => {
                self.copy(cx);
                return cx.stop_propagation();
            }
            "enter" if !modifiers.modified() && matches!(self.state, State::Ended | State::Failed(_)) => {
                self.start(matches!(self.state, State::Ended), cx);
                return cx.stop_propagation();
            }
            _ => {}
        }
        // An input method has this key.
        if self.runs().is_none() || !self.composing.is_empty() {
            return;
        }
        let app_cursor = self.mode().contains(TermMode::APP_CURSOR);
        if let Some(bytes) = terminal_grid::key_bytes(keystroke, app_cursor) {
            self.typed(bytes, cx);
            cx.stop_propagation();
        }
    }

    /// The column and row under a window position, from 0, and which half of the cell.
    fn cell_at(&self, position: Point<Pixels>) -> Option<(usize, usize, Side)> {
        let Place { origin, cell, .. } = self.place.get()?;
        Some(terminal_grid::cell_at(position, origin, cell, self.size))
    }

    fn grid_point(&self, position: Point<Pixels>) -> Option<(GridPoint, Side)> {
        let (column, row, side) = self.cell_at(position)?;
        let offset = self.screen.borrow().grid().display_offset();
        Some((viewport_to_point(offset, GridPoint::new(row, Column(column))), side))
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.menu = None;
        let kind = match event.click_count {
            2 => SelectionType::Semantic,
            3.. => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        if let Some((point, side)) = self.grid_point(event.position) {
            self.screen.borrow_mut().selection = Some(Selection::new(kind, point, side));
        }
        self.selecting = true;
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        if let Some((point, side)) = self.grid_point(event.position)
            && let Some(selection) = self.screen.borrow_mut().selection.as_mut()
        {
            selection.update(point, side);
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.selecting = false;
        // A click that selected nothing leaves no selection behind.
        if self.selected().is_none() {
            self.screen.borrow_mut().selection = None;
        }
        cx.notify();
    }

    fn on_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let line = terminal_grid::LINE_HEIGHT;
        self.wheel += f32::from(event.delta.pixel_delta(px(line)).y);
        let lines = (self.wheel / line) as i32;
        if lines == 0 {
            return;
        }
        self.wheel -= lines as f32 * line;
        let (column, row, _) = self.cell_at(event.position).unwrap_or((0, 0, Side::Left));
        match terminal_grid::wheel_action(self.mode(), lines, event.modifiers.shift, (column + 1, row + 1)) {
            Wheel::Send(bytes) => self.write(bytes, cx),
            Wheel::Scroll(lines) => {
                let mut screen = self.screen.borrow_mut();
                screen.scroll_display(Scroll::Delta(lines));
                self.scrollbar.refresh(&screen);
                drop(screen);
                self.scrollbar.scrolled(cx);
            }
        }
        cx.notify();
    }

    fn render_menu(
        &self,
        at: Point<Pixels>,
        palette: nexus_desktop_ui::palette::Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let copies = self.selected().is_some();
        let copy = match copies {
            true => menu_row("terminal-copy", "Copy".into(), None, false, palette).on_click(cx.listener(
                |this, _, _, cx| {
                    this.copy(cx);
                    this.menu = None;
                    cx.notify();
                },
            )),
            false => menu_row_still("terminal-copy", "Copy".into(), None, false, palette).text_color(palette.faint),
        };
        let paste = menu_row("terminal-paste", "Paste".into(), None, false, palette)
            .debug_selector(|| "terminal-paste".into())
            .on_click(cx.listener(|this, _, window, cx| {
                this.menu = None;
                this.paste(cx);
                window.focus(&this.focus, cx);
                cx.notify();
            }));
        let clear = menu_row("terminal-clear", "Clear".into(), None, false, palette)
            .debug_selector(|| "terminal-clear".into())
            .on_click(cx.listener(|this, _, window, cx| {
                this.menu = None;
                let mut screen = this.screen.borrow_mut();
                terminal_grid::clear(&mut screen);
                this.scrollbar.refresh(&screen);
                drop(screen);
                window.focus(&this.focus, cx);
                cx.notify();
            }));
        let menu = menu_box("terminal-menu", 200., palette)
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.menu = None;
                cx.notify();
            }))
            .child(copy)
            .child(paste)
            .child(clear);
        deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(menu)).with_priority(2)
    }

    /// Why nothing runs, or why the last thing did not happen.
    fn said(&self) -> Option<SharedString> {
        match &self.state {
            State::Ended => Some("The shell ended. Press Enter to start a new one.".into()),
            State::Failed(why) => Some(format!("{why} Press Enter to try again.").into()),
            _ => self.note.clone(),
        }
    }

    /// The cursor's cell in the window, where an input method shows its choices.
    fn cursor(&self) -> Option<Bounds<Pixels>> {
        let Place { origin, cell, .. } = self.place.get()?;
        let screen = self.screen.borrow();
        let at = screen.grid().cursor.point;
        let line = px(terminal_grid::LINE_HEIGHT);
        let corner = origin + point(cell * at.column.0 as f32, line * at.line.0 as f32);
        Some(Bounds::new(corner, size(cell, line)))
    }

    /// The screen's lines without what is empty at their ends, for the tests.
    #[cfg(test)]
    pub fn text(&self) -> String {
        let screen = self.screen.borrow();
        let mut lines = vec![String::new(); self.size.1.into()];
        for cell in screen.renderable_content().display_iter {
            if let Some(line) = usize::try_from(cell.point.line.0)
                .ok()
                .and_then(|line| lines.get_mut(line))
            {
                line.push(cell.c);
            }
        }
        lines
            .iter()
            .map(|line| line.trim_end())
            .collect::<Vec<_>>()
            .join("\n")
            .trim_end()
            .to_owned()
    }

    /// What the tab says under the screen, for the tests.
    #[cfg(test)]
    pub fn says(&self) -> Option<SharedString> {
        self.said()
    }
}

/// The shell to show: the last one that runs, or a new one.
async fn shell(client: &Client, session: &str, fresh: bool, cols: u16, rows: u16) -> Result<String, CallError> {
    if !fresh {
        let listed = client.call::<ListTerminals>(&ListTerminalsArgs {
            session: session.to_owned(),
            ..ListTerminalsArgs::default()
        });
        let runs = listed.await?.terminals.into_iter().rev().find(|terminal| {
            terminal.kind == TerminalKind::Shell
                && matches!(terminal.state, TerminalState::Starting | TerminalState::Running)
        });
        if let Some(runs) = runs {
            return Ok(runs.id);
        }
    }
    let opened = client.call::<OpenTerminal>(&OpenTerminalArgs {
        session: session.to_owned(),
        cols,
        rows,
        command: None,
        shared: false,
        idempotency_key: Client::new_key(),
    });
    Ok(opened.await?.terminal.id)
}

/// The browser gives the terminal what a text field gets: a paste, and the text of an input method. The keys come
/// through `on_key`.
impl EntityInputHandler for Terminal {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let end = self.composing.encode_utf16().count();
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.composing.is_empty()).then(|| 0..self.composing.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composing.clear();
        cx.notify();
    }

    fn paste(&mut self, item: ClipboardItem, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = item.text() {
            self.paste_text(&text, cx);
        }
    }

    fn replace_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        self.composing.clear();
        self.typed(text.replace('\n', "\r").into_bytes(), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing = text.to_owned();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.cursor()
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

impl Render for Terminal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::shell::palette(window, cx);
        let colors = TermColors::new(palette);
        let family = component::Theme::global(cx).mono_font_family.clone();
        let (screen, place, this) = (self.screen.clone(), self.place.clone(), cx.entity());
        let laid = this.downgrade();
        let read = move |at: Place, colors: &TermColors, font: &Font, cx: &mut App| {
            place.set(Some(at));
            laid.update(cx, |this, cx| this.laid_out((at.cols, at.rows), cx)).ok();
            Some(Frame::read(&screen.borrow(), colors, font))
        };
        let grid = terminal_grid::screen(colors, family.clone(), self.focus.is_focused(window), read);
        let focus = self.focus.clone();
        let input = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| window.handle_input(&focus, ElementInputHandler::new(bounds, this), cx),
        );
        // The text that is composed shows where it will go.
        let composing = (!self.composing.is_empty())
            .then(|| self.cursor())
            .flatten()
            .map(|cursor| {
                deferred(
                    anchored().position(cursor.origin).child(
                        div()
                            .bg(palette.sidebar)
                            .font_family(family)
                            .text_size(px(12.))
                            .line_height(cursor.size.height)
                            .underline()
                            .child(self.composing.clone()),
                    ),
                )
            });
        v_flex()
            .id("terminal")
            .debug_selector(|| "terminal".into())
            .key_context("Terminal")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .bg(colors.background)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.scrollbar.hover(*hovered) {
                    cx.notify();
                }
            }))
            .children(self.scrollbar.render(self.size.1, palette))
            .on_key_down(cx.listener(Self::on_key))
            .on_scroll(cx.listener(Self::on_wheel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    this.menu = Some(event.position);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .debug_selector(|| "terminal-grid".into())
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .px(px(INSET))
                    .py(px(PADDING))
                    .child(grid)
                    .child(input.absolute().size_full()),
            )
            .children(composing)
            .children(self.menu.map(|at| self.render_menu(at, palette, cx)))
            .children(self.said().map(|note| {
                div()
                    .debug_selector(|| "terminal-note".into())
                    .flex_none()
                    .px(px(INSET))
                    .py(px(8.))
                    .bg(palette.hover)
                    .text_size(px(12.))
                    .text_color(palette.muted)
                    .child(note)
            }))
    }
}
