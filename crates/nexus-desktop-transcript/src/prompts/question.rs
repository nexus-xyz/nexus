//! The agent's questions (`question.tsx`): one at a time with a tab for each and a review when there are several, each
//! with its options under number keys and a field for your own answer. [`QuestionDraft`] keeps what the person picked;
//! the app owns the fields, draws the card and does what a click says ([`QuestionAct`]).

use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::card_buttons::{answer_button, card, card_head};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::receipt_row::receipt_row;

use super::fitted;
use crate::agent_questions::{Question, next_step, question_values};

/// How many questions one request carries at most (Claude Code's limit): one answer field each.
pub const QUESTIONS: usize = 4;
/// What a skipped question tells the agent (`question.tsx`).
pub const SKIPPED: &str = "The person skipped the question.";

/// What a person picked so far.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QuestionDraft {
    /// The options picked, by question.
    pub picked: HashMap<String, Vec<String>>,
    /// The questions answered (also) with their own words.
    pub custom: HashMap<String, bool>,
    /// The question on the card when there are several; `questions.len()` is the review.
    pub step: usize,
}

/// What a click or a key on the card does. Each number is a question's place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionAct {
    Pick(usize, String),
    /// Answer with your own words.
    Own(usize),
    /// Put the keys in the field for your own words.
    Write(usize),
    Step(usize),
    /// To the next question with no answer, or to the review.
    Next(usize),
    Skip,
    Submit,
}

impl QuestionDraft {
    /// Pick or unpick an option. True when the card goes on by itself: a single choice does, a multiple choice waits
    /// for Next.
    pub fn pick(&mut self, question: &Question, label: String) -> bool {
        let key = question.key().to_string();
        let picked = self.picked.entry(key.clone()).or_default();
        if !question.multi {
            *picked = vec![label];
            self.custom.insert(key, false);
            return true;
        }
        match picked.iter().position(|one| *one == label) {
            Some(at) => {
                picked.remove(at);
            }
            None => picked.push(label),
        }
        false
    }

    /// Pick the question's own answer (`typed`), or toggle it for a question with many answers.
    pub fn own(&mut self, question: &Question, typed: bool) {
        let custom = self.custom.entry(question.key().to_string()).or_default();
        *custom = typed || !question.multi || !*custom;
    }

    /// Each question's answer as picked and `typed` now.
    pub fn values(&self, questions: &[Question], typed: impl Fn(usize) -> String) -> Vec<Vec<String>> {
        let value = |(ix, question): (usize, &Question)| {
            let key = question.key();
            let picked = self.picked.get(key).map(Vec::as_slice).unwrap_or(&[]);
            let custom = self.custom.get(key).copied().unwrap_or(false);
            question_values(question, picked, custom, &typed(ix))
        };
        questions.iter().enumerate().map(value).collect()
    }

    /// The step on the card, within `count` questions and their review.
    pub fn step(&self, count: usize) -> usize {
        if count > 1 { self.step.min(count) } else { 0 }
    }

    /// Where Next goes from question `from`. None for a request with one question: there is nowhere to go.
    pub fn next(values: &[Vec<String>], from: usize) -> Option<usize> {
        (values.len() > 1).then(|| next_step(values, from))
    }

    /// Enter on the card: the next step once this one has an answer, and from the review it submits.
    pub fn enter(&self, values: &[Vec<String>]) -> Option<QuestionAct> {
        let step = self.step(values.len());
        if values.len() < 2 || step >= values.len() {
            return Some(QuestionAct::Submit);
        }
        (!values[step].is_empty()).then_some(QuestionAct::Next(step))
    }

    /// A plain key while no text field has it: a number picks that option (the one after the options writes your own),
    /// Enter goes on, Left and Right move between steps. None: the key is not the card's. The inner None: it is, and
    /// nothing happens.
    pub fn key(&self, key: &str, questions: &[Question], values: &[Vec<String>]) -> Option<Option<QuestionAct>> {
        let step = self.step(questions.len());
        match key {
            "enter" => return Some(self.enter(values)),
            "left" if questions.len() > 1 => return Some(Some(QuestionAct::Step(step.saturating_sub(1)))),
            "right" if questions.len() > 1 => return Some(Some(QuestionAct::Step(step + 1))),
            _ => {}
        }
        let question = questions.get(step)?;
        let n = key.parse::<usize>().ok().filter(|n| *n >= 1)?;
        if let Some((label, _)) = question.options.get(n - 1) {
            return Some(Some(QuestionAct::Pick(step, label.clone())));
        }
        (n == question.options.len() + 1 && step < QUESTIONS).then_some(Some(QuestionAct::Write(step)))
    }
}

/// What the card shows.
pub struct QuestionCard<'a> {
    /// Who asks.
    pub name: &'a str,
    pub questions: &'a [Question],
    pub values: &'a [Vec<String>],
    pub draft: &'a QuestionDraft,
    /// Each question's field for your own answer, by its place.
    pub others: &'a [Entity<InputState>],
    /// The agent waits for the answer.
    pub waits: bool,
    pub focus: &'a FocusHandle,
    /// Why the last answer failed.
    pub problem: AnyElement,
    /// The tallest the card may be. The options scroll in it, and the answers stay in view.
    pub room: f32,
}

pub type OnQuestion = Rc<dyn Fn(QuestionAct, &mut Window, &mut App)>;

pub fn question_card(card_: QuestionCard<'_>, on: &OnQuestion, palette: Palette) -> AnyElement {
    let QuestionCard {
        name,
        questions,
        values,
        draft,
        others,
        waits,
        focus,
        problem,
        room,
    } = card_;
    let click = |act: QuestionAct| {
        let on = on.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| on(act.clone(), window, cx)
    };
    let answered = values.iter().filter(|values| !values.is_empty()).count();
    let complete = !questions.is_empty() && answered == questions.len();
    let stepped = questions.len() > 1;
    let step = draft.step(questions.len());
    let reviewing = stepped && step == questions.len();
    let title = if stepped {
        tr("{name} has {count} questions")
            .replace("{name}", name)
            .replace("{count}", &questions.len().to_string())
    } else {
        tr("{name} has a question").replace("{name}", name)
    };
    let field = questions.get(step).filter(|_| !reviewing).map(|question| {
        let qx = step;
        let key = question.key();
        let picked = draft.picked.get(key).cloned().unwrap_or_default();
        let custom = draft.custom.get(key).copied().unwrap_or(false);
        let options = question.options.iter().enumerate().map(|(ox, (label, description))| {
            let on = picked.contains(label) && (question.multi || !custom);
            h_flex()
                .id(SharedString::from(format!("question-{qx}-{ox}")))
                .debug_selector(move || format!("question-{qx}-{ox}"))
                .w_full()
                .items_start()
                .gap(px(10.))
                .px(px(10.))
                .py(px(7.))
                .rounded(px(8.))
                .cursor_pointer()
                .map(|row| {
                    if on {
                        row.bg(palette.selected).border_1().border_color(palette.border)
                    } else {
                        row.bg(palette.hover)
                    }
                })
                .hover(|style| style.bg(palette.selected))
                .on_click(click(QuestionAct::Pick(qx, label.clone())))
                .child(keycap(ox + 1, on, question.multi, palette))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(0.))
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::MEDIUM)
                                .child(label.clone()),
                        )
                        .when_some(
                            description.clone().filter(|words| !words.is_empty()),
                            |column, description| {
                                column.child(div().text_size(px(12.5)).text_color(palette.muted).child(description))
                            },
                        ),
                )
        });
        let other = h_flex()
            .w_full()
            .items_center()
            .gap(px(10.))
            .px(px(10.))
            .py(px(4.))
            .rounded(px(8.))
            .bg(palette.hover)
            .child(
                div()
                    .id(SharedString::from(format!("question-{qx}-own")))
                    .cursor_pointer()
                    .on_click(click(QuestionAct::Own(qx)))
                    .child(keycap(question.options.len() + 1, custom, question.multi, palette)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(px(13.))
                    .when_some(others.get(qx), |field, other| {
                        field.child(Input::new(other).appearance(false))
                    }),
            );
        v_flex()
            .w_full()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(question.question.clone()),
            )
            .when(question.multi, |column| {
                column.child(
                    div()
                        .mt(px(-4.))
                        .text_size(px(12.))
                        .text_color(palette.muted)
                        .child(tr("Choose one or more.")),
                )
            })
            .children(options)
            .when(qx < QUESTIONS, |column| column.child(other))
    });
    let tabs = stepped.then(|| {
        let tab = |id: SharedString, ix: usize, label: String, done: bool, on: bool| {
            h_flex()
                .id(id)
                .flex_none()
                .max_w(px(180.))
                .gap(px(6.))
                .pl(px(4.))
                .pr(px(10.))
                .py(px(3.))
                .rounded_full()
                .text_size(px(12.))
                .cursor_pointer()
                .text_color(if on { palette.foreground } else { palette.muted })
                .when(on, |tab| {
                    tab.bg(palette.selected).border_1().border_color(palette.border)
                })
                .hover(|style| style.bg(palette.hover).text_color(palette.foreground))
                .on_click(click(QuestionAct::Step(ix)))
                .child(step_mark(ix, done, ix == questions.len(), palette))
                .child(div().truncate().child(label))
        };
        let mut row = h_flex().w_full().flex_wrap().gap(px(4.));
        for (ix, question) in questions.iter().enumerate() {
            let label = question
                .header
                .clone()
                .unwrap_or_else(|| tr("Question {number}").replace("{number}", &(ix + 1).to_string()));
            row = row.child(tab(
                SharedString::from(format!("question-tab-{ix}")),
                ix,
                label,
                !values[ix].is_empty(),
                ix == step,
            ));
        }
        row.child(tab(
            "question-tab-review".into(),
            questions.len(),
            tr("Review").to_string(),
            complete,
            reviewing,
        ))
    });
    let review = reviewing.then(|| {
        let rows = questions
            .iter()
            .zip(values)
            .enumerate()
            .map(|(ix, (question, values))| {
                let answer = if values.is_empty() {
                    None
                } else if question.secret {
                    Some(tr("Private answer").to_string())
                } else {
                    Some(values.join(", "))
                };
                receipt_row(ix, &question.question, answer, true, palette)
                    .id(SharedString::from(format!("question-review-{ix}")))
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover))
                    .on_click(click(QuestionAct::Step(ix)))
            });
        v_flex().w_full().gap(px(2.)).children(rows)
    });
    let can_next = field.is_some() && values.get(step).is_some_and(|values| !values.is_empty());
    fitted(card(palette), room)
        .track_focus(focus)
        .child(
            h_flex()
                .w_full()
                .child(card_head(Lucide::CircleQuestionMark, title, palette))
                .child(div().flex_1())
                .when(stepped, |head| {
                    head.child(
                        div()
                            .text_size(px(12.))
                            .text_color(palette.muted)
                            .child(format!("{answered} of {} answered", questions.len())),
                    )
                }),
        )
        .children(tabs)
        .child(
            div()
                .id("question-body")
                .flex_shrink(1.)
                .max_h(px(380.))
                .overflow_y_scroll()
                .child(
                    v_flex()
                        .gap(px(14.))
                        .children(field)
                        .children(review)
                        .when(questions.is_empty(), |body| {
                            body.child(div().text_size(px(13.)).text_color(palette.faint).child(tr(
                                "The question could not be displayed. Skip it to ask the agent to try again.",
                            )))
                        }),
                ),
        )
        .child(problem)
        .child(
            h_flex()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(px(12.5))
                        .text_color(palette.faint)
                        .child(if waits {
                            tr("This agent is waiting for your answer.")
                        } else {
                            tr("Work can continue while you answer.")
                        }),
                )
                .child(
                    answer_button("question-skip", tr("Skip"), false, true, palette)
                        .debug_selector(|| "question-skip".into())
                        .on_click(click(QuestionAct::Skip)),
                )
                .child(if stepped && !reviewing {
                    answer_button("question-next", tr("Next"), true, can_next, palette)
                        .child(enter_hint(palette))
                        .when(can_next, |button| button.on_click(click(QuestionAct::Next(step))))
                } else {
                    answer_button("question-submit", tr("Submit answer"), true, complete, palette)
                        .debug_selector(|| "question-submit".into())
                        .child(enter_hint(palette))
                        .on_click(click(QuestionAct::Submit))
                }),
        )
        .into_any_element()
}

/// An option's number key, which is also its mark: filled when picked, round for one choice, square for many.
fn keycap(n: usize, on: bool, multi: bool, palette: Palette) -> impl IntoElement {
    div()
        .mt(px(1.))
        .min_w(px(18.))
        .h(px(18.))
        .px(px(4.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .map(|cap| if multi { cap.rounded(px(4.)) } else { cap.rounded_full() })
        .bg(if on { palette.primary } else { palette.selected })
        .text_color(if on { palette.primary_foreground } else { palette.muted })
        .font_family("Geist Mono")
        .text_size(px(10.5))
        .child(n.to_string())
}

/// A step's mark in the tab row: its number, or a check once it has an answer (the review always shows a check).
fn step_mark(ix: usize, done: bool, review: bool, palette: Palette) -> impl IntoElement {
    div()
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(if done { palette.primary } else { palette.selected })
        .font_family("Geist Mono")
        .text_size(px(10.))
        .map(|mark| {
            if done || review {
                mark.child(Icon::new(Lucide::Check).size(px(11.)).text_color(if done {
                    palette.primary_foreground
                } else {
                    palette.muted
                }))
            } else {
                mark.text_color(palette.muted).child((ix + 1).to_string())
            }
        })
}

/// The ↵ after a card button that Enter presses.
fn enter_hint(palette: Palette) -> impl IntoElement {
    div()
        .ml(px(2.))
        .text_size(px(11.))
        .opacity(0.6)
        .text_color(palette.primary_foreground)
        .child("↵")
}

#[cfg(test)]
#[path = "question_tests.rs"]
mod tests;
