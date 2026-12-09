//! Nexus's voice from the Gateway: ElevenLabs says the answer (`POST /v1/chat/voice-speech`), as the phone's
//! `voice-gateway.ts` does. The answer goes in pieces of at most 500 characters, split at sentence ends; the first
//! piece is the first sentence alone, so the voice starts fast. Piece 1 is fetched and played, and each next piece is
//! fetched while the one before it plays. The MP3 plays through AVFoundation's `AVAudioPlayer`, which decodes it.
//!
//! When the Gateway refuses a piece, the system voice (`speaker.rs`) says the rest of the answer. A 503 (no ElevenLabs
//! key) or a 402 (the voice minutes are used up) keeps the system voice for the rest of the call.
//!
//! The pane polls [`Speaker::speaking`] on the main thread: each poll also moves the pieces on, so nothing here needs
//! a task of its own. The fetches run on the Gateway's runtime; dropping one cancels it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use futures::channel::oneshot;

use super::speaker::Speaker;

/// The longest piece, in UTF-16 units: the Gateway's limit, counted the way the web counts it.
pub const MAX_PIECE: usize = nexus_client::chat::VOICE_SPEECH_MAX_CHARS;

/// Why the Gateway did not say a piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    /// 402: the voice minutes or the balance are used up, or the bill is past due.
    UsedUp,
    /// 503: the Gateway has no ElevenLabs key.
    NotConfigured,
    /// 502: ElevenLabs refused or did not answer.
    Upstream,
    /// 400: the text was empty or too long.
    BadText,
    /// Any other status, such as 429.
    Status(u16),
    /// No answer: the network, a signed-out account, or audio that would not play.
    Failed,
}

impl Refusal {
    pub fn from_status(status: u16) -> Refusal {
        match status {
            402 => Refusal::UsedUp,
            503 => Refusal::NotConfigured,
            502 => Refusal::Upstream,
            400 => Refusal::BadText,
            status => Refusal::Status(status),
        }
    }

    /// Whether the system voice says the rest of the call, not only the rest of this answer.
    pub fn for_the_call(self) -> bool {
        matches!(self, Refusal::UsedUp | Refusal::NotConfigured)
    }
}

/// One piece being fetched: its MP3 bytes when they come. Dropping it cancels the fetch.
pub struct Fetching {
    answer: oneshot::Receiver<Result<Vec<u8>, Refusal>>,
    _cancel: Option<Box<dyn Send>>,
}

impl Fetching {
    pub fn new(answer: oneshot::Receiver<Result<Vec<u8>, Refusal>>, cancel: Option<Box<dyn Send>>) -> Fetching {
        Fetching {
            answer,
            _cancel: cancel,
        }
    }

    /// A fetch already answered with `refusal`.
    pub fn refused(refusal: Refusal) -> Fetching {
        let (out, answer) = oneshot::channel();
        // The receiver is right here: the send cannot fail.
        out.send(Err(refusal)).ok();
        Fetching::new(answer, None)
    }

    /// The answer if it came, `None` while it is still coming.
    fn poll(&mut self) -> Option<Result<Vec<u8>, Refusal>> {
        match self.answer.try_recv() {
            Ok(answer) => answer,
            Err(oneshot::Canceled) => Some(Err(Refusal::Failed)),
        }
    }
}

/// Fetch one piece's speech.
pub type Say = Rc<dyn Fn(String) -> Fetching>;

/// Aborts its task when dropped.
struct Abort(tokio::task::AbortHandle);

impl Drop for Abort {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Fetch `text`'s speech from the Gateway on `runtime`.
pub fn fetch(runtime: &tokio::runtime::Handle, client: nexus_client::Client, text: String) -> Fetching {
    let (out, answer) = oneshot::channel();
    let task = runtime.spawn(async move {
        let body = serde_json::to_vec(&serde_json::json!({ "text": text })).unwrap_or_default();
        let said = client
            .exchange(
                nexus_client::Method::POST,
                nexus_client::chat::VOICE_SPEECH,
                &[("accept".to_string(), "audio/mpeg".to_string())],
                Some(body.into()),
            )
            .await;
        let said = match said {
            Ok(exchange) if (200..300).contains(&exchange.status) => Ok(exchange.body.to_vec()),
            Ok(exchange) => Err(Refusal::from_status(exchange.status)),
            Err(_) => Err(Refusal::Failed),
        };
        // A voice that stopped no longer listens.
        out.send(said).ok();
    });
    Fetching::new(answer, Some(Box::new(Abort(task.abort_handle()))))
}

/// Split an answer into the pieces the Gateway says: at sentence ends, the first sentence alone, then as many whole
/// sentences as fit in `max`. A sentence longer than `max` is cut at a word boundary. No piece is empty.
pub fn pieces(text: &str, max: usize) -> Vec<String> {
    let parts: Vec<String> = sentences(text).iter().flat_map(|sentence| cut(sentence, max)).collect();
    let mut parts = parts.into_iter();
    let mut pieces: Vec<String> = parts.next().into_iter().collect();
    let mut current = String::new();
    for part in parts {
        if !current.is_empty() && units(&current) + 1 + units(&part) > max {
            pieces.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(&part);
    }
    if !current.is_empty() {
        pieces.push(current);
    }
    pieces
}

/// UTF-16 units: the length the Gateway's limit counts.
fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The sentences of `text`, trimmed: each ends at `.`, `!`, `?` or `…` (with any closing quote or bracket) followed by
/// a space, or at a line break.
fn sentences(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut current = String::new();
    let mut ended = false;
    for char in text.chars() {
        if char == '\n' || (ended && char.is_whitespace()) {
            let sentence = current.trim();
            if !sentence.is_empty() {
                sentences.push(sentence.to_string());
            }
            current.clear();
            ended = false;
            continue;
        }
        current.push(char);
        if matches!(char, '.' | '!' | '?' | '…') {
            ended = true;
        } else if !matches!(char, '"' | '\'' | '”' | '’' | ')' | ']') {
            ended = false;
        }
    }
    let sentence = current.trim();
    if !sentence.is_empty() {
        sentences.push(sentence.to_string());
    }
    sentences
}

/// `sentence` in parts of at most `max` units, each cut at the last space when one falls in its second half
/// (`answer-text.ts`'s `speechChunks`), else at `max`.
fn cut(sentence: &str, max: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = sentence.trim();
    while units(rest) > max {
        // The longest prefix that fits, on a char boundary.
        let mut fit = 0;
        let mut used = 0;
        for (at, char) in rest.char_indices() {
            if used + char.len_utf16() > max {
                break;
            }
            used += char.len_utf16();
            fit = at + char.len_utf8();
        }
        let end = match rest[..fit].rfind(' ') {
            Some(space) if units(&rest[..space]) > max / 2 => space,
            _ => fit,
        };
        parts.push(rest[..end].trim_end().to_string());
        rest = rest[end..].trim_start();
    }
    if !rest.is_empty() {
        parts.push(rest.to_string());
    }
    parts
}

/// A piece playing.
pub trait Sound {
    fn playing(&self) -> bool;
    fn stop(&mut self);
}

/// Start playing MP3 bytes; `None` when they cannot play.
pub type Play = Box<dyn Fn(Vec<u8>) -> Option<Box<dyn Sound>>>;

/// The Gateway's voice, with the system voice to fall back on.
pub fn voice(say: Say, system: Box<dyn Speaker>) -> Box<dyn Speaker> {
    Box::new(GatewayVoice::new(say, Box::new(player::play), system))
}

pub struct GatewayVoice {
    say: Say,
    play: Play,
    run: RefCell<Run>,
}

struct Run {
    system: Box<dyn Speaker>,
    /// The Gateway refused for the call (503, 402): the system voice says every answer.
    system_only: bool,
    active: bool,
    /// The system voice says the rest of this answer.
    system_speaking: bool,
    /// The pieces not fetched yet.
    queue: VecDeque<String>,
    /// The next piece, being fetched, with its text in case the system voice must say it.
    next: Option<(String, Fetching)>,
    sound: Option<Box<dyn Sound>>,
}

impl GatewayVoice {
    pub fn new(say: Say, play: Play, system: Box<dyn Speaker>) -> GatewayVoice {
        GatewayVoice {
            say,
            play,
            run: RefCell::new(Run {
                system,
                system_only: false,
                active: false,
                system_speaking: false,
                queue: VecDeque::new(),
                next: None,
                sound: None,
            }),
        }
    }
}

/// Move the pieces on: start the next one when one ends, fetch ahead. Whether the voice still speaks.
fn advance(say: &Say, play: &Play, run: &mut Run) -> bool {
    if !run.active {
        return false;
    }
    loop {
        if run.system_speaking {
            if run.system.speaking() {
                return true;
            }
            run.system_speaking = false;
            run.active = false;
            return false;
        }
        if let Some(sound) = &run.sound {
            if sound.playing() {
                fetch_ahead(say, run);
                return true;
            }
            run.sound = None;
        }
        let Some((text, fetching)) = run.next.as_mut() else {
            if !fetch_ahead(say, run) {
                run.active = false;
                return false;
            }
            continue;
        };
        let Some(answer) = fetching.poll() else {
            return true;
        };
        let text = std::mem::take(text);
        run.next = None;
        match answer.and_then(|bytes| play(bytes).ok_or(Refusal::Failed)) {
            Ok(sound) => run.sound = Some(sound),
            Err(refusal) => return fall_back(run, text, refusal),
        }
    }
}

/// Start fetching the next piece, unless one is already coming. False when no piece is left.
fn fetch_ahead(say: &Say, run: &mut Run) -> bool {
    if run.next.is_some() {
        return true;
    }
    let Some(piece) = run.queue.pop_front() else {
        return false;
    };
    run.next = Some((piece.clone(), say(piece)));
    true
}

/// The Gateway refused `text`'s piece: the system voice says it and the rest of the answer in one go.
fn fall_back(run: &mut Run, text: String, refusal: Refusal) -> bool {
    eprintln!("nexus-desktop-gpui: voice: the Gateway's voice refused ({refusal:?}); the system voice says the rest");
    if refusal.for_the_call() {
        run.system_only = true;
    }
    let rest: Vec<String> = std::iter::once(text).chain(run.queue.drain(..)).collect();
    run.system_speaking = run.system.speak(&rest.join(" "));
    run.active = run.system_speaking;
    run.active
}

impl Speaker for GatewayVoice {
    fn speak(&mut self, text: &str) -> bool {
        self.stop();
        let Self { say, play, run } = self;
        let run = run.get_mut();
        if run.system_only {
            run.system_speaking = run.system.speak(text);
            run.active = run.system_speaking;
            return run.active;
        }
        let pieces = pieces(text, MAX_PIECE);
        if pieces.is_empty() {
            return false;
        }
        run.queue = pieces.into();
        run.active = true;
        advance(say, play, run)
    }

    fn stop(&mut self) {
        let run = self.run.get_mut();
        if let Some(mut sound) = run.sound.take() {
            sound.stop();
        }
        // Dropping the fetch cancels it.
        run.next = None;
        run.queue.clear();
        run.system.stop();
        run.system_speaking = false;
        run.active = false;
    }

    fn speaking(&self) -> bool {
        advance(&self.say, &self.play, &mut self.run.borrow_mut())
    }
}

/// MP3 playback with AVFAudio's `AVAudioPlayer`, called by name through `objc2`: the typed binding would add a crate
/// for four messages. A Mac without the class plays nothing, and the system voice speaks instead.
#[cfg(target_os = "macos")]
mod player {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::NSData;

    use super::Sound;

    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {}

    struct Player(Retained<AnyObject>);

    impl Sound for Player {
        fn playing(&self) -> bool {
            // SAFETY: `isPlaying` takes nothing and answers a BOOL.
            unsafe { msg_send![&*self.0, isPlaying] }
        }

        fn stop(&mut self) {
            // SAFETY: `stop` takes nothing and answers nothing.
            unsafe { msg_send![&*self.0, stop] }
        }
    }

    pub fn play(bytes: Vec<u8>) -> Option<Box<dyn Sound>> {
        let class = AnyClass::get(c"AVAudioPlayer")?;
        let data = NSData::from_vec(bytes);
        // SAFETY: `+alloc` then `-initWithData:error:` (an `NSData`, and a nil error pointer) as AVAudioPlayer declares
        // them; it answers nil for audio it cannot read.
        let player: Option<Retained<AnyObject>> = unsafe {
            let allocated: objc2::rc::Allocated<AnyObject> = msg_send![class, alloc];
            msg_send![allocated, initWithData: &*data, error: std::ptr::null_mut::<*mut AnyObject>()]
        };
        let player = player?;
        // SAFETY: `play` takes nothing and answers a BOOL.
        let started: bool = unsafe { msg_send![&*player, play] };
        started.then(|| Box::new(Player(player)) as Box<dyn Sound>)
    }
}

#[cfg(not(target_os = "macos"))]
mod player {
    use super::Sound;

    pub fn play(_: Vec<u8>) -> Option<Box<dyn Sound>> {
        None
    }
}

#[cfg(test)]
#[path = "gateway_voice_tests.rs"]
mod tests;
