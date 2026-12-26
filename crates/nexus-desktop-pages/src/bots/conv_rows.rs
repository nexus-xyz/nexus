//! The rows of a conversation bot's chat that the session's transcript has no row for (design "Bot conversation:
//! triggers"): the event that woke the bot, on its side and not as a bubble; a fold of quiet turns; and the card of a
//! session the bot started. An event and a fold open in place over `COLLAPSE` (`motion::reveal`), as the chevron turns
//! (`buttons::disclosure`). A worker card's live line gives way to its result over `HOVER`. With less motion each
//! change happens at once.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client::bot_conversation::LegacyReason;
use nexus_desktop_ui::buttons::{disclosure, focusable, ghost_button, status_glyph};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::motion;
use nexus_desktop_ui::tokens::{GROUP_RADIUS, ROW_RADIUS};

use super::BotPage;
use super::conv_blocks::{EventHead, Fold, Head, SKIPPED, WorkerCard};
use super::conv_words::{clock, fold_title, kind_words, legacy_words, source_name};
use crate::palette::Palette;
use crate::ui;

/// A line the model wrote in English for a conversation (a note on a turn, why a skip failed), in the person's
/// language. Any other line, such as Gateway's own message, shows as it came.
pub(super) fn said(line: &str) -> SharedString {
    use nexus_desktop_models::bots::{SKIP_BUSY, SKIP_STARTED};
    use nexus_desktop_models::bots_run_state as words;
    match line {
        _ if line == words::STOP_UNCERTAIN => tr("Nexus couldn't confirm that this turn stopped"),
        _ if line == words::STOP_UNCERTAIN_DETAIL => tr("Part of it may have run."),
        _ if line == words::DELIVERY_UNCERTAIN => tr("Nexus can't tell if the bot got this message"),
        _ if line == words::DELIVERY_UNCERTAIN_DETAIL => tr("Send it again if you still need it."),
        _ if line == words::WAITING_FOR_SIGN_IN => tr("Waiting for your computer"),
        _ if line == words::HISTORY_OFF => tr("This turn couldn't finish: cloud history was turned off"),
        _ if line == SKIP_BUSY => tr("The bot was busy, so these were not skipped. Try again."),
        _ if line == SKIP_STARTED => tr("It already started, so it was not skipped."),
        _ => SharedString::from(line.to_string()),
    }
}

/// The event's kind tile, and the room its lines leave on their left.
const TILE: f32 = 28.;
/// A row's text: the meta size of the design system, on a 20 px line.
const META: f32 = 13.;
const LINE: f32 = 20.;
/// The payload's label column.
const LABELS: f32 = 96.;
/// The widest a worker card grows.
const CARD: f32 = 560.;

impl BotPage {
    /// Row `ix`'s own drawing, when the bot page draws it itself.
    pub(super) fn conv_row(&self, head: &Head, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        match head {
            Head::Event(event) => self.event_row(event, p, cx),
            Head::Fold(fold) => self.fold_row(fold, p, cx),
            Head::Worker(worker) => self.worker_card(worker, p, cx),
            Head::Divider(run) => new_conversation(run, p),
        }
    }

    fn event_row(&self, event: &EventHead, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let open = self.transcript.payloads.contains(&event.run);
        let what = event.kind.as_deref().map(kind_words);
        let mut title = event.title.clone().unwrap_or_default();
        if event.merged > 1 {
            title = tr("{count} events · {title}")
                .replace("{count}", &event.merged.to_string())
                .replace("{title}", &title);
        }
        let run = event.run.clone();
        let line = head_line(
            format!("bot-event-{run}"),
            source_icon(&event.source),
            tr(source_name(&event.source)).to_string(),
            what,
            title,
            clock(event.at),
            event.quiet,
            (!event.payload.is_empty()).then_some(open),
            p,
        )
        .debug_selector(|| "bot-event".into())
        .when(!event.payload.is_empty(), |row| {
            row.on_click(cx.listener(move |this, _, _, cx| {
                let payloads = &mut this.transcript.payloads;
                if !payloads.remove(&run) {
                    payloads.insert(run.clone());
                }
                cx.notify();
            }))
        });
        let payload = (!event.payload.is_empty()).then(|| payload(&event.payload, p));
        v_flex()
            .w_full()
            .pt(px(20.))
            .child(line)
            .child(motion::reveal(
                SharedString::from(format!("bot-event-payload-{}", event.run)),
                open,
                payload,
            ))
            .into_any_element()
    }

    fn fold_row(&self, fold: &Fold, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let title = tr(fold_title(fold)).replace("{count}", &fold.count.to_string());
        let between = tr("Nothing to report between {from} and {to}.")
            .replace("{from}", &clock(fold.from))
            .replace("{to}", &clock(fold.to));
        let key = fold.key.clone();
        let what = fold.kind.as_deref().map(kind_words);
        let line = head_line(
            format!("bot-fold-{key}"),
            source_icon(&fold.source),
            title,
            what,
            between,
            clock(fold.to),
            true,
            Some(fold.open),
            p,
        )
        .debug_selector(|| "bot-quiet-fold".into())
        .on_click(cx.listener(move |this, _, _, cx| {
            let folds = &mut this.transcript.folds;
            if !folds.remove(&key) {
                folds.insert(key.clone());
            }
            cx.notify();
        }));
        div().w_full().pt(px(20.)).child(line).into_any_element()
    }

    fn worker_card(&self, worker: &WorkerCard, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let session = worker.session.clone();
        let (mark, state) = if worker.done {
            // Its result: the first line of what the bot said of its end, else that it finished.
            let result = worker.result.clone().map(SharedString::from);
            (Lucide::Check, result.unwrap_or_else(|| tr("Finished")))
        } else {
            (Lucide::LoaderCircle, tr("Working…"))
        };
        let title = worker
            .title
            .clone()
            .map(SharedString::from)
            .unwrap_or_else(|| tr("A session it started"));
        let mark = if cx.reduce_motion() {
            ui::icon(mark, p.icon).size(px(16.)).into_any_element()
        } else {
            status_glyph(
                SharedString::from(format!("bot-worker-mark-{session}")),
                mark,
                p.icon,
                px(16.),
            )
        };
        let open = self
            .pay
            .links
            .as_ref()
            .map(|links| links.open_session.clone())
            .map(|open| {
                let session = session.clone();
                ghost_button(SharedString::from(format!("bot-worker-open-{session}")), tr("Open"), p)
                    .debug_selector(|| "bot-worker-open".into())
                    .on_click(move |_, window, cx| open(session.clone(), window, cx))
            });
        let body = h_flex()
            .w_full()
            .gap(px(12.))
            .child(
                div()
                    .size(px(TILE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(mark),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(META))
                            .line_height(px(LINE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.foreground)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(META))
                            .line_height(px(LINE))
                            .text_color(p.muted)
                            .truncate()
                            .child(state),
                    ),
            )
            .children(open);
        // The live line gives way to the result: the card fades in over `HOVER` when its state changes.
        let key = SharedString::from(format!("bot-worker-{session}-{}", worker.done));
        let body = if cx.reduce_motion() {
            body.into_any_element()
        } else {
            body.with_animation(
                key,
                Animation::new(motion::HOVER).with_easing(motion::ease_out),
                |body, t| body.opacity(t),
            )
            .into_any_element()
        };
        div()
            .w_full()
            .pt(px(12.))
            .child(
                div()
                    .debug_selector(|| "bot-worker".into())
                    .max_w(px(CARD))
                    .px(px(16.))
                    .py(px(12.))
                    .border_1()
                    .border_color(p.border)
                    .rounded(px(GROUP_RADIUS))
                    .child(body),
            )
            .into_any_element()
    }

    /// The faint lines under a turn: why the bot said nothing, where else its answer went, and why a run ran on its own
    /// session (`legacy`).
    pub(super) fn turn_lines(
        run: &str,
        quiet: Option<&str>,
        posted: &[String],
        legacy: Option<LegacyReason>,
        p: Palette,
        cx: &App,
    ) -> Vec<AnyElement> {
        let quiet = quiet.map(|reason| {
            let words = match reason {
                "" => tr("Nothing to report.").to_string(),
                SKIPPED => tr("Skipped").to_string(),
                // The bot's own words, in the language it wrote them.
                reason => reason.to_string(),
            };
            ("bot-quiet-line", words)
        });
        let posted = (!posted.is_empty()).then(|| {
            (
                "bot-posted-line",
                tr("Also posted in {places}.").replace("{places}", &posted.join(", ")),
            )
        });
        let legacy = legacy.map(|reason| ("bot-legacy-line", tr(legacy_words(reason)).to_string()));
        quiet
            .into_iter()
            .chain(posted)
            .chain(legacy)
            .map(|(id, words)| {
                let line = h_flex()
                    .debug_selector(move || id.into())
                    .gap(px(8.))
                    .pt(px(4.))
                    .pl(px(TILE + 12.))
                    .text_size(px(META))
                    .line_height(px(LINE))
                    .text_color(p.faint)
                    .child(div().size(px(4.)).flex_none().rounded_full().bg(p.faint))
                    .child(words);
                // It fades in over `HOVER`; nothing moves. Each turn's line has its own animation.
                if cx.reduce_motion() {
                    line.into_any_element()
                } else {
                    let key = SharedString::from(format!("{id}-{run}"));
                    line.with_animation(key, Animation::new(motion::HOVER), |line, t| line.opacity(t))
                        .into_any_element()
                }
            })
            .collect()
    }
}

/// An event's or a fold's line: the kind tile, the source in bold with what happened after it, the title under them,
/// the time, and the chevron when it opens (`open`). A quiet one is dimmer.
#[allow(clippy::too_many_arguments)]
fn head_line(
    id: String,
    icon: Lucide,
    name: String,
    what: Option<String>,
    title: String,
    at: String,
    quiet: bool,
    open: Option<bool>,
    p: Palette,
) -> Stateful<Div> {
    let tile = div()
        .size(px(TILE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(ROW_RADIUS))
        .border_1()
        .border_color(p.border)
        .bg(p.raised)
        .child(ui::icon(icon, if quiet { p.faint } else { p.icon }));
    let top = h_flex()
        .min_w_0()
        .gap(px(4.))
        .text_size(px(META))
        .line_height(px(LINE))
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if quiet { p.muted } else { p.foreground })
                .child(name),
        )
        .children(what.map(|what| {
            div()
                .min_w_0()
                .truncate()
                .text_color(p.faint)
                .child(format!("· {what}"))
        }));
    let lines = v_flex().flex_1().min_w_0().pt(px(2.)).child(top).child(
        div()
            .text_size(px(META))
            .line_height(px(LINE))
            .text_color(p.muted)
            .truncate()
            .child(title),
    );
    let row = h_flex()
        .id(SharedString::from(id.clone()))
        .w_full()
        .items_start()
        .gap(px(12.))
        .child(tile)
        .child(lines)
        .child(
            div()
                .pt(px(2.))
                .flex_none()
                .text_size(px(META))
                .line_height(px(LINE))
                .text_color(p.faint)
                .child(at),
        )
        .children(open.map(|open| {
            div()
                .pt(px(4.))
                .child(disclosure(SharedString::from(format!("{id}-chevron")), open, p.icon))
        }));
    match open {
        Some(_) => focusable(row, p).cursor_pointer().rounded(px(ROW_RADIUS)),
        None => row,
    }
}

/// What an event carried, as label and value, in two columns under its title.
fn payload(rows: &[(String, String)], p: Palette) -> AnyElement {
    v_flex()
        .debug_selector(|| "bot-event-payload".into())
        .pt(px(8.))
        .pl(px(TILE + 12.))
        .gap(px(4.))
        .text_size(px(META))
        .line_height(px(LINE))
        .children(rows.iter().map(|(label, value)| {
            h_flex()
                .min_w_0()
                .child(
                    div()
                        .w(px(LABELS))
                        .flex_none()
                        .text_color(p.faint)
                        .child(label_words(label)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(p.foreground)
                        .child(value.clone()),
                )
        }))
        .into_any_element()
}

/// The divider over the first turn of a new conversation (Start fresh, another agent, a lost machine, a long idle),
/// drawn as the session's notices are.
fn new_conversation(run: &str, p: Palette) -> AnyElement {
    let mut hasher = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(run, &mut hasher);
    let key = std::hash::Hasher::finish(&hasher) as usize;
    div()
        .debug_selector(|| "bot-new-conversation".into())
        .w_full()
        .py(px(8.))
        .child(nexus_desktop_composer::transcript_lines::notice_row(
            key,
            tr("New conversation").to_string(),
            p,
        ))
        .into_any_element()
}

/// A payload row's label: the two the app names itself in the person's language, a payload's own key in words.
fn label_words(label: &str) -> SharedString {
    match label {
        "Trigger" => tr("Trigger"),
        "Event" => tr("Event"),
        key => kind_words(key).into(),
    }
}

/// The kind tile's icon for what woke the bot.
pub(super) fn source_icon(source: &str) -> Lucide {
    match source {
        "time" => Lucide::Clock,
        "github" => Lucide::Github,
        "slack" | "linear" | "webhook" => Lucide::Zap,
        "bot" => Lucide::Bot,
        "manual" => Lucide::Play,
        _ => Lucide::Zap,
    }
}

#[cfg(test)]
#[path = "conv_rows_tests.rs"]
mod tests;
