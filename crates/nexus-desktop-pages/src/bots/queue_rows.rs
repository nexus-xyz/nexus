//! The rows of a bot's queue (design "Bot conversation: triggers", boards Q1 and Q2), in the order Gateway runs them.
//! In a conversation a run with no turn (from before the conversation, or moved out of it) goes first, then the
//! person's messages, then the events. The events of one trigger merge into one row: Gateway gives the turn they will
//! make one `group`, and Skip takes that group whole. A plain function: the view (`queue.rs`) draws the rows.

use nexus_client::bot_sessions::RunCard;

use super::conv_words::kind_words;

/// One row of the queue.
#[derive(Debug, Clone, PartialEq)]
pub enum QueueRow {
    /// A message the person sent, or a run no turn stands for: Edit and Take back.
    Mine { card: RunCard },
    /// A trigger's waiting events, merged: Skip only, because the person did not write them.
    Event(EventRow),
}

/// A trigger's waiting events, as one row.
#[derive(Debug, Clone, PartialEq)]
pub struct EventRow {
    /// Its first run: Skip takes its whole group through it.
    pub run: String,
    /// `time`, `github`, `slack`, … as Gateway names it.
    pub source: String,
    /// What the newest event says, or its kind in words.
    pub title: String,
    /// How many events wait in it.
    pub count: usize,
}

/// The rows for `queued` (oldest first). Without any turn the queue is drawn in order, one row per run.
pub fn queue_rows(queued: &[RunCard]) -> Vec<QueueRow> {
    if queued.iter().all(|card| card.turn.is_none()) {
        return queued
            .iter()
            .map(|card| QueueRow::Mine { card: card.clone() })
            .collect();
    }
    // Runs from before the conversation, or moved out of it, drain first, in order: Gateway runs a run without a turn
    // before the conversation takes its next turn.
    let mut legacy = Vec::new();
    let mut mine = Vec::new();
    let mut events: Vec<(String, EventRow)> = Vec::new();
    for card in queued {
        let Some(turn) = &card.turn else {
            legacy.push(QueueRow::Mine { card: card.clone() });
            continue;
        };
        if turn.kind.by_person() {
            mine.push(QueueRow::Mine { card: card.clone() });
            continue;
        }
        let event = turn.members.iter().rev().find_map(|member| member.event.as_ref());
        let title = event
            .and_then(|event| event.title.clone())
            .or_else(|| event.and_then(|event| event.kind.as_deref()).map(kind_words))
            .unwrap_or_default();
        let group = turn.group.clone().unwrap_or_else(|| card.run.id.clone());
        let count = turn.members.len().max(1);
        match events.iter_mut().find(|(key, _)| *key == group) {
            Some((_, row)) => {
                row.count += count;
                if !title.is_empty() {
                    row.title = title;
                }
            }
            None => events.push((
                group,
                EventRow {
                    run: card.run.id.clone(),
                    source: event.map(|event| event.source.clone()).unwrap_or_default(),
                    title,
                    count,
                },
            )),
        }
    }
    legacy.extend(mine);
    legacy.extend(events.into_iter().map(|(_, row)| QueueRow::Event(row)));
    legacy
}

#[cfg(test)]
#[path = "queue_rows_tests.rs"]
mod tests;
