//! The real streams: the microphone through voice mode's ears (`nexus_desktop_voice::ears`), and the system audio
//! through the tap (`tap.rs`). Each streams 16 kHz PCM to the speech service with its own meeting token, and opens a
//! new token's socket when a session ends, as voice mode does. The Gateway never carries audio, and nothing is
//! written to disk.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use futures::channel::mpsc::UnboundedSender;
use tokio::sync::{mpsc, oneshot};

use nexus_client::meetings::Channel;
use nexus_desktop_services::dictation::{DictationEvent, Problem};
use nexus_desktop_voice::ears::{self, Streamed, Token, Wire};

use crate::api::{ApiError, MeetingsApi};
use crate::capture::{Failure, System, SystemOff};
use crate::streams::{AudioStreams, StreamEvent};

/// The streams of the app's Gateway.
pub struct LiveStreams {
    runtime: tokio::runtime::Handle,
    api: Arc<dyn MeetingsApi>,
}

impl LiveStreams {
    pub fn shared(runtime: tokio::runtime::Handle, api: Arc<dyn MeetingsApi>) -> Arc<dyn AudioStreams> {
        Arc::new(LiveStreams { runtime, api })
    }
}

/// A new meeting token's socket address for `channel`, each time it is called.
pub fn token(api: Arc<dyn MeetingsApi>, id: &str, channel: Channel) -> Token {
    let id = id.to_string();
    Arc::new(move || {
        let ask = api.voice_socket(&id, channel);
        Box::pin(async move {
            ask.await.map_err(|error| match error {
                ApiError::Status(503) => Problem::Unavailable,
                ApiError::Meeting(_) | ApiError::Status(_) | ApiError::Network => Problem::Failed,
            })
        })
    })
}

/// What a microphone problem means for the capture.
pub fn mic_failure(problem: Problem) -> Failure {
    match problem {
        Problem::Denied => Failure::MicRefused,
        Problem::NoMicrophone => Failure::NoMicrophone,
        Problem::Unavailable | Problem::Failed => Failure::SpeechLost,
    }
}

fn send(events: &UnboundedSender<StreamEvent>, event: StreamEvent) {
    // A capture that closed its streams no longer listens.
    events.unbounded_send(event).ok();
}

/// Stream `audio` on `channel` through `token`'s sockets until `stop`, passing each socket and message on.
async fn speak(
    channel: Channel,
    token: &Token,
    socket: ears::Socket,
    audio: &mut mpsc::UnboundedReceiver<Vec<i16>>,
    stop: &mut oneshot::Receiver<()>,
    events: &UnboundedSender<StreamEvent>,
) -> Streamed {
    let mut listen = |wire: Wire<'_>| {
        match wire {
            Wire::Opened => send(events, StreamEvent::Socket(channel)),
            Wire::Text(text) => send(events, StreamEvent::Message(channel, text.into())),
        }
        !events.is_closed()
    };
    ears::stream(token, socket, audio, stop, &mut listen).await
}

/// What closes both streams when the capture drops it.
struct Open {
    _mic: oneshot::Sender<()>,
    _system: oneshot::Sender<()>,
    running: Arc<AtomicBool>,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

impl AudioStreams for LiveStreams {
    fn open(&self, id: &str, events: UnboundedSender<StreamEvent>) -> Box<dyn Send> {
        let running = Arc::new(AtomicBool::new(true));
        let (mic_stop, mic_stopped) = oneshot::channel();
        let (system_stop, system_stopped) = oneshot::channel();
        self.runtime.spawn(microphone(
            token(self.api.clone(), id, Channel::Mic),
            running.clone(),
            mic_stopped,
            events.clone(),
        ));
        self.runtime.spawn(system(
            token(self.api.clone(), id, Channel::System),
            running.clone(),
            system_stopped,
            events,
        ));
        Box::new(Open {
            _mic: mic_stop,
            _system: system_stop,
            running,
        })
    }
}

async fn microphone(
    token: Token,
    running: Arc<AtomicBool>,
    mut stop: oneshot::Receiver<()>,
    events: UnboundedSender<StreamEvent>,
) {
    let (audio_tx, mut audio) = mpsc::unbounded_channel();
    let (opened_tx, opened) = oneshot::channel();
    let quiet: Arc<dyn Fn(DictationEvent) + Send + Sync> = Arc::new(|_| {});
    let thread = std::thread::Builder::new()
        .name("nexus-meeting-mic".into())
        .spawn(move || ears::microphone(audio_tx, opened_tx, running, quiet));
    if thread.is_err() {
        return send(&events, StreamEvent::MicFailed(Failure::SpeechLost));
    }
    // The microphone opens while the token is fetched, so the first words are not lost.
    let first = ears::connect(&token).await;
    match opened.await {
        Ok(Ok(())) => {}
        Ok(Err(problem)) => return send(&events, StreamEvent::MicFailed(mic_failure(problem))),
        Err(_) => return send(&events, StreamEvent::MicFailed(Failure::SpeechLost)),
    }
    let socket = match first {
        Ok(socket) => socket,
        Err(problem) => return send(&events, StreamEvent::MicFailed(mic_failure(problem))),
    };
    send(&events, StreamEvent::MicOpened);
    if speak(Channel::Mic, &token, socket, &mut audio, &mut stop, &events).await == Streamed::Lost {
        send(&events, StreamEvent::MicFailed(Failure::SpeechLost));
    }
}

async fn system(
    token: Token,
    running: Arc<AtomicBool>,
    mut stop: oneshot::Receiver<()>,
    events: UnboundedSender<StreamEvent>,
) {
    if !crate::system_audio::this_mac_supports_taps() {
        return send(&events, StreamEvent::System(System::Off(SystemOff::Unsupported)));
    }
    #[cfg(target_os = "macos")]
    {
        let (audio_tx, mut audio) = mpsc::unbounded_channel();
        let (opened_tx, opened) = oneshot::channel();
        let watching = events.clone();
        let thread = std::thread::Builder::new()
            .name("nexus-meeting-tap".into())
            .spawn(move || run_tap(audio_tx, opened_tx, running, watching));
        if thread.is_err() || !matches!(opened.await, Ok(true)) {
            return send(&events, StreamEvent::System(System::Off(SystemOff::Refused)));
        }
        let socket = match ears::connect(&token).await {
            Ok(socket) => socket,
            Err(_) => return send(&events, StreamEvent::System(System::Off(SystemOff::Lost))),
        };
        if speak(Channel::System, &token, socket, &mut audio, &mut stop, &events).await == Streamed::Lost {
            send(&events, StreamEvent::System(System::Off(SystemOff::Lost)));
        }
    }
    #[cfg(not(target_os = "macos"))]
    drop((token, running, &mut stop));
}

/// The tap's thread: open the tap, feed the resampler, watch its callbacks once a second, close it when `running`
/// goes false.
#[cfg(target_os = "macos")]
fn run_tap(
    audio: mpsc::UnboundedSender<Vec<i16>>,
    opened: oneshot::Sender<bool>,
    running: Arc<AtomicBool>,
    events: UnboundedSender<StreamEvent>,
) {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use crate::system_audio::Watch;

    let watch = Arc::new(Mutex::new(Watch::new(Instant::now())));
    let heard = watch.clone();
    // The rate is known only once the tap is open: the resampler is made on the first callback.
    let rate = Arc::new(std::sync::OnceLock::new());
    let tap_rate = rate.clone();
    let mut resampler = None;
    let sink = Box::new(move |samples: &[f32]| {
        if let Ok(mut watch) = heard.lock() {
            watch.heard(Instant::now(), samples);
        }
        let Some(&rate) = tap_rate.get() else { return };
        let resampler = resampler
            .get_or_insert_with(|| nexus_desktop_services::dictation::Resampler::new(rate, audio.clone(), |_| {}));
        resampler.push(samples.iter().copied());
    });
    let tap = match crate::tap::Tap::open(sink) {
        Ok(tap) => tap,
        Err(error) => {
            log::warn!("meeting capture: the system audio tap did not open ({error:?})");
            opened.send(false).ok();
            return;
        }
    };
    rate.set(tap.rate.round() as u32).ok();
    if opened.send(true).is_err() {
        return;
    }
    while running.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_secs(1));
        let change = watch.lock().ok().and_then(|mut watch| watch.check(Instant::now()));
        if let Some(system) = change {
            send(&events, StreamEvent::System(system));
            if matches!(system, System::Off(_)) {
                break;
            }
        }
    }
    drop(tap);
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
