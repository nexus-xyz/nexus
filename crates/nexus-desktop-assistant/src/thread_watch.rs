//! The proposal card in the thread (brand v5 A3·b): the person asked "tell me when…", and Nexus proposes the
//! watch as a notice (`topic: "watches"`, `state: "proposed"`). The card says what it would do (When, Checks, Until,
//! Tells you) and offers Keep and Not now. Nothing is kept and nothing runs until Keep. The card keeps the proposal's
//! cadence and channels: Nexus UI's card lets the person change them first, and the Watches view edits them after.

use std::collections::HashMap;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use nexus_assistant::agent::Message;
use nexus_assistant::agent_watches::{self as words, Proposal, Read};
use nexus_assistant::pane::Call;
use nexus_desktop_ui::palette::Palette;

use crate::pills::{pill, primary_pill, quiet_pill};
use crate::thread::{body, bubble, card, card_title};
use crate::thread_composer::Composes;
use crate::thread_message::{Key, Thread};

/// Where one proposal stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Stand {
    Working,
    Kept,
    Declined,
    Refused(String),
}

/// Where the thread's proposals stand, and the Keep calls in flight.
#[derive(Default)]
pub struct Watches {
    stands: HashMap<Key, Stand>,
    _keeps: Vec<Task<()>>,
}

impl Watches {
    /// Another conversation is open. A Keep on its way still arrives.
    pub fn clear(&mut self) {
        self.stands.clear();
    }
}

/// A page whose thread offers the watches that Nexus proposes.
pub trait Watching: Thread + Composes {
    fn watches(&mut self) -> &mut Watches;

    /// The notice `message` as its line and its card, when it proposes a watch. Nothing is kept until Keep.
    fn proposal(
        &mut self,
        key: Key,
        message: &Message,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Message::Notice { text, .. } = message else {
            return None;
        };
        let proposal = words::notice_proposal(message)?;
        let line = bubble(palette, false).child(text.clone());
        let column = v_flex()
            .w_full()
            .items_start()
            .gap(px(4.))
            .child(self.framed(key, line, palette, cx))
            .child(self.watch_card(key, &proposal, palette, cx));
        Some(column.into_any_element())
    }

    /// The card under the proposal's own line.
    fn watch_card(&mut self, key: Key, proposal: &Proposal, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let now = chrono::Utc::now();
        let until = (now + chrono::Duration::days(i64::from(proposal.days))).to_rfc3339();
        let id = key.0 * 100 + key.1;
        let stand = self.watches().stands.get(&key).cloned();
        let mut card = card(palette)
            .child(card_title("Watch", palette))
            .child(body(
                match words::place(&proposal.target) {
                    Some(place) => format!("{} · {place}", words::name(&proposal.target)),
                    None => words::name(&proposal.target),
                },
                palette,
            ))
            .child(fact("When", words::when(&proposal.target, proposal.every), palette))
            .child(fact(
                "Checks",
                words::checks(&proposal.target, proposal.cadence),
                palette,
            ))
            .child(fact(
                "Until",
                words::until_text(&proposal.target, proposal.every, &until, now.timestamp_millis()),
                palette,
            ))
            .child(fact("Tells you", words::tells_text(&proposal.tells), palette));
        card = match stand {
            Some(Stand::Kept) => card.child(note(
                "Kept. I’ll tell you when it happens. Pause or delete it in Watches.",
                palette,
            )),
            Some(Stand::Declined) => card.child(note("Not kept. Nothing runs.", palette)),
            other => {
                let working = other == Some(Stand::Working);
                let proposal = proposal.clone();
                let keep = if working {
                    quiet_pill(("agent-watch-keep", id), "Keep", palette).into_any_element()
                } else {
                    primary_pill(("agent-watch-keep", id), "Keep", palette)
                        .debug_selector(|| "agent-watch-keep".into())
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.keep_watch(key, proposal.clone(), window, cx)),
                        )
                        .into_any_element()
                };
                let decline = if working {
                    quiet_pill(("agent-watch-decline", id), "Not now", palette).into_any_element()
                } else {
                    pill(("agent-watch-decline", id), "Not now", palette)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.watches().stands.insert(key, Stand::Declined);
                            cx.notify();
                        }))
                        .into_any_element()
                };
                card.child(note("Nothing runs until you keep it.", palette))
                    .children(match other {
                        Some(Stand::Refused(text)) => Some(body(text, palette)),
                        _ => None,
                    })
                    .child(h_flex().gap(px(8.)).child(keep).child(decline))
            }
        };
        card.into_any_element()
    }

    /// Keep: `POST /agent/watches` with the proposal. The card says what happened.
    fn keep_watch(&mut self, key: Key, proposal: Proposal, window: &mut Window, cx: &mut Context<Self>) {
        let Some(made) = Call::keep_watch(&proposal) else {
            return;
        };
        self.watches().stands.insert(key, Stand::Working);
        let task = self.answer_of(made, window, cx, move |this, reply, _, _| {
            let stand = match words::watch_read(reply.status, reply.body.as_ref()) {
                Read::Ok(_) => Stand::Kept,
                Read::Off => Stand::Refused(words::error_text(Some("watches_off")).into()),
                Read::Failed { error, .. } => Stand::Refused(words::error_text(error.as_deref()).into()),
            };
            this.watches().stands.insert(key, stand);
        });
        self.watches()._keeps.push(task);
        cx.notify();
    }
}

fn fact(label: &'static str, value: String, palette: Palette) -> Div {
    h_flex()
        .w_full()
        .gap(px(12.))
        .child(
            div()
                .w(px(76.))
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

fn note(text: &'static str, palette: Palette) -> Div {
    v_flex().child(div().text_size(px(12.5)).text_color(palette.muted).child(text))
}
