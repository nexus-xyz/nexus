//! The line under the transcript while the lead waits on its crew, as design "Session: live sub-agent line, animated
//! and expandable" (`pag_agecoBh37E1v` v4) draws it: the crew ring, "Waiting on 3 sub-agents, one needs you" and the
//! clock. A click opens it in place into the session's sub-agents, the canon's group rows under the line as their
//! head: open one in Background tasks, Review the one that needs you, stop one, or stop them all after one question
//! asked in the head. Open or closed is kept per session on the `Workspace`; it starts closed, and goes when the line
//! does.
use super::super::crew_line::mark_view;
use super::super::glyph;
use super::super::side_pane::Tool;
use super::crew_status::waiting_line;
use super::*;
use crate::code::{AgentRow, Mark, group_split, more_line};
use crate::motion::{self, RingArc, Tween, TweenExt as _};
use crate::palette::Palette;
use crate::ui::format::elapsed_clock;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;

/// The head's height and a row's (px).
const HEAD: f32 = 32.;
const ROW: f32 = 36.;
/// The foot under the rows ("+2 more · Open Background tasks ⌃6") and the rows' padding above and below it.
const FOOT: f32 = 24.;
const PAD_TOP: f32 = 2.;
const PAD_BOTTOM: f32 = 6.;
/// Each row arrives this long after the one above it. A proposal: the canon has no stagger token.
const STAGGER: Duration = Duration::from_millis(24);
/// How far a row rises as it arrives (px).
const RISE: f32 = 4.;

/// One session's line: what it shows ([`LineState`]), its words, and the focus its keys need. It exists from when the
/// crew sync sees the lead wait on live sub-agents (or the line is first clicked) until the line goes away.
pub(in crate::workspace) struct CrewLine {
    pub(super) state: LineState,
    /// The head's words as the crew sync last saw them.
    pub(super) words: String,
    focus: FocusHandle,
}

/// What the line shows: open or closed, Stop all asking, the row the keys rest on, and the motion's clocks.
#[derive(Clone, Copy, Debug)]
pub(super) struct LineState {
    pub(super) open: bool,
    /// Stop all asks in the head: "Stop 3 agents?".
    asking: bool,
    /// The row the keys rest on; None: the head.
    cursor: Option<usize>,
    /// When the line showed (ms): the rows that end after it stay listed until it leaves.
    since: i64,
    /// The head under the pointer, and the row.
    hover: bool,
    hover_row: Option<usize>,
    /// When the head's words last changed (`motion::retitle`).
    pub(super) retitled: Option<Instant>,
    /// The opening's number, so each opening plays its rows' arrival once; when it last closed.
    opening: usize,
    closed_at: Option<Instant>,
    /// How many times Stop all has asked, so each question rises in once.
    asked: usize,
}

impl Default for LineState {
    /// A line nobody has touched yet: closed, and no ended rows (none ended since it showed).
    fn default() -> Self {
        Self {
            open: false,
            asking: false,
            cursor: None,
            since: i64::MAX,
            hover: false,
            hover_row: None,
            retitled: None,
            opening: 0,
            closed_at: None,
            asked: 0,
        }
    }
}

impl CrewLine {
    pub(super) fn new(words: String, cx: &mut App) -> Self {
        Self {
            state: LineState {
                since: crate::code::now_ms(),
                ..LineState::default()
            },
            words,
            focus: cx.focus_handle(),
        }
    }
}

/// Whether the crew sync keeps a line for `crew`: the lead's turn ended while sub-agents or subsessions live.
pub(super) fn keeps_line(crew: &Crew) -> bool {
    model::live_count(crew) > 0 && crew.lead().status != AgentStatus::Running
}

/// What a key does to the line.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Act {
    /// It moved the cursor, or closed the question or the group.
    Moved,
    /// Open or close the group.
    Toggle,
    /// Open row `n` in Background tasks.
    Open(usize),
    /// Stop row `n`.
    Stop(usize),
    /// Not the line's key.
    Pass,
}

/// The keys on the line, with `rows` rows listed: Enter or Space on the head opens or closes it, ↑ and ↓ walk the rows,
/// Enter opens a row, ⌫ or Delete stops it, and Esc closes the question first, then the group.
fn key(line: &mut LineState, key: &str, rows: usize) -> Act {
    key_on(&mut line.open, &mut line.asking, &mut line.cursor, key, rows)
}

fn key_on(open: &mut bool, asking: &mut bool, cursor: &mut Option<usize>, key: &str, rows: usize) -> Act {
    match key {
        "escape" if *asking => {
            *asking = false;
            Act::Moved
        }
        "escape" if *open => {
            *open = false;
            *cursor = None;
            Act::Moved
        }
        "enter" if *open && cursor.is_some_and(|at| at < rows) => Act::Open(cursor.unwrap()),
        "enter" | "space" if cursor.is_none() => Act::Toggle,
        "down" if *open && rows > 0 => {
            *cursor = Some(cursor.map_or(0, |at| (at + 1).min(rows - 1)));
            Act::Moved
        }
        "up" if *open && cursor.is_some() => {
            *cursor = cursor.and_then(|at| at.checked_sub(1));
            Act::Moved
        }
        "backspace" | "delete" if *open && cursor.is_some_and(|at| at < rows) => Act::Stop(cursor.unwrap()),
        _ => Act::Pass,
    }
}

/// Stop all's question: "Stop 1 agent?", "Stop 3 agents?".
pub(super) fn stop_question(live: usize) -> String {
    format!("Stop {live} agent{}?", if live == 1 { "" } else { "s" })
}

/// One row under the head: the canon's `AgentRow` for a sub-agent or subsession, and how to stop it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LineRow {
    /// Its node in the agent tree.
    pub id: String,
    /// Its call id, else its node id: what its arc and its row's motion are keyed by.
    pub key: SharedString,
    pub row: AgentRow,
    pub stop: Stop,
}

/// How a row stops.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Stop {
    /// A sub-agent's task: `wb_task_stop`, as the Agents tab stops one.
    Task(String),
    /// A subsession: `runs.stop`.
    Session(String),
    /// It cannot be stopped from here (ended, or its agent takes no task controls).
    No,
}

/// The rows: the lead's direct sub-agents and subsessions, the live ones in the order they started, then the ones that
/// ended since the line showed (`since`, ms) in the order they ended.
pub(super) fn line_rows(crew: &Crew, since: i64, caps: Option<&AgentCapabilities>) -> Vec<LineRow> {
    let mut live = vec![];
    let mut ended = vec![];
    for node in crew.children_of(crew.lead()) {
        if !matches!(node.kind, AgentKind::Subagent | AgentKind::Linked) {
            continue;
        }
        if node.status.is_live() {
            live.push(node);
        } else if node.ended_at.is_some_and(|at| at >= since) {
            ended.push(node);
        }
    }
    ended.sort_by_key(|node| node.ended_at);
    live.into_iter()
        .chain(ended)
        .map(|node| {
            let key = node.call_id.clone().unwrap_or_else(|| node.id.clone());
            let input = json!({"description": node.name.clone().unwrap_or_else(|| node.title.clone()), "subagent_type": node.role});
            let stop = match node.kind {
                _ if !node.status.is_live() => Stop::No,
                AgentKind::Linked => node
                    .id
                    .strip_prefix("session:")
                    .map_or(Stop::No, |id| Stop::Session(id.to_string())),
                _ => match &node.task_id {
                    Some(task) if crew_fold::controls_of(node, caps).stop.available => Stop::Task(task.clone()),
                    _ => Stop::No,
                },
            };
            LineRow {
                id: node.id.clone(),
                key: key.clone().into(),
                row: AgentRow::of(&key, &input, Some(node)),
                stop,
            }
        })
        .collect()
}

/// How tall the open rows are: the rows shown, the foot, and the padding.
fn rows_height(shown: usize) -> f32 {
    PAD_TOP + shown as f32 * ROW + FOOT + PAD_BOTTOM
}

/// A row arriving: it rises [`RISE`] px and fades in over `UI_LONG`, `delay` after the group opened.
fn arrive_after<E: IntoElement + Styled + 'static>(element: E, id: ElementId, delay: Duration) -> impl IntoElement {
    let length = delay + motion::UI_LONG;
    element.with_animation(id, Animation::new(length), move |element, delta| {
        let into = length.as_secs_f32() * delta - delay.as_secs_f32();
        let t = motion::ease_out((into / motion::UI_LONG.as_secs_f32()).clamp(0., 1.));
        element.opacity(t).relative().top(px(RISE * (1. - t)))
    })
}

impl Workspace {
    /// The line under the conversation while the lead waits on its sub-agents and subsessions: the crew ring, "Waiting
    /// on 3 sub-agents, one needs you" and the time since the earliest live one started; opened, the sub-agents under
    /// it. None when [`super::crew_status::crew_waits`] is not, once it has left.
    pub(in crate::workspace) fn render_crew_waiting(
        &self,
        working: bool,
        approval: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let View::Code(view) = &self.view else {
            return None;
        };
        let session = view.id.clone();
        let crew = self
            .crew()
            .filter(|crew| super::crew_status::crew_waits(crew, working, approval));
        let (agents, sessions) = crew.map_or((0, 0), model::live_split);
        let shown = crew.filter(|_| agents + sessions > 0);
        let words = shown.map(|crew| waiting_line(agents, sessions, crew.needs.len()));
        // The line leaves with a fade once its last agent ended; while the lead works again it gives way at once.
        let leaving_key = format!("crew-line-{session}");
        let phase = motion::presence_of_for(leaving_key, words.clone(), motion::UI_EXIT, cx)
            .filter(|_| !working || words.is_some());
        let entry = self.crew_lines.get(&session);
        let Some(crew) = shown else {
            return phase.map(|(_, words)| {
                motion::fade_out(
                    h_flex()
                        .h(px(HEAD))
                        .px(px(8.))
                        .gap(px(8.))
                        .text_sm()
                        .text_color(palette.muted)
                        .child(div().size(px(16.)).flex_none())
                        .child(words),
                    ElementId::Name(format!("crew-line-leaving-{session}").into()),
                )
                .into_any_element()
            });
        };
        let words = words.unwrap_or_default();
        // Until the crew sync or a click keeps its state, the line draws as a fresh one: closed.
        let line = entry.map(|entry| entry.state).unwrap_or_default();
        let caps = self
            .side
            .agents
            .as_ref()
            .and_then(|state| state.summary.as_ref())
            .and_then(|summary| summary.capabilities.as_deref());
        let rows = line_rows(crew, line.since, caps);
        let live = rows.iter().filter(|row| row.row.running()).count();
        let arcs: Vec<RingArc> = rows
            .iter()
            .map(|row| RingArc {
                key: row.key.clone(),
                mark: row.row.mark(),
            })
            .collect();
        let since = model::live_since(crew)
            .map(|since| elapsed_clock(Duration::from_millis((crate::code::now_ms() - since).max(0) as u64)));
        let head = self.render_crew_head(&session, &line, &words, since, &arcs, live, palette, cx);
        let open = line.open;
        let closing = !open
            && line
                .closed_at
                .is_some_and(|at| at.elapsed() < motion::UI_EXIT && !cx.reduce_motion());
        let (shown_rows, more) = group_split(rows.len());
        let body = (open || closing).then(|| self.render_crew_rows(&session, &line, &rows, more, palette, cx));
        let height = if open || closing { rows_height(shown_rows) } else { 0. };
        let fill = if open { 1. } else { 0. };
        let raised = palette.raised;
        let edge = palette.border;
        let focus_ring = palette.focus_ring();
        Some(
            v_flex()
                .id(SharedString::from(format!("crew-line-{session}")))
                .debug_selector(|| "crew-line".into())
                // Out 8 px each side, so the ring and the words line up with the transcript's text.
                .mx(px(-8.))
                .rounded(px(14.))
                .border_1()
                .when_some(entry, |card, entry| {
                    card.track_focus(&entry.focus)
                        .focus_visible(move |style| style.shadow(vec![focus_ring.clone()]))
                })
                .on_key_down(cx.listener({
                    let session = session.clone();
                    move |this, event: &KeyDownEvent, window, cx| {
                        if this.crew_line_key(&session, event.keystroke.key.as_str(), window, cx) {
                            cx.stop_propagation();
                        }
                    }
                }))
                .child(head)
                .child(div().w_full().overflow_hidden().children(body).with_tween(
                    ElementId::Name(format!("crew-line-height-{session}").into()),
                    height,
                    Tween::new(motion::COLLAPSE, motion::ease_out),
                    |rows, value| rows.h(px(value)),
                ))
                .with_tween(
                    ElementId::Name(format!("crew-line-fill-{session}").into()),
                    fill,
                    Tween::new(motion::COLLAPSE, motion::ease_out),
                    move |card, value| {
                        card.bg(raised.opacity(raised.a * value))
                            .border_color(edge.opacity(edge.a * value))
                    },
                )
                .into_any_element(),
        )
    }

    /// After each crew read: keep a line while the lead waits on live sub-agents, note when its words change, and drop
    /// it when it goes away, so the next one starts closed.
    pub(super) fn sync_crew_line(&mut self, cx: &mut Context<Self>) {
        let View::Code(view) = &self.view else {
            return;
        };
        let session = view.id.clone();
        let Some(crew) = self.crew() else {
            return;
        };
        if !keeps_line(crew) {
            self.crew_lines.remove(&session);
            return;
        }
        let (agents, sessions) = model::live_split(crew);
        let words = waiting_line(agents, sessions, crew.needs.len());
        match self.crew_lines.get_mut(&session) {
            Some(line) if line.words != words => {
                line.words = words;
                line.state.retitled = Some(Instant::now());
            }
            Some(_) => {}
            None => {
                let line = CrewLine::new(words, cx);
                self.crew_lines.insert(session, line);
            }
        }
    }

    /// Session `id`'s line, kept from now on if it was not yet.
    fn crew_line_mut(&mut self, id: &str, cx: &mut Context<Self>) -> Option<&mut CrewLine> {
        if !self.crew_lines.contains_key(id) {
            let crew = self.crew()?;
            let (agents, sessions) = model::live_split(crew);
            let words = waiting_line(agents, sessions, crew.needs.len());
            let line = CrewLine::new(words, cx);
            self.crew_lines.insert(id.to_string(), line);
        }
        self.crew_lines.get_mut(id)
    }

    /// The head: the ring, the words, the clock and the chevron; open, Stop all (or its question) at its end.
    #[allow(clippy::too_many_arguments)]
    fn render_crew_head(
        &self,
        session: &str,
        line: &LineState,
        words: &str,
        since: Option<String>,
        arcs: &[RingArc],
        live: usize,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = line.open;
        let chevron = div()
            .flex_none()
            .size(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .child(glyph(Lucide::ChevronDown, palette.icon).size(px(14.)).with_tween(
                ElementId::Name(format!("crew-line-chevron-turn-{session}").into()),
                if open { 0.5 } else { 0. },
                Tween::new(motion::COLLAPSE, motion::ease_out),
                |icon, turn| icon.transform(Transformation::rotate(percentage(turn))),
            ));
        let chevron = motion::fade_to(
            chevron,
            ElementId::Name(format!("crew-line-chevron-{session}").into()),
            if open || line.hover { 1. } else { 0. },
        );
        let words_el = motion::retitle(
            div().min_w(px(0.)).truncate().child(words.to_string()),
            words,
            line.retitled,
        );
        let end = (open && live > 0).then(|| {
            if line.asking {
                let cancel = {
                    let session = session.to_string();
                    ghost("crew-line-cancel", "Cancel", palette).on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.crew_line_ask(&session, false, window, cx);
                    }))
                };
                let stop = {
                    let session = session.to_string();
                    ghost("crew-line-stop-yes", "Stop", palette)
                        .text_color(palette.destructive)
                        .border_1()
                        .border_color(palette.border)
                        .hover(|style| style.bg(palette.hover).text_color(palette.destructive))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.crew_line_stop_all(&session, window, cx);
                        }))
                };
                motion::arrive(
                    h_flex()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(palette.foreground)
                                .child(stop_question(live)),
                        )
                        .child(cancel)
                        .child(stop),
                    ElementId::NamedInteger("crew-line-ask".into(), line.asked as u64),
                    RISE,
                )
                .into_any_element()
            } else {
                let session = session.to_string();
                ghost("crew-line-stop-all", "Stop all", palette)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.crew_line_ask(&session, true, window, cx);
                    }))
                    .into_any_element()
            }
        });
        let toggle = session.to_string();
        let hover = session.to_string();
        h_flex()
            .id("crew-line-head")
            .debug_selector(|| "crew-line-head".into())
            .relative()
            .w_full()
            .h(px(HEAD))
            .px(px(8.))
            .gap(px(8.))
            .rounded(px(8.))
            .text_sm()
            .text_color(palette.muted)
            .cursor_pointer()
            .when(!open, |head| {
                head.child(motion::hover_fill(
                    ElementId::Name(format!("crew-line-hover-{session}").into()),
                    palette.hover,
                    8.,
                ))
                .tooltip(|window, cx| Tooltip::new("Show sub-agents").build(window, cx))
            })
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if let Some(line) = this.crew_line_mut(&hover, cx)
                    && line.state.hover != *hovered
                {
                    line.state.hover = *hovered;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.crew_line_toggle(&toggle, window, cx)))
            .child(motion::crew_ring(format!("crew-ring-{session}"), arcs, palette))
            .child(words_el)
            .children(since.map(|since| {
                div()
                    .flex_none()
                    .font_features(super::rows::tabular())
                    .text_color(palette.faint)
                    .child(format!("· {since}"))
            }))
            .child(chevron)
            .child(div().flex_1())
            .children(end)
            .into_any_element()
    }

    /// The rows under the head, then the foot.
    fn render_crew_rows(
        &self,
        session: &str,
        line: &LineState,
        rows: &[LineRow],
        more: usize,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = crate::code::now_ms();
        let closing = !line.open;
        let body = rows
            .iter()
            .take(group_split(rows.len()).0)
            .enumerate()
            .map(|(ix, item)| {
                let row = &item.row;
                let live = row.running();
                let name = if row.title.is_empty() {
                    "Sub-agent".to_string()
                } else {
                    row.title.clone()
                };
                let cursor = line.cursor == Some(ix);
                let hovered = line.hover_row == Some(ix);
                let mark = motion::fade_in(
                    div().flex_none().size(px(16.)).child(mark_view(row.mark(), palette)),
                    ElementId::Name(format!("crew-line-mark-{}-{:?}", item.key, row.mark()).into()),
                );
                let now_line: AnyElement = if row.mark() == Mark::Running {
                    motion::shimmer(
                        format!("crew-line-now-{}", item.key),
                        row.now_line(),
                        palette.text_3(),
                        palette.foreground,
                    )
                    .into_any_element()
                } else {
                    div().child(row.now_line()).into_any_element()
                };
                let action: Option<AnyElement> = if row.mark() == Mark::Needs {
                    Some(
                        div()
                            .id(("crew-line-review", ix))
                            .flex_none()
                            .h(px(24.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .rounded(px(8.))
                            .bg(palette.selected)
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.foreground)
                            .cursor_pointer()
                            .hover(|style| style.bg(palette.thumb))
                            .child("Review")
                            .on_click(cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.answer_in_conversation(window, cx);
                            }))
                            .into_any_element(),
                    )
                } else if live && item.stop != Stop::No {
                    let tip = format!("Stop {name}");
                    let session = session.to_string();
                    let stop = item.stop.clone();
                    Some(
                        motion::fade_to(
                            div()
                                .id(("crew-line-stop", ix))
                                .flex_none()
                                .size(px(22.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.))
                                .cursor_pointer()
                                .hover(|style| style.bg(palette.selected))
                                .child(div().size(px(8.)).rounded(px(1.5)).bg(palette.text_2()))
                                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.crew_line_stop(&session, &stop, cx);
                                })),
                            ElementId::Name(format!("crew-line-stop-fade-{}", item.key).into()),
                            if hovered || cursor { 1. } else { 0. },
                        )
                        .into_any_element(),
                    )
                } else {
                    None
                };
                let id = item.id.clone();
                let hover = session.to_string();
                let element = h_flex()
                    .id(("crew-line-row", ix))
                    .relative()
                    .w_full()
                    .h(px(ROW))
                    .gap(px(8.))
                    .px(px(8.))
                    .rounded(px(8.))
                    .text_size(px(12.5))
                    .cursor_pointer()
                    .when(cursor, |row| row.bg(palette.hover))
                    .child(motion::hover_fill(
                        ElementId::Name(format!("crew-line-row-hover-{}", item.key).into()),
                        palette.hover,
                        8.,
                    ))
                    .child(mark)
                    .child(
                        div()
                            .w(px(170.))
                            .flex_none()
                            .truncate()
                            .when(live, |name| {
                                name.font_weight(FontWeight::MEDIUM).text_color(palette.foreground)
                            })
                            .when(!live, |name| name.text_color(palette.text_3()))
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .w(px(84.))
                            .flex_none()
                            .truncate()
                            .text_color(if live { palette.text_2() } else { palette.text_3() })
                            .child(row.model.clone().unwrap_or_default()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .text_color(palette.text_2())
                            .child(now_line),
                    )
                    .child(
                        div()
                            .w(px(48.))
                            .flex_none()
                            .text_right()
                            .font_family(crate::pages::ui::MONO)
                            .text_size(px(11.5))
                            .font_features(super::rows::tabular())
                            .text_color(palette.text_3())
                            .child(row.time_label(now).unwrap_or_else(|| "–".into())),
                    )
                    .child(h_flex().w(px(64.)).flex_none().justify_end().children(action))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if let Some(line) = this.crew_lines.get_mut(&hover).map(|line| &mut line.state) {
                            let next = if *hovered {
                                Some(ix)
                            } else if line.hover_row == Some(ix) {
                                None
                            } else {
                                line.hover_row
                            };
                            if line.hover_row != next {
                                line.hover_row = next;
                                cx.notify();
                            }
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.inspect_subagent(id.clone(), window, cx);
                    }));
                if closing {
                    // Closing: the rows fade together, then the height folds.
                    motion::fade_out(
                        element,
                        ElementId::Name(format!("crew-line-row-out-{}-{}", line.opening, item.key).into()),
                    )
                    .into_any_element()
                } else {
                    arrive_after(
                        element,
                        ElementId::Name(format!("crew-line-row-in-{}-{}", line.opening, item.key).into()),
                        STAGGER * ix as u32,
                    )
                    .into_any_element()
                }
            });
        let foot_words = if more > 0 {
            more_line(more)
        } else {
            "Open Background tasks".to_string()
        };
        let foot = h_flex()
            .id("crew-line-foot")
            .h(px(FOOT))
            .px(px(8.))
            .justify_end()
            .gap(px(4.))
            .text_size(px(12.))
            .text_color(palette.text_3())
            .cursor_pointer()
            .hover(|style| style.text_color(palette.text_2()))
            .child(foot_words)
            .child(
                div()
                    .font_family(crate::pages::ui::MONO)
                    .text_size(px(11.))
                    .child(crate::key_bindings::label(Tool::Agents.shortcut_id())),
            )
            .on_click(cx.listener(|this, _, window, cx| this.pick_tool(Tool::Agents, window, cx)));
        v_flex()
            .w_full()
            .pt(px(PAD_TOP))
            .pb(px(PAD_BOTTOM))
            .children(body)
            .child(foot)
            .into_any_element()
    }

    /// Open or close session `id`'s line.
    pub(in crate::workspace) fn crew_line_toggle(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(line) = self.crew_line_mut(id, cx) else {
            return;
        };
        let focus = line.focus.clone();
        let state = &mut line.state;
        state.open = !state.open;
        state.asking = false;
        state.cursor = None;
        if state.open {
            state.opening += 1;
            state.closed_at = None;
        } else {
            closed(state, cx);
        }
        focus.focus(window, cx);
        cx.notify();
    }

    /// Stop all asks (`ask`), or Cancel puts it back.
    fn crew_line_ask(&mut self, id: &str, ask: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(line) = self.crew_lines.get_mut(id) {
            line.state.asking = ask;
            if ask {
                line.state.asked += 1;
            }
            line.focus.clone().focus(window, cx);
            cx.notify();
        }
    }

    /// A key on session `id`'s line; true when the line took it.
    pub(super) fn crew_line_key(
        &mut self,
        id: &str,
        pressed: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(crew) = self.crew() else {
            return false;
        };
        let caps = self
            .side
            .agents
            .as_ref()
            .and_then(|state| state.summary.as_ref())
            .and_then(|summary| summary.capabilities.as_deref());
        let Some(since) = self.crew_lines.get(id).map(|line| line.state.since) else {
            return false;
        };
        let rows = line_rows(crew, since, caps);
        let shown = group_split(rows.len()).0;
        let Some(line) = self.crew_lines.get_mut(id).map(|line| &mut line.state) else {
            return false;
        };
        let opening = line.open;
        match key(line, pressed, shown) {
            Act::Pass => return false,
            Act::Moved => {
                if opening && !line.open {
                    closed(line, cx);
                }
            }
            Act::Toggle => {
                self.crew_line_toggle(id, window, cx);
                if let Some(line) = self.crew_lines.get_mut(id)
                    && line.state.open
                    && shown > 0
                {
                    line.state.cursor = Some(0);
                }
            }
            Act::Open(ix) => self.inspect_subagent(rows[ix].id.clone(), window, cx),
            Act::Stop(ix) => self.crew_line_stop(id, &rows[ix].stop, cx),
        }
        cx.notify();
        true
    }

    /// Stop one row: a sub-agent's task as the Agents tab does, a subsession as its own Stop does. It does not ask.
    fn crew_line_stop(&mut self, session: &str, stop: &Stop, cx: &mut Context<Self>) {
        match stop {
            Stop::Task(task) => {
                self.agent_action("wb_task_stop", json!({"threadId": session, "taskId": task}), false, cx);
            }
            Stop::Session(id) => {
                if let Some(runs) = self.runs(id) {
                    runs.stop(id.clone());
                }
            }
            Stop::No => {}
        }
        cx.notify();
    }

    /// Stop every live agent and subsession: the tree the crew line's Stop stops (`crew_line.rs`).
    fn crew_line_stop_all(&mut self, session: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(runs) = self.runs(session) {
            runs.stop(session.to_string());
        }
        if let Some(line) = self.crew_lines.get_mut(session) {
            line.state.asking = false;
            line.focus.clone().focus(window, cx);
        }
        if let Some(state) = &mut self.side.agents {
            state.next = Instant::now();
        }
        cx.notify();
    }
}

/// The group just closed: its rows fade over `UI_EXIT`, then a frame folds the height.
fn closed(line: &mut LineState, cx: &mut Context<Workspace>) {
    line.closed_at = Some(Instant::now());
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(motion::UI_EXIT).await;
        if this.update(cx, |_, cx| cx.notify()).is_err() {
            log::debug!("the window closed before the crew line folded");
        }
    })
    .detach();
}

/// A ghost button in the head: 13 px, `text-2`, the hover fill under the pointer.
fn ghost(id: &'static str, label: &'static str, palette: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(px(24.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(px(8.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.text_2())
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover).text_color(palette.foreground))
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::{Act, key_on, stop_question};

    struct Line {
        open: bool,
        asking: bool,
        cursor: Option<usize>,
    }

    impl Line {
        fn press(&mut self, key: &str, rows: usize) -> Act {
            key_on(&mut self.open, &mut self.asking, &mut self.cursor, key, rows)
        }
    }

    #[test]
    fn stop_all_asks_for_one_or_many() {
        assert_eq!(stop_question(1), "Stop 1 agent?");
        assert_eq!(stop_question(3), "Stop 3 agents?");
    }

    #[test]
    fn enter_or_space_on_the_head_toggles_the_group() {
        let mut line = Line {
            open: false,
            asking: false,
            cursor: None,
        };
        assert_eq!(line.press("enter", 3), Act::Toggle);
        assert_eq!(line.press("space", 3), Act::Toggle);
        // Closed, the arrows and Delete are not the line's.
        assert_eq!(line.press("down", 3), Act::Pass);
        assert_eq!(line.press("backspace", 3), Act::Pass);
        assert_eq!(line.press("escape", 3), Act::Pass);
    }

    #[test]
    fn the_arrows_walk_the_rows_and_enter_opens_one() {
        let mut line = Line {
            open: true,
            asking: false,
            cursor: None,
        };
        assert_eq!(line.press("down", 3), Act::Moved);
        assert_eq!(line.cursor, Some(0));
        line.press("down", 3);
        line.press("down", 3);
        line.press("down", 3);
        assert_eq!(line.cursor, Some(2), "the last row holds");
        assert_eq!(line.press("enter", 3), Act::Open(2));
        assert_eq!(line.press("backspace", 3), Act::Stop(2));
        assert_eq!(line.press("delete", 3), Act::Stop(2));
        line.press("up", 3);
        line.press("up", 3);
        line.press("up", 3);
        assert_eq!(line.cursor, None, "up from the first row is the head");
        assert_eq!(line.press("enter", 3), Act::Toggle);
    }

    #[test]
    fn escape_closes_the_question_then_the_group() {
        let mut line = Line {
            open: true,
            asking: true,
            cursor: Some(1),
        };
        assert_eq!(line.press("escape", 3), Act::Moved);
        assert!(!line.asking && line.open);
        assert_eq!(line.press("escape", 3), Act::Moved);
        assert!(!line.open);
        assert_eq!(line.cursor, None);
        assert_eq!(line.press("escape", 3), Act::Pass);
    }
}
