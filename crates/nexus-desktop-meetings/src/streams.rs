//! The two audio streams of a capture, behind a trait: the microphone and the system audio, each streamed to the speech
//! service with its own meeting token. The real ones are `live.rs`; tests use [`FakeStreams`].
//!
//! Each stream tells the capture what happens through one channel of [`StreamEvent`]s. Dropping the handle that
//! [`AudioStreams::open`] answers closes both streams.

use futures::channel::mpsc::UnboundedSender;
use nexus_client::meetings::Channel;

use crate::capture::{Failure, System};

/// What a stream tells the capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamEvent {
    /// The microphone and its speech socket are open.
    MicOpened,
    /// The microphone stream could not open, or broke and did not come back.
    MicFailed(Failure),
    /// The system audio stream changed.
    System(System),
    /// A new speech socket opened on `channel`: its turns count from zero, and its clock starts now.
    Socket(Channel),
    /// One message from the speech service on `channel`, as sent.
    Message(Channel, String),
}

/// Opens a capture's streams.
pub trait AudioStreams: Send + Sync + 'static {
    /// Open both streams for meeting `id`. Their events go to `events`; dropping the answer closes them.
    fn open(&self, id: &str, events: UnboundedSender<StreamEvent>) -> Box<dyn Send>;
}

/// The fake's opens: the meeting and its events' sender.
#[cfg(any(test, feature = "test-support"))]
type Opened = std::sync::Arc<std::sync::Mutex<Vec<(String, UnboundedSender<StreamEvent>)>>>;

/// Streams for tests: each open hands its sender to the test, which plays the events.
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Default)]
pub struct FakeStreams {
    opened: Opened,
    open: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

#[cfg(any(test, feature = "test-support"))]
struct Open(std::sync::Arc<std::sync::atomic::AtomicUsize>);

#[cfg(any(test, feature = "test-support"))]
impl Drop for Open {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(any(test, feature = "test-support"))]
impl FakeStreams {
    /// Play `event` on the streams opened last.
    pub fn play(&self, event: StreamEvent) {
        let opened = self.opened.lock().expect("the fake's lock");
        if let Some((_, events)) = opened.last() {
            events.unbounded_send(event).ok();
        }
    }

    /// The meetings streams were opened for, in order.
    pub fn opened_for(&self) -> Vec<String> {
        let opened = self.opened.lock().expect("the fake's lock");
        opened.iter().map(|(id, _)| id.clone()).collect()
    }

    /// Whether streams are open now.
    pub fn is_open(&self) -> bool {
        self.open.load(std::sync::atomic::Ordering::SeqCst) > 0
    }
}

#[cfg(any(test, feature = "test-support"))]
impl AudioStreams for FakeStreams {
    fn open(&self, id: &str, events: UnboundedSender<StreamEvent>) -> Box<dyn Send> {
        self.opened.lock().expect("the fake's lock").push((id.into(), events));
        self.open.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::new(Open(self.open.clone()))
    }
}
