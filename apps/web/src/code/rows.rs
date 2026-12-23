//! The transcript of a Code session: Desktop's rows in Desktop's column, and what follows the last one (the answer that
//! streams, the messages on their way, what the agent does now, and what is wrong).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_transcript::code_blocks::Block;
use nexus_desktop_transcript::now_line::{self, Now};
use nexus_desktop_transcript::reading::receipt_of;
use nexus_desktop_transcript::receipts::render_receipt;
use nexus_desktop_transcript::transcript::{
    self, Message, MessageSlots, NoFiles, ReceiptSlot, RowIds, RowState, TranscriptHost, TranscriptList,
};
use nexus_desktop_transcript::transcript_block::render_block;
use nexus_desktop_transcript::transcript_lines::working_line;
use nexus_desktop_transcript::{row_ids, user_message};
use nexus_desktop_ui::buttons::{self, focusable};
use nexus_desktop_ui::foot_fade::{Layer, foot, layer};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::{chat_message, code_block, external_link, frost, motion};
use nexus_session_types::event::SessionAgent;

use super::{Asked, CodeSession};
use crate::fonts;
use crate::lane::Lane;

impl TranscriptHost for CodeSession {
    /// A file is on the cloud machine: the names in an answer stay text.
    type Files = NoFiles;
    const IDS: RowIds = row_ids!("code");
    const SESSION: bool = true;

    fn blocks(&self) -> &[Block] {
        &self.log.blocks
    }

    fn state(&self) -> &RowState {
        &self.rows
    }

    fn parts_mut(&mut self) -> (&[Block], &mut RowState, &mut TranscriptList) {
        (&self.log.blocks, &mut self.rows, &mut self.list)
    }

    fn list(&self) -> &TranscriptList {
        &self.list
    }

    fn text(&self, ix: usize) -> Option<Entity<gpui_kit::component::text::TextViewState>> {
        let (_, view) = self.texts.get(self.log.starts.get(ix)?)?;
        Some(view.clone())
    }

    fn files(&self, _: Palette) -> Option<NoFiles> {
        None
    }

    fn agent(&self, _: usize) -> SessionAgent {
        self.agent
    }

    fn running(&self, ix: usize) -> bool {
        self.runs_from.is_some_and(|from| ix >= from)
    }

    fn key(&self, ix: usize) -> i64 {
        self.log.starts[ix]
    }

    /// Under the person's message: one check once sent, two once the agent read it. Rewind is beside its Copy.
    fn message_slots(&self, message: Message, palette: Palette, cx: &mut Context<Self>) -> MessageSlots {
        let seq = message.seq;
        let shows = !message.linked && !message.rewound;
        let receipt = shows.then(|| {
            let receipt = receipt_of(seq, &self.log.reads, &self.log.blocks);
            let agent = self.agent.label();
            Box::new(move |frame| render_receipt(seq, receipt, agent, frame, palette)) as ReceiptSlot
        });
        MessageSlots {
            actions: self.rewind_action(message, palette, cx).into_iter().collect(),
            under: self.rewind_card(seq, palette, cx),
            receipt,
            ..MessageSlots::default()
        }
    }

    /// Rewind's question under a message, and why the rewind failed in it.
    fn extra(&self, ix: usize, _: &App) -> u64 {
        let Block::User { seq, .. } = self.log.blocks[ix].inner() else {
            return 0;
        };
        let asking = self.rewinding.as_ref().filter(|rewinding| rewinding.seq == *seq);
        asking.map_or(0, |rewinding| 1 + u64::from(rewinding.error.is_some()))
    }

    fn opens(&self, session: &str) -> bool {
        self.listed.contains(session)
    }

    fn open_session(&mut self, session: &str, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(Asked::Open(session.to_owned()));
    }

    /// The list does not say who pays for the session, and on a person's own plan the figure is only an estimate.
    fn shows_cost(&self) -> bool {
        false
    }
}

/// The room under the last row, as Desktop's session page leaves it over its dock.
const FOOT: f32 = 32.;
/// Over the first row.
const TOP: f32 = 28.;

impl CodeSession {
    /// The transcript, its fades, and the way back to its end.
    pub(super) fn transcript(&mut self, lane: Lane, palette: Palette, cx: &mut Context<Self>) -> Div {
        self.settle_fonts(fonts::loaded());
        let tail = self.tail_hash(cx);
        transcript::sync(self, palette, tail, cx);
        let away = !self.is_loading(cx) && !self.list.at_end();
        let foot = foot(&frost::Look::now(&palette), false);
        let item = cx.processor(move |this: &mut Self, ix: usize, _, cx| this.render_row(ix, lane, palette, cx));
        div()
            .relative()
            .flex_1()
            .w_full()
            .min_h(px(0.))
            .overflow_hidden()
            .debug_selector(|| "transcript".into())
            // As the chat's: a press between rows takes the focus off the composer, so Copy copies what a drag selects.
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.focus.contains_focused(window, cx) {
                        this.focus.focus(window, cx);
                    }
                }),
            )
            .child(layer(foot, Layer::Under))
            .child(list(self.list.list.clone(), item).size_full())
            .child(frost::top_fade(palette))
            .child(layer(foot, Layer::Over))
            .when_some(motion::presence("code-jump", away, cx), |area, phase| {
                let jump =
                    focusable(chat_message::jump_button(palette), palette).on_click(cx.listener(|this, _, _, cx| {
                        this.to_end();
                        cx.notify();
                    }));
                let row = chat_message::jump_row(phase.menu("code-jump", 6., jump));
                area.child(chat_message::over_dock(px(0.), row))
            })
    }

    fn render_row(&mut self, ix: usize, lane: Lane, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        self.make_text(ix, cx);
        let row = lane
            .column()
            .debug_selector(move || format!("code-item-{ix}"))
            .when(ix == 0, |row| row.pt(px(TOP)));
        // The list lays an item out by itself, where the column's own margins do not center it.
        let wide = |row: Div| div().w_full().child(row).into_any_element();
        let Some((place, version)) = self.list.row(ix).filter(|_| ix < self.log.blocks.len()) else {
            return wide(row.child(self.render_tail(palette, cx)));
        };
        // An edited message's version that is not shown takes no room.
        if version.hidden {
            return div().w_full().into_any_element();
        }
        // What answered an earlier version dims, unless it is a message that dims itself.
        let dim = version.dim && !matches!(self.log.blocks[ix].inner(), Block::User { rewound: true, .. });
        let place = place.clone();
        let item = transcript::item(self, ix, &place, palette, cx);
        wide(row.when(dim, |row| row.opacity(0.5)).child(item))
    }

    fn render_tail(&self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let mut tail = Vec::new();
        let faint = |text| {
            let line = div().text_sm().text_color(palette.faint).child(tr(text));
            line.into_any_element()
        };
        let empty = self.log.blocks.is_empty() && self.clock.is_none() && self.streamed.is_none();
        if self.is_loading(cx) {
            tail.push(motion::fade_in(div().child(faint("Opening…")), "code-opening").into_any_element());
        } else if empty && self.trouble.is_none() && !self.starting {
            tail.push(faint("Nothing in this session yet"));
        }
        if let Some((_, text)) = &self.streamed {
            tail.push(render_block(
                usize::MAX,
                &Block::Text(String::new()),
                Some(text.clone()),
                None,
                None,
                palette,
                Arc::new(|href, _, _, cx| external_link::open(href, cx)),
                None::<NoFiles>,
            ));
        }
        for sent in self.chat.read(cx).on_their_way() {
            let id = ElementId::Name(format!("sent-{}", sent.key).into());
            let message = user_message::sent_message(&sent.text, palette).pt(px(10.));
            tail.push(motion::arrive(message, id, 12.).into_any_element());
        }
        tail.extend(self.now(cx).map(|(now, verb, target)| {
            let (since, turn) = self
                .clock
                .as_ref()
                .map_or((web_time::Instant::now(), None), |(turn, since)| {
                    (*since, turn.as_ref())
                });
            let seed = now_line::turn_seed("code", &self.log.blocks);
            let line = working_line(now, verb, target, since, turn.is_some(), seed, palette);
            let place = div().debug_selector(|| "code-working-line".into());
            place.child(line).into_any_element()
        }));
        tail.extend(
            // The dock already says that the machine does not answer.
            self.trouble
                .clone()
                .filter(|_| !self.chat.read(cx).is_unreachable())
                .map(|trouble| self.render_trouble(trouble, palette, cx)),
        );
        let first = self.log.blocks.is_empty();
        v_flex()
            .w_full()
            .pb(px(FOOT))
            .when(!tail.is_empty() && !first, |column| column.pt(px(14.)))
            .gap(px(14.))
            .children(tail)
    }

    /// What the agent does now, in words. None: nothing runs, or it waits for the person, and its card says so.
    fn now(&self, cx: &App) -> Option<(Now, SharedString, Option<String>)> {
        let (turn, _) = self.clock.as_ref()?;
        let waits = !self.asks.blocks.is_empty();
        let sending = turn.is_none() && self.chat.read(cx).on_their_way().next().is_some();
        let start = now_line::setup_running(&self.log.blocks)
            .map(|command| ("Running the setup script".to_owned(), Some(command)))
            .or_else(|| sending.then(|| ("Sending…".to_owned(), None)));
        if waits && start.is_none() {
            return None;
        }
        Some(now_line::now_line(
            start,
            false,
            now_line::now_doing(&self.log.blocks),
            now_line::thought_summary(&self.log.blocks),
        ))
    }

    fn render_trouble(&self, trouble: SharedString, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .debug_selector(|| "code-trouble".into())
            .gap(px(10.))
            .text_sm()
            .child(
                div()
                    .min_w(px(0.))
                    .text_color(palette.destructive)
                    .child(trouble.clone()),
            )
            .child(code_block::copy_button(trouble, palette))
            .when(self.again, |row| {
                row.child(
                    buttons::button("try-again", tr("Try again"), palette)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(Asked::TryAgain))),
                )
            })
            .into_any_element()
    }

    /// A number that changes when what the tail shows does: the list then measures it again.
    fn tail_hash(&self, cx: &App) -> u64 {
        let mut hasher = DefaultHasher::new();
        let chat = self.chat.read(cx);
        for sent in chat.on_their_way() {
            sent.key.hash(&mut hasher);
        }
        let now = self.now(cx).map(|(_, verb, target)| (verb, target));
        let text = self.streamed.as_ref().map(|(text, _)| text.as_str());
        (self.is_loading(cx), self.starting, text, now, &self.trouble, self.again).hash(&mut hasher);
        self.chat.read(cx).is_unreachable().hash(&mut hasher);
        hasher.finish()
    }
}
