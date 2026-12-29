//! A bounded, memory-only cache for the active conversation. GPUI never receives
//! remote URLs or the original encoded file, only a validated and resized still.
use super::*;
use crate::ui::message_image::{attachment_preview, is_image_type};
use nexus_board_client::{Attachment, MAX_ATTACHMENT_BYTES};
use std::sync::Arc;

const KEEP: usize = 8;
type Preview = (Arc<Image>, u32, u32);

#[derive(Default)]
pub(super) struct Images {
    ready: HashMap<String, Option<Preview>>,
    queue: Vec<Attachment>,
    fetching: Option<(String, Task<()>)>,
}

impl Images {
    pub fn get(&self, id: &str) -> Option<&Preview> {
        self.ready.get(id)?.as_ref()
    }
}

fn candidates<'a>(messages: impl Iterator<Item = &'a Message>) -> Vec<Attachment> {
    let mut files = Vec::new();
    for file in messages.filter(|m| !m.deleted).flat_map(|m| m.attachments.iter()) {
        if file.size > 0
            && file.size <= MAX_ATTACHMENT_BYTES
            && is_image_type(Some(&file.content_type))
            && !files.iter().any(|old: &Attachment| old.id == file.id)
        {
            files.push(file.clone());
            if files.len() == KEEP {
                break;
            }
        }
    }
    files
}

async fn fetch(board: Board, file: Attachment) -> Option<Preview> {
    let data = board.download_limited(&file.id, file.size).await.ok()?;
    if data.bytes.len() as u64 != file.size {
        return None;
    }
    let render = move || attachment_preview(&file.content_type, &data.bytes);
    #[cfg(not(target_family = "wasm"))]
    {
        nexus_task::spawn_blocking(render).await.ok().flatten()
    }
    #[cfg(target_family = "wasm")]
    {
        render()
    }
}

impl Channels {
    pub(super) fn prepare_images(&mut self, cx: &mut Context<Self>) {
        let wanted = candidates(
            self.thread
                .first()
                .into_iter()
                .chain(self.thread.iter().skip(1).rev())
                .chain(self.roots.iter().rev().map(|r| &r.message)),
        );
        let cache = &mut self.previews;
        cache.ready.retain(|id, _| wanted.iter().any(|a| &a.id == id));
        if cache
            .fetching
            .as_ref()
            .is_some_and(|(id, _)| !wanted.iter().any(|a| &a.id == id))
        {
            cache.fetching = None;
        }
        cache.queue = wanted
            .into_iter()
            .rev()
            .filter(|a| !cache.ready.contains_key(&a.id) && cache.fetching.as_ref().is_none_or(|(id, _)| id != &a.id))
            .collect();
        self.next_image(cx);
    }

    fn next_image(&mut self, cx: &mut Context<Self>) {
        if self.previews.fetching.is_some() {
            return;
        }
        let Some(file) = self.previews.queue.pop() else { return };
        let Some(board) = self.board() else { return };
        let id = file.id.clone();
        let pending = id.clone();
        let job = start(fetch(board, file));
        let task = cx.spawn(async move |this, cx| {
            let preview = job.await.ok().flatten();
            if this
                .update(cx, |this, cx| {
                    if !this.connected() || this.previews.fetching.as_ref().is_none_or(|(key, _)| key != &pending) {
                        return;
                    }
                    this.previews.fetching = None;
                    if preview.is_some() {
                        for (i, row) in this.roots.iter().enumerate() {
                            if row.message.attachments.iter().any(|a| a.id == pending) {
                                this.timeline.remeasure_items(i..i + 1);
                            }
                        }
                        for (i, row) in this.thread.iter().enumerate() {
                            if row.attachments.iter().any(|a| a.id == pending) {
                                this.replies.remeasure_items(i..i + 1);
                            }
                        }
                    }
                    this.previews.ready.insert(pending, preview);
                    this.next_image(cx);
                    cx.notify();
                })
                .is_err()
            {
                log::debug!("Channels closed during an attachment preview");
            }
        });
        self.previews.fetching = Some((id, task));
    }
}
