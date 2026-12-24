//! What a computer and a browser do differently: the HTTP client, its time limits and the waits. Nothing in a browser is
//! `Send`: a page's requests and timers live on one thread.

use std::time::Duration;

use reqwest::{Client, Response};

use crate::{Result, error::transport};

/// The longest wait for the next bytes of an answer. The event feed pings every 15 s, so this also ends a feed whose
/// connection died without closing.
const READ_TIMEOUT: Duration = Duration::from_secs(45);

#[cfg(not(target_family = "wasm"))]
mod native {
    use super::*;
    use futures::StreamExt as _;

    const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

    pub type BoxFuture<T> = futures::future::BoxFuture<'static, T>;
    pub type Chunks = futures::stream::BoxStream<'static, Result<Vec<u8>>>;
    pub type Shared<T> = std::sync::Arc<T>;
    /// Answers a token. `true` asks for a new one: the last was refused.
    pub type Ask = dyn Fn(bool) -> BoxFuture<std::result::Result<String, String>> + Send + Sync;

    pub(crate) fn client() -> Result<Client> {
        install_tls();
        Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()
            .map_err(transport)
    }

    pub(crate) fn chunks(response: Response) -> Chunks {
        response
            .bytes_stream()
            .map(|chunk| chunk.map(|bytes| bytes.to_vec()).map_err(transport))
            .boxed()
    }

    /// Waits. Inside a Tokio runtime only.
    pub async fn sleep(time: Duration) {
        tokio::time::sleep(time).await;
    }

    /// rustls' aws-lc-rs provider for the process, once, before the first client: reqwest is built with
    /// `rustls-no-provider`, which has none of its own. The same call as nexus-client's `install_tls`; whichever runs
    /// first wins and the other is a no-op.
    fn install_tls() {
        static INSTALL: std::sync::Once = std::sync::Once::new();
        INSTALL.call_once(|| {
            let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        });
    }
}

#[cfg(target_family = "wasm")]
mod browser {
    use super::*;
    use futures::StreamExt as _;
    use futures::future::{Either, select};

    pub type BoxFuture<T> = futures::future::LocalBoxFuture<'static, T>;
    pub type Chunks = futures::stream::LocalBoxStream<'static, Result<Vec<u8>>>;
    pub type Shared<T> = std::rc::Rc<T>;
    /// Answers a token. `true` asks for a new one: the last was refused.
    pub type Ask = dyn Fn(bool) -> BoxFuture<std::result::Result<String, String>>;

    pub(crate) fn client() -> Result<Client> {
        Ok(Client::new())
    }

    /// `fetch` has no read time limit, so each chunk gets one here.
    pub(crate) fn chunks(response: Response) -> Chunks {
        let body = response.bytes_stream().boxed_local();
        futures::stream::unfold(Some(body), |body| async move {
            let mut body = body?;
            match select(body.next(), Box::pin(sleep(READ_TIMEOUT))).await {
                Either::Left((None, _)) => None,
                Either::Left((Some(Ok(bytes)), _)) => Some((Ok(bytes.to_vec()), Some(body))),
                Either::Left((Some(Err(error)), _)) => Some((Err(transport(error)), None)),
                Either::Right(_) => Some((Err(transport("the board stopped answering")), None)),
            }
        })
        .boxed_local()
    }

    /// Waits on the page's timer.
    pub async fn sleep(time: Duration) {
        let promise = js_sys::Promise::new(&mut |done, _| {
            let time = i32::try_from(time.as_millis()).unwrap_or(i32::MAX);
            if let Some(window) = web_sys::window() {
                let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&done, time);
            }
        });
        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    }
}

#[cfg(target_family = "wasm")]
pub use browser::*;
#[cfg(not(target_family = "wasm"))]
pub use native::*;
