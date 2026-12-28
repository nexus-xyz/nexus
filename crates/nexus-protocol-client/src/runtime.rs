//! What the client needs from the program it runs in: a clock and a way to sleep.

use std::time::Duration;

use crate::marker::{BoxFuture, MaybeSend};

/// The program's clock. Natively this is [`TokioRuntime`]. In a browser it is the app's executor.
pub trait Runtime: MaybeSend + 'static {
    /// Time since any fixed moment. It never goes back.
    fn now(&self) -> Duration;

    fn sleep(&self, time: Duration) -> BoxFuture<()>;

    /// A number from 0 to 1. It spreads reconnects, so apps do not all come back at once.
    fn jitter(&self) -> f64 {
        let (high, _) = uuid::Uuid::new_v4().as_u64_pair();
        // The version bits of a v4 UUID sit in the low half of `high`. Its top 32 bits are random.
        (high >> 32) as f64 / f64::from(u32::MAX)
    }
}

/// Tokio's clock. The driver must run inside a tokio runtime.
#[cfg(not(target_family = "wasm"))]
#[derive(Debug, Clone, Copy)]
pub struct TokioRuntime {
    start: tokio::time::Instant,
}

#[cfg(not(target_family = "wasm"))]
impl Default for TokioRuntime {
    fn default() -> Self {
        TokioRuntime {
            start: tokio::time::Instant::now(),
        }
    }
}

#[cfg(not(target_family = "wasm"))]
impl Runtime for TokioRuntime {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn sleep(&self, time: Duration) -> BoxFuture<()> {
        Box::pin(tokio::time::sleep(time))
    }
}
