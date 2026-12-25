//! A Gateway that has its core protocol switched off is asked again only after an hour. Each try costs it a `503
//! core_socket_off`, and the client by itself tries again within seconds.

use std::convert::Infallible;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures::{SinkExt as _, stream};
use nexus_protocol_client::transport::{Incoming, Socket};
use nexus_protocol_client::{BoxFuture, Transport};
use web_time::Instant;

/// How long the app leaves such a Gateway alone.
pub const HOLD: Duration = Duration::from_secs(60 * 60);
/// Try Again Later (RFC 6455). The error before it says how long.
const TRY_LATER: u16 = 1013;

/// Until when nothing opens the core protocol's socket. The transport reads it; whoever learns that the protocol is off
/// starts it.
#[derive(Debug, Clone, Default)]
pub struct Hold(Arc<Mutex<Option<Instant>>>);

impl Hold {
    /// The Gateway said that its core protocol is off.
    pub fn start(&self, now: Instant) {
        *self.until() = Some(now + HOLD);
    }

    /// How long the hold lasts after `now`. None: it is over, or there is none.
    pub fn left(&self, now: Instant) -> Option<Duration> {
        let until = (*self.until())?;
        until.checked_duration_since(now).filter(|left| !left.is_zero())
    }

    fn until(&self) -> MutexGuard<'_, Option<Instant>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `inner`, except while `hold` lasts: then each socket is only a refusal, said here, and nothing goes to Gateway.
pub struct Held<T> {
    pub inner: T,
    pub hold: Hold,
}

impl<T: Transport> Transport for Held<T> {
    fn open(&self) -> BoxFuture<Result<Socket, String>> {
        let Some(left) = self.hold.left(Instant::now()) else {
            return self.inner.open();
        };
        let frames = stream::iter([Incoming::Text(refusal(left)), Incoming::Closed(Some(TRY_LATER))]);
        let sent = futures::sink::drain().sink_map_err(|never: Infallible| match never {});
        Box::pin(std::future::ready(Ok(Socket::new(sent, frames))))
    }
}

/// A `server_error` with its wait. The client waits that long, at most ten minutes, and then opens a socket again.
fn refusal(left: Duration) -> String {
    let wait = u64::try_from(left.as_millis()).unwrap_or(u64::MAX);
    let error = serde_json::json!({
        "type": "server_error",
        "code": "core_socket_off",
        "message": "This server has the core protocol switched off.",
        "nexus": {"retryAfterMs": wait},
    });
    serde_json::json!({ "error": error }).to_string()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use futures::StreamExt as _;
    use futures::executor::block_on;
    use nexus_protocol::error::{ErrorObject, ErrorType};

    use super::*;

    /// A Gateway that counts the sockets opened to it.
    #[derive(Clone, Default)]
    struct Gateway(Arc<AtomicUsize>);

    impl Transport for Gateway {
        fn open(&self) -> BoxFuture<Result<Socket, String>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Box::pin(std::future::ready(Err("503 core_socket_off".to_owned())))
        }
    }

    /// What one socket says, up to its end.
    fn heard(socket: Socket) -> Vec<Incoming> {
        let mut socket = socket;
        let mut outbox = std::collections::VecDeque::new();
        block_on(stream::poll_fn(|cx| socket.poll(cx, &mut outbox)).collect())
    }

    #[test]
    fn a_hold_lasts_an_hour() {
        let hold = Hold::default();
        let now = Instant::now();
        assert_eq!(hold.left(now), None, "nothing holds at first");
        hold.start(now);
        assert_eq!(
            hold.left(now + HOLD - Duration::from_millis(1)),
            Some(Duration::from_millis(1))
        );
        assert_eq!(hold.left(now + HOLD), None);
    }

    #[test]
    fn nothing_dials_gateway_during_the_hold_and_the_client_waits() {
        let gateway = Gateway::default();
        let held = Held {
            inner: gateway.clone(),
            hold: Hold::default(),
        };
        assert!(block_on(held.open()).is_err(), "the first try goes to Gateway");
        assert_eq!(gateway.0.load(Ordering::SeqCst), 1);

        held.hold.start(Instant::now());
        let socket = block_on(held.open()).expect("the refusal said here");
        assert_eq!(gateway.0.load(Ordering::SeqCst), 1, "no dial during the hold");
        let said = heard(socket);
        let [Incoming::Text(text), Incoming::Closed(Some(TRY_LATER))] = said.as_slice() else {
            panic!("a refusal, then a close: {said:?}");
        };
        let answer: serde_json::Value = serde_json::from_str(text).expect("JSON");
        let error: ErrorObject = serde_json::from_value(answer["error"].clone()).expect("an error object");
        assert_eq!(
            error.kind,
            ErrorType::ServerError,
            "the client waits, and does not stop for good"
        );
        assert_eq!(error.code, "core_socket_off");
        let wait = error
            .nexus
            .as_ref()
            .and_then(|nexus| nexus.get("retryAfterMs")?.as_u64());
        assert!(
            wait.is_some_and(|ms| ms > 30 * 60 * 1000),
            "far longer than the client's own waits: {wait:?}"
        );
    }

    #[test]
    fn a_new_page_dials_again() {
        let gateway = Gateway::default();
        let earlier = Held {
            inner: gateway.clone(),
            hold: Hold::default(),
        };
        earlier.hold.start(Instant::now());
        let now = Held {
            inner: gateway.clone(),
            hold: Hold::default(),
        };
        assert!(block_on(now.open()).is_err());
        assert_eq!(gateway.0.load(Ordering::SeqCst), 1);
    }
}
