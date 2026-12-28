//! systemd's `idle` inhibitor lock, and `org.freedesktop.ScreenSaver` for the display.
//! Debug with `systemd-inhibit --list`.

use zbus::{Connection, OwnedFd, Proxy, block_on};

use super::{APP_ID, APP_NAME, REASON};

pub struct Inhibitor {
    /// The lock holds while this descriptor is open.
    _idle: OwnedFd,
    _system: Connection,
    /// The screen saver drops a cookie when its connection closes, so the connection stays open with it.
    screensaver: Option<(Connection, u32)>,
}

async fn screensaver(connection: &Connection) -> zbus::Result<Proxy<'_>> {
    Proxy::new(
        connection,
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
        "org.freedesktop.ScreenSaver",
    )
    .await
}

impl Inhibitor {
    pub fn acquire(display: bool) -> Result<Self, String> {
        block_on(async {
            let screensaver = if display {
                let session = Connection::session().await?;
                let cookie: u32 = screensaver(&session).await?.call("Inhibit", &(APP_ID, REASON)).await?;
                Some((session, cookie))
            } else {
                None
            };
            let system = Connection::system().await?;
            let idle: OwnedFd = Proxy::new(
                &system,
                "org.freedesktop.login1",
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
            )
            .await?
            .call("Inhibit", &("idle", APP_NAME, REASON, "block"))
            .await?;
            Ok(Self {
                _idle: idle,
                _system: system,
                screensaver,
            })
        })
        .map_err(|error: zbus::Error| error.to_string())
    }
}

impl Drop for Inhibitor {
    fn drop(&mut self) {
        if let Some((session, cookie)) = self.screensaver.take() {
            // A desktop bus restart must not stop the worker: a failed release is dropped.
            let _ = block_on(async {
                screensaver(&session)
                    .await?
                    .call::<_, _, ()>("UnInhibit", &(cookie,))
                    .await
            });
        }
    }
}
