//! Broken client frames, to test that a server's reader never fails on what an app sends.
//!
//! The frames come from the conformance scenarios, changed at random. The same seed gives the same frames, so a
//! failure repeats. A server's own test sends them over its real socket, and [`Sent::judge`] says whether what it
//! heard back is right.

use serde_json::{Map, Value};

use crate::conformance::{Received, Step, bundled};
use crate::envelope::ServerFrame;
use crate::ops::{self, Operation as _};

/// What a server may close with after a broken frame: it is not a call (1008), or it is too long (1009).
const CLOSES: &[u16] = &[1008, 1009];

/// Whole numbers and texts on the edge of what a field takes.
const NUMBERS: &[f64] = &[-1.0, 0.0, 0.5, 4_294_967_296.0, 9_007_199_254_740_992.0, 1e300];
const TEXTS: &[&str] = &[
    "",
    " ",
    "\0",
    "../../etc/passwd",
    "%s",
    "ʼ\u{202e}\u{1f980}",
    "null",
    "0",
    "cs_",
    "'; --",
];

/// One frame an app sends.
#[derive(Debug, Clone, PartialEq)]
pub enum Sent {
    Text(String),
    Binary(Vec<u8>),
}

impl Sent {
    /// The number of the call, when the frame is one: the server must answer it. Any other frame has none.
    pub fn call(&self) -> Option<u64> {
        let Sent::Text(text) = self else {
            return None;
        };
        let frame: Value = serde_json::from_str(text).ok()?;
        frame.get("call")?.as_str()?;
        frame.get("id")?.as_u64()
    }

    /// Whether `heard` is right: everything that came after this frame on a connection past its hello. The app sent a
    /// `ping` with the number `probe` after the frame, and read until the server closed, or answered the `ping` and
    /// [`Sent::call`].
    pub fn judge(&self, heard: &[Received], probe: u64) -> Result<(), String> {
        let call = self.call().filter(|call| *call != probe);
        let (mut answers, mut alive, mut closed) = (0, false, false);
        for received in heard {
            let frame = match received {
                Received::Closed(code) if CLOSES.contains(code) => {
                    closed = true;
                    continue;
                }
                Received::Closed(code) => return Err(format!("closed with {code}")),
                Received::Quiet => return Err("no answer".to_owned()),
                Received::Frame(frame) => frame,
            };
            match serde_json::from_value(frame.clone()) {
                Err(error) => return Err(format!("not a server's frame ({error}): {frame}")),
                Ok(ServerFrame::Error { error, .. }) if error.code == "server_error" => {
                    return Err(format!("the server failed: {frame}"));
                }
                Ok(ServerFrame::Ok { id, .. } | ServerFrame::Error { id: Some(id), .. }) => {
                    alive |= id == probe;
                    answers += usize::from(Some(id) == call);
                }
                Ok(_) => {}
            }
        }
        match call {
            Some(call) if closed => Err(format!("closed on the call {call}")),
            Some(call) if answers != 1 => Err(format!("{answers} answers to the call {call}")),
            _ if closed || alive => Ok(()),
            _ => Err("neither closed nor answers a ping".to_owned()),
        }
    }
}

/// Broken frames without end.
#[derive(Debug, Clone)]
pub struct Frames {
    seeds: Vec<Value>,
    sessions: Vec<String>,
    dice: Dice,
    next_id: u64,
}

impl Frames {
    /// Frames that name `sessions`, which the server has. With none, they name the scenarios' own.
    ///
    /// Errors: a bundled scenario does not parse.
    pub fn new(seed: u64, sessions: &[&str]) -> Result<Frames, String> {
        let steps = bundled()?.into_iter().flat_map(|scenario| scenario.steps);
        let seeds = steps.filter_map(|step| match step {
            // A turn's `waitMs` holds its answer for real time.
            Step::Send(frame) if frame["call"] != ops::GetTurn::INFO.name => Some(frame),
            _ => None,
        });
        Ok(Frames {
            seeds: seeds.collect(),
            sessions: sessions.iter().map(|&session| session.to_owned()).collect(),
            dice: Dice(seed),
            next_id: 1,
        })
    }

    fn whole(&mut self) -> Value {
        let mut frame = self.dice.pick(&self.seeds).cloned().unwrap_or_default();
        if frame.get("id").is_some() {
            frame["id"] = self.next_id.into();
            self.next_id += 1;
        }
        // The sessions stay, so later frames reach them too.
        if frame["call"] != ops::DeleteSession::INFO.name
            && let Some(session) = frame.pointer_mut("/args/session")
            && let Some(ours) = self.dice.pick(&self.sessions)
        {
            *session = ours.clone().into();
        }
        frame
    }

    fn value(&mut self) -> Value {
        match self.dice.below(8) {
            0 => Value::Null,
            1 => true.into(),
            2 => (*self.dice.pick(NUMBERS).unwrap_or(&0.0)).into(),
            3 => u64::MAX.into(),
            4 => Value::Array(vec![Value::Null, Value::Object(Map::new())]),
            5 => Value::Object(Map::from_iter([("kind".to_owned(), "x".into())])),
            6 => "x".repeat(70_000).into(),
            _ => (*self.dice.pick(TEXTS).unwrap_or(&"")).into(),
        }
    }

    /// Changes one place in `value`, somewhere below it.
    fn break_in(&mut self, value: &mut Value) {
        let deeper = self.dice.below(4) > 0;
        match value {
            Value::Object(fields) if !fields.is_empty() => {
                let at = self.dice.below(fields.len());
                let Some(key) = fields.keys().nth(at).cloned() else {
                    return;
                };
                if deeper && let Some(field) = fields.get_mut(&key) {
                    return self.break_in(field);
                }
                match self.dice.below(3) {
                    0 => drop(fields.shift_remove(&key)),
                    1 => drop(fields.insert(format!("{key}\u{0}"), Value::Null)),
                    _ => {
                        let value = self.value();
                        fields.insert(key, value);
                    }
                }
            }
            Value::Array(items) if deeper && !items.is_empty() => {
                let at = self.dice.below(items.len());
                self.break_in(&mut items[at]);
            }
            _ => *value = self.value(),
        }
    }

    /// Changes the text itself, so it is often no JSON.
    fn break_text(&mut self, text: &str) -> String {
        let mut letters: Vec<char> = text.chars().collect();
        let at = self.dice.below(letters.len().max(1));
        match self.dice.below(6) {
            0 => letters.truncate(at),
            1 => letters.insert(
                at,
                *self
                    .dice
                    .pick(&['{', '"', '\\', '\0', ',', '9', '\u{fffd}'])
                    .unwrap_or(&'"'),
            ),
            2 => drop(letters.get(at).is_some().then(|| letters.remove(at))),
            // Half of a character's pair, which JSON can spell and a string cannot hold.
            3 => return text.replacen(":\"", ":\"\\ud800", 1),
            // Deeper than any reader's stack.
            4 => return format!("{{\"id\":1,\"call\":\"ping\",\"args\":{}", "[".repeat(100_000)),
            // The same key twice.
            _ => return text.replacen('{', "{\"id\":7,\"call\":\"ping\",", 1),
        }
        letters.into_iter().collect()
    }
}

impl Iterator for Frames {
    type Item = Sent;

    fn next(&mut self) -> Option<Sent> {
        let mut frame = self.whole();
        if self.dice.below(50) == 0 {
            return Some(Sent::Binary(frame.to_string().into_bytes()));
        }
        // Some frames stay whole, so the broken ones come between calls that work.
        for _ in 0..self.dice.below(4) {
            self.break_in(&mut frame);
        }
        let text = frame.to_string();
        Some(Sent::Text(match self.dice.below(4) {
            0 => self.break_text(&text),
            _ => text,
        }))
    }
}

/// Numbers that only look random (SplitMix64).
#[derive(Debug, Clone)]
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        let limit = u64::try_from(limit.max(1)).unwrap_or(1);
        usize::try_from(mixed % limit).unwrap_or(0)
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        items.get(self.below(items.len()))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::envelope::ClientFrame;

    /// The frame types take any text without a panic, and what they take they write back the same.
    #[test]
    fn the_frame_types_take_any_text() {
        let (mut calls, mut broken) = (0, 0);
        for sent in Frames::new(1, &[]).expect("the scenarios").take(5_000) {
            let Sent::Text(text) = &sent else { continue };
            let _ = serde_json::from_str::<ServerFrame>(text);
            let Ok(frame) = serde_json::from_str::<ClientFrame>(text) else {
                broken += 1;
                continue;
            };
            if let ClientFrame::Call(call) = &frame {
                assert_eq!(sent.call(), Some(call.id), "{text:.200}");
                calls += 1;
            }
            let written = serde_json::to_string(&frame).expect("written");
            let again: ClientFrame = serde_json::from_str(&written).expect("read again");
            assert_eq!(again, frame, "{text:.200}");
        }
        // Both kinds come often, or a server's test proves little.
        assert!(calls > 1_000 && broken > 500, "{calls} calls, {broken} broken");
    }

    #[test]
    fn a_seed_gives_the_same_frames() {
        let frames = |seed| {
            Frames::new(seed, &[])
                .expect("the scenarios")
                .take(50)
                .collect::<Vec<_>>()
        };
        assert_eq!(frames(3), frames(3));
        assert_ne!(frames(3), frames(4));
    }

    #[test]
    fn it_judges_what_a_server_says() {
        let call = Sent::Text(json!({"id": 5, "call": "x"}).to_string());
        let not_a_call = Sent::Text("{".to_owned());
        let ok = |id: u64| Received::Frame(json!({"id": id, "ok": {}}));
        let failed = Received::Frame(json!({"id": 5, "error": {
            "type": "api_error", "code": "server_error", "message": "m"}}));
        assert_eq!(call.judge(&[ok(9), ok(5)], 9), Ok(()));
        assert_eq!(not_a_call.judge(&[ok(9)], 9), Ok(()));
        assert_eq!(not_a_call.judge(&[Received::Closed(1008)], 9), Ok(()));
        for wrong in [
            vec![ok(9)],
            vec![ok(5), ok(5), ok(9)],
            vec![Received::Closed(1008)],
            vec![failed, ok(9)],
            vec![Received::Quiet],
        ] {
            assert!(call.judge(&wrong, 9).is_err(), "{wrong:?}");
        }
        assert!(not_a_call.judge(&[Received::Closed(1006)], 9).is_err());
        assert!(not_a_call.judge(&[], 9).is_err());
    }
}
