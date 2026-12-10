//! One stream's speech service messages read as finished turns: the speaker's label and when the turn started and
//! ended, counted from the meeting's start.
//!
//! A meeting token asks the service for speaker labels. A finished turn is a `Turn` message with `end_of_turn` and
//! `turn_is_formatted`; its label is `speaker_label`, and its words carry `start` and `end` in milliseconds from the
//! socket's start. Each socket counts its turns from zero, so a new socket resets the order and moves the offset.

use serde_json::Value;

use nexus_client::meetings::Channel;

use crate::turns::Heard;

/// One stream's reader.
#[derive(Debug)]
pub struct Reader {
    channel: Channel,
    /// The last turn passed on, in this socket's order.
    last: i64,
    /// When this socket started, from the meeting's start.
    offset_ms: u64,
}

impl Reader {
    pub fn new(channel: Channel) -> Reader {
        Reader {
            channel,
            last: -1,
            offset_ms: 0,
        }
    }

    /// A new socket opened `at_ms` after the meeting's start.
    pub fn opened(&mut self, at_ms: u64) {
        self.last = -1;
        self.offset_ms = at_ms;
    }

    /// The finished turn in `text`, once. Live words and other messages are none.
    pub fn read(&mut self, text: &str) -> Option<Heard> {
        let message: Value = serde_json::from_str(text).ok()?;
        if message.get("type").and_then(Value::as_str) != Some("Turn") {
            return None;
        }
        let flag = |name: &str| message.get(name).and_then(Value::as_bool).unwrap_or(false);
        if !(flag("end_of_turn") && flag("turn_is_formatted")) {
            return None;
        }
        let order = message
            .get("turn_order")
            .and_then(Value::as_i64)
            .unwrap_or(self.last + 1);
        if order <= self.last {
            return None;
        }
        self.last = order;
        let said = message.get("transcript").and_then(Value::as_str)?.trim();
        if said.is_empty() {
            return None;
        }
        let words = message.get("words").and_then(Value::as_array);
        let time = |index: Option<&Value>, field: &str| {
            index
                .and_then(|word| word.get(field))
                .and_then(Value::as_u64)
                .unwrap_or(0)
        };
        let start = time(words.and_then(|words| words.first()), "start");
        let end = time(words.and_then(|words| words.last()), "end");
        let speaker = message.get("speaker_label").and_then(Value::as_str).unwrap_or("A");
        Some(Heard {
            channel: self.channel,
            speaker: speaker.into(),
            start_ms: self.offset_ms + start,
            end_ms: self.offset_ms + end.max(start),
            text: said.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn turn(order: i64, finished: bool, speaker: Option<&str>) -> String {
        let mut message = json!({
            "type": "Turn", "turn_order": order, "end_of_turn": finished, "turn_is_formatted": finished,
            "transcript": " Hi all. ",
            "words": [ { "text": "Hi", "start": 1200, "end": 1400 }, { "text": "all.", "start": 1450, "end": 1900 } ],
        });
        if let Some(speaker) = speaker {
            message["speaker_label"] = json!(speaker);
        }
        message.to_string()
    }

    #[test]
    fn a_finished_turn_carries_its_label_and_times_from_the_meetings_start() {
        let mut reader = Reader::new(Channel::System);
        reader.opened(60_000);
        assert_eq!(
            reader.read(&turn(0, true, Some("B"))),
            Some(Heard {
                channel: Channel::System,
                speaker: "B".into(),
                start_ms: 61_200,
                end_ms: 61_900,
                text: "Hi all.".into(),
            })
        );
    }

    #[test]
    fn live_words_repeats_and_other_messages_are_not_turns() {
        let mut reader = Reader::new(Channel::Mic);
        assert_eq!(reader.read(&turn(0, false, None)), None);
        assert!(reader.read(&turn(0, true, None)).is_some());
        assert_eq!(reader.read(&turn(0, true, None)), None, "the same turn again");
        assert_eq!(reader.read(r#"{"type":"Begin"}"#), None);
        assert_eq!(reader.read("not json"), None);
    }

    #[test]
    fn a_new_socket_counts_again_from_zero_and_moves_the_clock() {
        let mut reader = Reader::new(Channel::Mic);
        assert_eq!(
            reader.read(&turn(3, true, None)).map(|heard| heard.speaker),
            Some("A".into())
        );
        reader.opened(3_600_000);
        let heard = reader
            .read(&turn(0, true, Some("A")))
            .expect("the new socket's first turn");
        assert_eq!(heard.start_ms, 3_601_200);
    }
}
