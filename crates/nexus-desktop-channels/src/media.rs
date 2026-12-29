//! One selection per window. The viewer owns its load, full-size still or player.
//! Closing it releases the player even when the conversation stays open.
#[cfg(target_family = "wasm")]
mod browser;
mod format;
pub use format::VideoFormat;
pub(crate) use format::{Kind, kind, video_type};

use super::*;
use nexus_board_client::Attachment;
use std::sync::Arc;

pub(super) enum Content {
    Loading,
    Still(Arc<Image>, u32, u32),
    Player(AnyView),
    Failed,
}

enum Decoded {
    Still(Arc<Image>, u32, u32),
    Video(VideoFormat, Vec<u8>),
}

pub(super) struct Viewer {
    pub files: Vec<Attachment>,
    pub index: usize,
    pub content: Content,
    pub zoom: u8,
    pub focus: FocusHandle,
    restore: Option<FocusHandle>,
    _fetch: Task<()>,
}

impl Viewer {
    pub fn current(&self) -> &Attachment {
        &self.files[self.index]
    }
}

async fn fetch(board: Board, file: Attachment) -> Option<Decoded> {
    let kind = kind(&file)?;
    let data = board.download_limited(&file.id, file.size).await.ok()?;
    if data.bytes.len() as u64 != file.size {
        return None;
    }
    match kind {
        Kind::Image(mime) => {
            let decode = move || {
                let (image, width, height) = ui::message_image::attachment_full(mime, &data.bytes)?;
                Some(Decoded::Still(image, width, height))
            };
            #[cfg(not(target_family = "wasm"))]
            {
                nexus_task::spawn_blocking(decode).await.ok().flatten()
            }
            #[cfg(target_family = "wasm")]
            {
                decode()
            }
        }
        Kind::Video(format) => format
            .accepts(&data.bytes)
            .then_some(Decoded::Video(format, data.bytes)),
    }
}

impl Channels {
    /// Keep only the current message's viewable files in the gallery.
    fn media_files(&self, id: &str) -> Vec<Attachment> {
        self.thread
            .iter()
            .chain(self.roots.iter().map(|r| &r.message))
            .chain(self.earlier_match())
            .find(|m| !m.deleted && m.attachments.iter().any(|a| a.id == id))
            .into_iter()
            .flat_map(|m| &m.attachments)
            .filter(|file| kind(file).is_some())
            .cloned()
            .collect()
    }

    pub(super) fn open_media(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.board() else { return };
        let files = self.media_files(id);
        let Some(index) = files.iter().position(|file| file.id == id) else {
            return;
        };
        self.show_media(files, index, board, window, cx);
    }

    // A message can contain two copies of one attachment. Keep the selected
    // position when advancing, even if both files have the same id.
    fn show_media(
        &mut self,
        files: Vec<Attachment>,
        index: usize,
        board: Board,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let restore = match self.media.take() {
            Some(viewer) => viewer.restore,
            None => window.focused(cx),
        };
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let pending = files[index].id.clone();
        let job = start(fetch(board, files[index].clone()));
        let task = cx.spawn_in(window, async move |this, cx| {
            let decoded = job.await.ok().flatten();
            if this
                .update_in(cx, |this, window, cx| {
                    if !this.connected() || !this.visible(cx) {
                        this.media = None;
                        return;
                    }
                    let Some(viewer) = this.media.as_mut().filter(|v| v.current().id == pending) else {
                        return;
                    };
                    viewer.content = match decoded {
                        Some(Decoded::Still(image, width, height)) => Content::Still(image, width, height),
                        Some(Decoded::Video(format, bytes)) => {
                            #[cfg(not(target_family = "wasm"))]
                            let player = this
                                .host
                                .as_ref()
                                .and_then(|host| host.video_player(format, bytes, window, cx));
                            #[cfg(target_family = "wasm")]
                            let player = browser::player(format, &bytes, cx);
                            player.map_or(Content::Failed, Content::Player)
                        }
                        None => Content::Failed,
                    };
                    cx.notify();
                })
                .is_err()
            {
                log::debug!("Channels closed while opening an attachment");
            }
        });
        self.media = Some(Viewer {
            files,
            index,
            content: Content::Loading,
            zoom: 1,
            focus,
            restore,
            _fetch: task,
        });
        cx.notify();
    }

    pub(super) fn close_media(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(viewer) = self.media.take() {
            if let Some(handle) = viewer.restore {
                window.focus(&handle, cx);
            } else {
                self.focus_current(window, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn reconcile_media(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(viewer) = &self.media {
            if !self.visible(cx) || !self.connected() {
                self.media = None;
            } else if self.media_files(&viewer.current().id) != viewer.files {
                self.close_media(window, cx);
            }
        }
    }

    pub(super) fn step_media(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(viewer) = &self.media else { return };
        if let Some(i) = viewer.index.checked_add_signed(delta)
            && i < viewer.files.len()
            && let Some(board) = self.board()
        {
            self.show_media(viewer.files.clone(), i, board, window, cx);
        }
    }

    pub(super) fn zoom_media(&mut self, delta: i8, cx: &mut Context<Self>) {
        if let Some(v) = &mut self.media
            && matches!(v.content, Content::Still(..))
        {
            v.zoom = if delta == 0 {
                1
            } else {
                v.zoom.saturating_add_signed(delta).clamp(1, 8)
            };
            cx.notify();
        }
    }

    pub(super) fn media_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.media.is_none() {
            return false;
        }
        match key.key.as_str() {
            "escape" => self.close_media(window, cx),
            "left" => self.step_media(-1, window, cx),
            "right" => self.step_media(1, window, cx),
            "+" | "=" => self.zoom_media(1, cx),
            "-" => self.zoom_media(-1, cx),
            "0" => self.zoom_media(0, cx),
            _ => return false,
        }
        true
    }
}
