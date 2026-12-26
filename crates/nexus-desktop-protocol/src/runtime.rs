//! GPUI's executor as the client's clock. In a test it is the test's own clock.

use std::time::Duration;

use gpui_kit::BackgroundExecutor;
use nexus_protocol_client::{BoxFuture, Runtime};
use web_time::Instant;

/// GPUI's timers. In a browser they run on the page's own thread.
#[derive(Clone)]
pub struct GpuiRuntime {
    executor: BackgroundExecutor,
    start: Instant,
}

impl GpuiRuntime {
    pub fn new(executor: BackgroundExecutor) -> Self {
        GpuiRuntime {
            start: executor.now(),
            executor,
        }
    }
}

impl Runtime for GpuiRuntime {
    fn now(&self) -> Duration {
        self.executor.now().saturating_duration_since(self.start)
    }

    fn sleep(&self, time: Duration) -> BoxFuture<()> {
        Box::pin(self.executor.timer(time))
    }
}
