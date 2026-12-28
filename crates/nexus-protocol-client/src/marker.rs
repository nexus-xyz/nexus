//! `Send` where threads exist. A browser's socket and timers live on one thread, so nothing there is `Send`.

#[cfg(not(target_family = "wasm"))]
mod platform {
    /// `Send` natively, nothing on wasm.
    pub trait MaybeSend: Send {}
    impl<T: Send + ?Sized> MaybeSend for T {}

    /// A boxed future: `Send` natively.
    pub type BoxFuture<T> = futures::future::BoxFuture<'static, T>;
}

#[cfg(target_family = "wasm")]
mod platform {
    /// `Send` natively, nothing on wasm.
    pub trait MaybeSend {}
    impl<T: ?Sized> MaybeSend for T {}

    /// A boxed future: `Send` natively.
    pub type BoxFuture<T> = futures::future::LocalBoxFuture<'static, T>;
}

pub use platform::{BoxFuture, MaybeSend};
