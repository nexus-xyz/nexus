//! The finished turns not yet on the Gateway, in memory only. Nothing here touches the disk: a turn lives until a post
//! takes it, and is gone if the app quits first.
//!
//! Each turn gets the next `seq`, from 0, across both channels. A post sends the oldest turns, at most
//! [`MAX_TURNS_PER_POST`] and within the Gateway's body limit; only an answered post removes them, so a post lost to the network is sent again, and the
//! Gateway skips a turn it already has.

use std::collections::VecDeque;

use nexus_client::meetings::{Channel, MAX_BODY_BYTES, MAX_TURN_CHARS, MAX_TURNS_PER_POST, Turn};

/// The longest speaker label the Gateway takes.
pub const MAX_SPEAKER_CHARS: usize = 32;

/// One turn as a stream heard it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub channel: Channel,
    pub speaker: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Turns {
    next_seq: u64,
    pending: VecDeque<Turn>,
}

impl Turns {
    /// Keep `heard` for the next post, cut to the Gateway's limits. Empty text is dropped.
    pub fn push(&mut self, heard: Heard) {
        let text = heard.text.trim();
        if text.is_empty() {
            return;
        }
        let speaker = match heard.speaker.trim() {
            "" => "A".to_string(),
            label => label.chars().take(MAX_SPEAKER_CHARS).collect(),
        };
        self.pending.push_back(Turn {
            seq: self.next_seq,
            channel: heard.channel,
            speaker,
            start_ms: heard.start_ms,
            end_ms: heard.end_ms.max(heard.start_ms),
            text: text.chars().take(MAX_TURN_CHARS).collect(),
        });
        self.next_seq += 1;
    }

    /// The oldest turns, for one post: at most [`MAX_TURNS_PER_POST`], and a body within [`MAX_BODY_BYTES`]. They
    /// stay until [`Turns::sent`].
    pub fn batch(&self) -> Vec<Turn> {
        // `{"turns":[` and `]}`, then each turn and its comma.
        let mut bytes = 13;
        let mut batch = Vec::new();
        for turn in self.pending.iter().take(MAX_TURNS_PER_POST) {
            bytes += serde_json::to_vec(turn).map_or(MAX_BODY_BYTES, |json| json.len()) + 1;
            if bytes > MAX_BODY_BYTES && !batch.is_empty() {
                break;
            }
            batch.push(turn.clone());
        }
        batch
    }

    /// The Gateway took the first `count` turns.
    pub fn sent(&mut self, count: usize) {
        self.pending.drain(..count.min(self.pending.len()));
    }

    /// The Gateway will take no more turns for this meeting: forget them.
    pub fn forget(&mut self) {
        self.pending.clear();
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(channel: Channel, text: &str) -> Heard {
        Heard {
            channel,
            speaker: "B".into(),
            start_ms: 100,
            end_ms: 900,
            text: text.into(),
        }
    }

    #[test]
    fn seq_counts_from_zero_across_both_channels() {
        let mut turns = Turns::default();
        turns.push(heard(Channel::Mic, "Morning."));
        turns.push(heard(Channel::System, "Hi all."));
        let seqs: Vec<_> = turns.batch().iter().map(|turn| (turn.seq, turn.channel)).collect();
        assert_eq!(seqs, [(0, Channel::Mic), (1, Channel::System)]);
    }

    #[test]
    fn a_batch_stays_until_the_gateway_takes_it() {
        let mut turns = Turns::default();
        for n in 0..(MAX_TURNS_PER_POST + 5) {
            turns.push(heard(Channel::Mic, &format!("turn {n}")));
        }
        assert_eq!(turns.batch().len(), MAX_TURNS_PER_POST);
        // A lost post: the same turns go again.
        assert_eq!(turns.batch()[0].seq, 0);
        turns.sent(MAX_TURNS_PER_POST);
        let rest = turns.batch();
        assert_eq!(rest.len(), 5);
        assert_eq!(rest[0].seq, MAX_TURNS_PER_POST as u64);
        turns.sent(99);
        assert!(turns.is_empty());
    }

    #[test]
    fn a_batch_of_long_turns_stays_within_the_gateways_body_limit() {
        let mut turns = Turns::default();
        for _ in 0..MAX_TURNS_PER_POST {
            turns.push(heard(Channel::System, &"é".repeat(MAX_TURN_CHARS)));
        }
        let batch = turns.batch();
        let body = serde_json::to_vec(&nexus_client::meetings::AppendTurns { turns: batch.clone() }).expect("JSON");
        assert!(body.len() <= MAX_BODY_BYTES, "{} bytes", body.len());
        assert!(batch.len() < MAX_TURNS_PER_POST && !batch.is_empty());
        turns.sent(batch.len());
        assert_eq!(
            turns.batch()[0].seq,
            batch.len() as u64,
            "the rest goes in the next post"
        );
    }

    #[test]
    fn turns_are_cut_to_the_gateways_limits() {
        let mut turns = Turns::default();
        turns.push(heard(Channel::Mic, "   "));
        turns.push(Heard {
            speaker: "x".repeat(40),
            start_ms: 500,
            end_ms: 400,
            text: "é".repeat(MAX_TURN_CHARS + 3),
            ..heard(Channel::System, "")
        });
        turns.push(Heard {
            speaker: " ".into(),
            ..heard(Channel::Mic, " Yes. ")
        });
        let batch = turns.batch();
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[0].seq, 0);
        assert_eq!(batch[0].speaker.chars().count(), MAX_SPEAKER_CHARS);
        assert_eq!(batch[0].text.chars().count(), MAX_TURN_CHARS);
        assert_eq!(batch[0].end_ms, 500);
        assert_eq!((batch[1].speaker.as_str(), batch[1].text.as_str()), ("A", "Yes."));
    }

    #[test]
    fn forget_drops_every_pending_turn() {
        let mut turns = Turns::default();
        turns.push(heard(Channel::Mic, "One."));
        turns.forget();
        assert_eq!(turns.len(), 0);
        turns.push(heard(Channel::Mic, "Two."));
        assert_eq!(turns.batch()[0].seq, 1);
    }
}
