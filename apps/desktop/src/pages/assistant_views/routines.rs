//! Routines: what the Assistant runs for the person on a schedule. The sidebar has a row for each; a row opens this
//! view on it.
//!
//! - The list: each routine with its next run, Paused, or "Last run failed". The selected one opens beside it: when it
//!   runs, when it runs next, the words that made it, and its runs, newest first. A done run shows the Assistant's
//!   answer, a run that found nothing says "Nothing new", and a failed run says why.
//!
//! The strict reads and the words are `nexus_desktop_core::agent_routines`'. An agent API without routines (404, or
//! 503 `routines_off`) says they are not on yet.

use std::collections::HashMap;

use gpui_kit::component::text::TextViewState;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::{Ctx, palette};
use super::{Moves, Reply, RoutinesNoted, call, card, frame, problem, quiet};
use crate::agent::Call;
use crate::palette::Palette;
use nexus_desktop_core::agent::Problem;
use nexus_desktop_core::agent_routines::{self as words, Detail, Outcome, Read, Routine};

enum State {
    Loading,
    /// The agent API keeps no routines.
    Off,
    Ready(Vec<Routine>),
    Failed(Problem),
}

pub struct RoutinesPage {
    ctx: Ctx,
    moves: Moves,
    state: State,
    /// The routine open beside the list, by id, and its runs once read.
    selected: Option<String>,
    detail: Option<Detail>,
    /// A done run's answer laid out as Markdown, by its place in the runs.
    answers: HashMap<usize, Entity<TextViewState>>,
    _read: Task<()>,
    _detail: Option<Task<()>>,
}

/// The view, open on `routine` when it is one of the list.
pub fn build(
    ctx: Ctx,
    moves: Moves,
    routine: Option<String>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<RoutinesPage> {
    cx.new(|cx| {
        let read = call(&ctx, Call::routines(), window, cx, RoutinesPage::read);
        RoutinesPage {
            ctx,
            moves,
            state: State::Loading,
            selected: routine,
            detail: None,
            answers: HashMap::new(),
            _read: read,
            _detail: None,
        }
    })
}

impl RoutinesPage {
    fn read(&mut self, reply: Reply, window: &mut Window, cx: &mut Context<Self>) {
        self.state = match words::list_read(reply.status, reply.body.as_ref()) {
            Read::Ok((routines, _)) => State::Ready(routines),
            Read::Off => State::Off,
            Read::Failed { status, .. } => {
                State::Failed(nexus_desktop_core::agent::problem_of(status, reply.body.as_ref()))
            }
        };
        if let State::Ready(routines) = &self.state {
            self.note(RoutinesNoted::Listed(routines.clone()), window, cx);
        } else if matches!(self.state, State::Off) {
            self.note(RoutinesNoted::Listed(Vec::new()), window, cx);
        }
        // The routine it opened on, else the first.
        let open = self
            .selected
            .clone()
            .filter(|id| self.routines().iter().any(|routine| &routine.id == id))
            .or_else(|| self.routines().first().map(|routine| routine.id.clone()));
        match open {
            Some(id) => self.select(&id, window, cx),
            None => self.selected = None,
        }
    }

    fn note(&self, noted: RoutinesNoted, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.moves.routines.clone() {
            note(noted, window, cx);
        }
    }

    /// Open one routine beside the list, and read its runs.
    pub fn select(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(id.to_string());
        self.detail = None;
        self.answers.clear();
        self.note(RoutinesNoted::Opened(Some(id.to_string())), window, cx);
        let Some(made) = Call::routine(id) else { return };
        let wanted = id.to_string();
        self._detail = Some(call(&self.ctx, made, window, cx, move |page, reply, _, cx| {
            if page.selected.as_deref() == Some(wanted.as_str())
                && let Read::Ok(detail) = words::detail_read(reply.status, reply.body.as_ref())
            {
                page.set_detail(detail, cx);
            }
        }));
    }

    /// The runs are read: each done run's answer is laid out once, here, not in `render`.
    fn set_detail(&mut self, detail: Detail, cx: &mut Context<Self>) {
        self.answers = detail
            .runs
            .iter()
            .enumerate()
            .filter(|(_, run)| run.outcome == Outcome::Done && run.text.is_some())
            .map(|(ix, run)| {
                let text = words::run_text(run);
                (ix, cx.new(|cx| TextViewState::markdown(&text, cx)))
            })
            .collect();
        self.detail = Some(detail);
    }

    fn routines(&self) -> &[Routine] {
        match &self.state {
            State::Ready(routines) => routines,
            _ => &[],
        }
    }

    fn current(&self) -> Option<&Routine> {
        let id = self.selected.as_deref()?;
        self.routines().iter().find(|routine| routine.id == id)
    }

    #[cfg(test)]
    pub fn ids(&self) -> Vec<String> {
        self.routines().iter().map(|routine| routine.id.clone()).collect()
    }

    #[cfg(test)]
    pub fn is_off(&self) -> bool {
        matches!(self.state, State::Off)
    }

    #[cfg(test)]
    pub fn runs(&self) -> Option<Vec<String>> {
        self.detail
            .as_ref()
            .map(|detail| detail.runs.iter().map(words::run_text).collect())
    }
}

fn fact(label: &'static str, value: String, palette: Palette) -> Div {
    h_flex()
        .w_full()
        .gap(px(16.))
        .child(
            div()
                .w(px(84.))
                .flex_none()
                .text_size(px(13.))
                .text_color(palette.faint)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(px(13.))
                .text_color(palette.foreground)
                .child(value),
        )
}

impl Render for RoutinesPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette(cx);
        let (outer, mut page) = frame(
            "assistant-routines",
            "Routines",
            "A routine runs a prompt for you on a schedule. Each run’s result stays here to read.",
            960.,
            palette,
        );
        match &self.state {
            State::Loading => {
                return div()
                    .size_full()
                    .child(outer.child(page.child(quiet("Loading your routines…", palette))));
            }
            State::Off => {
                return div()
                    .size_full()
                    .child(outer.child(page.child(quiet("Routines are not on for this Nexus yet.", palette))));
            }
            State::Failed(failed) => {
                return div()
                    .size_full()
                    .child(outer.child(page.child(problem(failed, palette))));
            }
            State::Ready(_) => {}
        }
        if self.routines().is_empty() {
            page = page.child(quiet(
                "No routines yet. Ask Nexus to do something on a schedule, such as “every morning, summarize what my PRs need”. It proposes a routine, and nothing runs until you press Keep.",
                palette,
            ));
            return div().size_full().child(outer.child(page));
        }
        let mut list = v_flex().w(px(300.)).flex_none().gap(px(6.));
        for (ix, (routine, row)) in self.routines().iter().zip(words::rows(self.routines())).enumerate() {
            let on = self.selected.as_deref() == Some(routine.id.as_str());
            let id = routine.id.clone();
            list = list.child(
                v_flex()
                    .id(("routine-row", ix))
                    .gap(px(2.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(if on { palette.strong } else { palette.border })
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover))
                    .on_click(cx.listener(move |page, _, window, cx| page.select(&id, window, cx)))
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(palette.strong)
                            .child(format!("↻ {}", row.title)),
                    )
                    .children(row.trail.map(|trail| {
                        div()
                            .text_size(px(12.))
                            .text_color(if row.failed { palette.destructive } else { palette.muted })
                            .child(trail)
                    })),
            );
        }
        let mut body = h_flex().w_full().items_start().gap(px(16.)).child(list);
        if let Some(routine) = self.current() {
            body = body.child(self.detail_card(routine, palette));
        }
        div().size_full().child(outer.child(page.child(body)))
    }
}

impl RoutinesPage {
    fn detail_card(&self, routine: &Routine, palette: Palette) -> Div {
        let next = if routine.paused {
            "Paused".to_string()
        } else {
            routine
                .next_run_at
                .as_deref()
                .and_then(|at| words::next_run_label(at, &chrono::Local::now()))
                .unwrap_or_else(|| "Not scheduled".into())
        };
        let mut card = card(palette)
            .flex_1()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(15.))
                    .text_color(palette.strong)
                    .child(format!("↻ {}", routine.title)),
            )
            .child(fact("Runs", words::schedule_text(&routine.schedule), palette))
            .child(fact("Next", next, palette))
            .child(fact("Does", routine.prompt.clone(), palette))
            .child(fact("Why", format!("You said “{}”.", routine.said), palette))
            .child(div().text_size(px(13.)).text_color(palette.muted).child("Runs"));
        match &self.detail {
            Some(detail) if !detail.runs.is_empty() => {
                let zone = chrono::Local;
                for (ix, run) in detail.runs.iter().enumerate() {
                    let result: AnyElement = match (run.outcome, self.answers.get(&ix)) {
                        (Outcome::Done, Some(view)) => {
                            crate::workspace::prose(crate::external_link::text_view(view).selectable(true), palette)
                                .into_any_element()
                        }
                        (outcome, _) => div()
                            .text_size(px(13.5))
                            .text_color(if outcome == Outcome::Failed {
                                palette.destructive
                            } else {
                                palette.foreground
                            })
                            .child(words::run_text(run))
                            .into_any_element(),
                    };
                    card = card.child(
                        v_flex()
                            .id(("routine-run", ix))
                            .gap(px(4.))
                            .pt(px(10.))
                            .border_t_1()
                            .border_color(palette.border)
                            .child(quiet(words::run_meta(run, &zone), palette).text_size(px(12.)))
                            .child(result),
                    );
                }
            }
            Some(_) => card = card.child(quiet("It has not run yet.", palette)),
            None => card = card.child(quiet("Reading its runs…", palette)),
        }
        card
    }
}
