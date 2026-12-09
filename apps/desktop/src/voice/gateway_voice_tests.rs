use std::cell::{Cell, RefCell};
use std::rc::Rc;

use futures::channel::oneshot;

use super::*;
use crate::voice::speaker::best_voice;

fn sentence(words: usize, word: &str) -> String {
    let mut sentence = vec![word; words].join(" ");
    sentence.push('.');
    sentence
}

#[test]
fn the_first_piece_is_the_first_sentence_alone() {
    let pieces = pieces(
        "Sure. The build passed on main, and the deploy went out. Anything else?",
        MAX_PIECE,
    );
    assert_eq!(
        pieces,
        vec![
            "Sure.",
            "The build passed on main, and the deploy went out. Anything else?"
        ]
    );
}

#[test]
fn later_sentences_pack_into_pieces_of_at_most_the_limit() {
    // Ten sentences of 150 characters: the first alone, then three to a piece.
    let text: Vec<String> = (0..10).map(|_| sentence(25, "words")).collect();
    let pieces = pieces(&text.join(" "), MAX_PIECE);
    assert_eq!(pieces[0], text[0]);
    assert_eq!(pieces.len(), 1 + 3);
    for piece in &pieces {
        assert!(!piece.trim().is_empty());
        assert!(piece.encode_utf16().count() <= MAX_PIECE, "{} units", piece.len());
    }
    // Every word is said, in order.
    assert_eq!(pieces.join(" "), text.join(" "));
}

#[test]
fn a_long_sentence_with_no_stop_is_cut_at_a_word_boundary() {
    let text = vec!["abcdefghi"; 60].join(" "); // 599 characters, no stop.
    let pieces = pieces(&text, MAX_PIECE);
    assert_eq!(pieces.len(), 2);
    assert!(pieces[0].len() <= MAX_PIECE);
    assert!(
        pieces[0].ends_with("abcdefghi"),
        "cut inside a word: {:?}",
        &pieces[0][490..]
    );
    assert!(pieces[1].starts_with("abcdefghi"));
    assert_eq!(pieces.join(" "), text);
}

#[test]
fn a_word_longer_than_the_limit_is_cut_hard_on_a_char_boundary() {
    let text = "é".repeat(700);
    let pieces = pieces(&text, MAX_PIECE);
    assert_eq!(
        pieces.iter().map(|piece| piece.chars().count()).collect::<Vec<_>>(),
        [500, 200]
    );
}

#[test]
fn no_piece_is_empty_and_line_breaks_end_sentences() {
    assert!(pieces("", MAX_PIECE).is_empty());
    assert!(pieces("  \n\n ", MAX_PIECE).is_empty());
    assert_eq!(
        pieces("Done\n\n- one item\n- two items", MAX_PIECE),
        vec!["Done", "- one item - two items"]
    );
    // A stop inside a number or a name does not end a sentence; one before a closing quote does.
    assert_eq!(
        pieces("Version 1.2 shipped. He said \"yes.\" Then left.", MAX_PIECE),
        vec!["Version 1.2 shipped.", "He said \"yes.\" Then left."]
    );
}

#[test]
fn only_a_missing_key_or_used_up_minutes_keep_the_system_voice_for_the_call() {
    assert_eq!(Refusal::from_status(402), Refusal::UsedUp);
    assert_eq!(Refusal::from_status(503), Refusal::NotConfigured);
    assert_eq!(Refusal::from_status(502), Refusal::Upstream);
    assert_eq!(Refusal::from_status(400), Refusal::BadText);
    assert_eq!(Refusal::from_status(429), Refusal::Status(429));
    assert!(Refusal::UsedUp.for_the_call());
    assert!(Refusal::NotConfigured.for_the_call());
    for refusal in [
        Refusal::Upstream,
        Refusal::BadText,
        Refusal::Status(429),
        Refusal::Failed,
    ] {
        assert!(!refusal.for_the_call(), "{refusal:?}");
    }
}

/// What the fakes saw.
#[derive(Default)]
struct Seen {
    asked: Vec<String>,
    answers: Vec<oneshot::Sender<Result<Vec<u8>, Refusal>>>,
    played: Vec<Vec<u8>>,
    system: Vec<String>,
}

struct FakeSound(Rc<Cell<bool>>);

impl Sound for FakeSound {
    fn playing(&self) -> bool {
        self.0.get()
    }
    fn stop(&mut self) {
        self.0.set(false);
    }
}

struct FakeSystem(Rc<RefCell<Seen>>, Rc<Cell<bool>>);

impl Speaker for FakeSystem {
    fn speak(&mut self, text: &str) -> bool {
        self.0.borrow_mut().system.push(text.to_string());
        self.1.set(true);
        true
    }
    fn stop(&mut self) {
        self.1.set(false);
    }
    fn speaking(&self) -> bool {
        self.1.get()
    }
}

/// A voice on fakes: the record, whether the current sound plays, and whether the system voice speaks.
fn fake() -> (GatewayVoice, Rc<RefCell<Seen>>, Rc<Cell<bool>>, Rc<Cell<bool>>) {
    let seen = Rc::new(RefCell::new(Seen::default()));
    let playing = Rc::new(Cell::new(false));
    let system_speaking = Rc::new(Cell::new(false));
    let say: Say = Rc::new({
        let seen = seen.clone();
        move |text| {
            let (out, answer) = oneshot::channel();
            let mut seen = seen.borrow_mut();
            seen.asked.push(text);
            seen.answers.push(out);
            Fetching::new(answer, None)
        }
    });
    let play: Play = Box::new({
        let (seen, playing) = (seen.clone(), playing.clone());
        move |bytes| {
            seen.borrow_mut().played.push(bytes);
            playing.set(true);
            Some(Box::new(FakeSound(playing.clone())))
        }
    });
    let system = Box::new(FakeSystem(seen.clone(), system_speaking.clone()));
    (GatewayVoice::new(say, play, system), seen, playing, system_speaking)
}

fn answer(seen: &Rc<RefCell<Seen>>, piece: usize, said: Result<Vec<u8>, Refusal>) {
    let out = std::mem::replace(&mut seen.borrow_mut().answers[piece], oneshot::channel().0);
    out.send(said).ok();
}

const ANSWER: &str = "One. Two is here. Three is last.";

#[test]
fn plays_each_piece_in_turn_and_fetches_the_next_while_one_plays() {
    let (mut voice, seen, playing, _) = fake();
    assert!(voice.speak(&ANSWER.replace("Two is here. ", "")));
    assert_eq!(seen.borrow().asked, ["One."]);
    assert!(voice.speaking(), "speaking while the first piece is fetched");

    answer(&seen, 0, Ok(vec![1]));
    assert!(voice.speaking());
    assert_eq!(seen.borrow().played, [vec![1]]);
    assert_eq!(
        seen.borrow().asked,
        ["One.", "Three is last."],
        "the next piece is fetched while one plays"
    );

    answer(&seen, 1, Ok(vec![2]));
    assert!(voice.speaking());
    assert_eq!(
        seen.borrow().played.len(),
        1,
        "the next piece waits for the first to end"
    );
    playing.set(false);
    assert!(voice.speaking());
    assert_eq!(seen.borrow().played, [vec![1], vec![2]]);
    playing.set(false);
    assert!(!voice.speaking(), "done after the last piece");
}

#[test]
fn stop_ends_playback_and_drops_the_fetch() {
    let (mut voice, seen, playing, _) = fake();
    voice.speak(ANSWER);
    answer(&seen, 0, Ok(vec![1]));
    assert!(voice.speaking());
    voice.stop();
    assert!(!playing.get());
    assert!(!voice.speaking());
    assert!(
        seen.borrow().answers[1].is_canceled(),
        "the next piece's fetch is cancelled"
    );
}

#[test]
fn a_bad_gateway_says_the_rest_with_the_system_voice_for_this_answer_only() {
    let (mut voice, seen, playing, system) = fake();
    voice.speak(ANSWER);
    answer(&seen, 0, Ok(vec![1]));
    voice.speaking();
    answer(&seen, 1, Err(Refusal::Upstream));
    playing.set(false);
    assert!(voice.speaking());
    assert_eq!(seen.borrow().system, ["Two is here. Three is last."]);
    system.set(false);
    assert!(!voice.speaking());

    // The next answer tries the Gateway again.
    voice.speak("Hello.");
    assert_eq!(seen.borrow().asked.last().unwrap(), "Hello.");
}

#[test]
fn a_missing_key_keeps_the_system_voice_for_the_call() {
    let (mut voice, seen, _, system) = fake();
    voice.speak(ANSWER);
    answer(&seen, 0, Err(Refusal::NotConfigured));
    assert!(voice.speaking());
    assert_eq!(seen.borrow().system, [ANSWER]);
    system.set(false);
    assert!(!voice.speaking());

    assert!(voice.speak("Hello."));
    assert_eq!(seen.borrow().asked.len(), 1, "the Gateway is not asked again this call");
    assert_eq!(seen.borrow().system.last().unwrap(), "Hello.");
}

fn voices(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(id, locale)| (id.to_string(), locale.to_string()))
        .collect()
}

#[test]
fn the_system_voice_takes_the_best_english_voice_installed() {
    let compact = (
        "com.apple.voice.compact.en-US.Samantha".to_string(),
        "en_US".to_string(),
    );
    let installed = voices(&[
        ("com.apple.voice.compact.en-US.Samantha", "en_US"),
        ("com.apple.voice.enhanced.en-GB.Daniel", "en_GB"),
        ("com.apple.voice.enhanced.en-US.Evan", "en_US"),
        ("com.apple.voice.premium.fr-FR.Thomas", "fr_FR"),
        ("com.apple.speech.synthesis.voice.Bells", "en_US"),
    ]);
    assert_eq!(
        best_voice(&compact, &installed).as_deref(),
        Some("com.apple.voice.enhanced.en-US.Evan")
    );
    let mut with_premium = installed.clone();
    // The default's own English comes first, as on the phone; then premium before enhanced.
    with_premium.push(("com.apple.voice.premium.en-AU.Lee".into(), "en_AU".into()));
    assert_eq!(
        best_voice(&compact, &with_premium).as_deref(),
        Some("com.apple.voice.enhanced.en-US.Evan")
    );
    with_premium.push(("com.apple.voice.premium.en-US.Zoe".into(), "en_US".into()));
    assert_eq!(
        best_voice(&compact, &with_premium).as_deref(),
        Some("com.apple.voice.premium.en-US.Zoe")
    );

    // Only compact voices: keep the default. A default already enhanced is the person's choice.
    assert_eq!(best_voice(&compact, &installed[..1]), None);
    let chosen = ("com.apple.voice.enhanced.en-GB.Daniel".to_string(), "en_GB".to_string());
    assert_eq!(best_voice(&chosen, &with_premium), None);
}
