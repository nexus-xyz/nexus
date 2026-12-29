//! Use the Files viewer in document mode. It cannot navigate, run scripts or start a download.
use crate::web::WebView;
use gpui_kit::{prelude::*, *};
use nexus_desktop_channels::VideoFormat;
use std::io::Write as _;
use tempfile::NamedTempFile;

struct Player {
    // Keep the local source alive for seeks. Closing the viewer releases both objects.
    source: Option<(Entity<WebView>, NamedTempFile)>,
    failed: bool,
    _loading: Task<()>,
}

fn source(format: VideoFormat, bytes: &[u8]) -> std::io::Result<NamedTempFile> {
    // Never copy a remote path, URL or filename into the player.
    let mut file = tempfile::Builder::new().suffix(format.extension()).tempfile()?;
    file.write_all(bytes)?;
    file.flush()?;
    Ok(file)
}

pub(super) fn player(format: VideoFormat, bytes: Vec<u8>, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx: &mut Context<Player>| {
        let file = cx.background_executor().spawn(async move { source(format, &bytes) });
        let loading = cx.spawn_in(window, async move |this, cx| {
            let result = file.await;
            if this
                .update_in(cx, |this, window, cx| {
                    this.source = result.ok().and_then(|file| {
                        let url = url::Url::from_file_path(file.path()).ok()?;
                        let web = cx.new(|cx| WebView::document(url.as_str(), window, cx));
                        Some((web, file))
                    });
                    this.failed = this.source.is_none();
                    cx.notify();
                })
                .is_err()
            {
                log::debug!("Video preview closed before playback");
            }
        });
        Player {
            source: None,
            failed: false,
            _loading: loading,
        }
    })
    .into()
}

impl Render for Player {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let stage = div().size_full().flex().items_center().justify_center();
        if let Some((web, _)) = &self.source {
            stage.child(web.clone())
        } else if self.failed {
            stage.child("Couldn’t open this video. Try downloading the file.")
        } else {
            stage.child("Opening video…")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{VideoFormat, source};

    #[test]
    fn video_source_only_lives_as_long_as_the_player() {
        let file = source(VideoFormat::Webm, b"private test bytes").unwrap();
        let path = file.path().to_owned();
        assert_eq!(path.extension().unwrap(), "webm");
        assert_eq!(std::fs::read(&path).unwrap(), b"private test bytes");
        drop(file);
        assert!(!path.exists());
    }
}
