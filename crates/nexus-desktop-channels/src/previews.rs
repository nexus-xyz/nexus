//! Request a bounded set of stills for the active conversation. Visible rows take
//! priority when the user scrolls back through earlier images.
use super::*;
use crate::media::{Kind, kind};
use crate::ui::message_image::attachment_preview;
use nexus_board_client::Attachment;
use std::collections::HashSet;
use std::sync::Arc;

const PREFETCH: usize = 8;
const KEEP: usize = 24;
type Preview = (Arc<Image>, u32, u32);

#[derive(Default)]
pub(super) struct Images {
    ready: HashMap<String, Option<Preview>>,
    queue: Vec<Attachment>,
    fetching: Option<(String, Task<()>)>,
    visible: HashSet<String>,
}

impl Images {
    pub fn get(&self, id: &str) -> Option<&Preview> {
        self.ready.get(id)?.as_ref()
    }

    pub fn begin_frame(&mut self) {
        self.visible.clear();
    }

    fn want(&mut self, file: &Attachment, visible: bool) {
        if !matches!(kind(file), Some(Kind::Image(_))) {
            return;
        }
        if visible && (self.visible.len() >= KEEP || !self.visible.insert(file.id.clone())) {
            return;
        }
        if self.ready.contains_key(&file.id) || self.fetching.as_ref().is_some_and(|(id, _)| id == &file.id) {
            return;
        }
        self.queue.retain(|a| a.id != file.id);
        if visible {
            if self.queue.len() == KEEP {
                self.queue.remove(0);
            }
            self.queue.push(file.clone());
        } else if self.ready.len() + self.queue.len() < KEEP {
            self.queue.insert(0, file.clone());
        }
    }
}

async fn fetch(board: Board, file: Attachment) -> Option<Preview> {
    let Kind::Image(mime) = kind(&file)? else { return None };
    let data = board.download_limited(&file.id, file.size).await.ok()?;
    if data.bytes.len() as u64 != file.size {
        return None;
    }
    let render = move || attachment_preview(mime, &data.bytes);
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
        let files = self
            .thread
            .first()
            .into_iter()
            .chain(self.thread.iter().skip(1).rev())
            .chain(self.roots.iter().rev().map(|r| &r.message))
            .filter(|m| !m.deleted)
            .flat_map(|m| &m.attachments);
        let present: HashSet<_> = files.clone().map(|a| a.id.as_str()).collect();
        let cache = &mut self.previews;
        cache.ready.retain(|id, _| present.contains(id.as_str()));
        cache.queue.retain(|a| present.contains(a.id.as_str()));
        if cache
            .fetching
            .as_ref()
            .is_some_and(|(id, _)| !present.contains(id.as_str()))
        {
            cache.fetching = None;
        }
        for file in files.filter(|a| matches!(kind(a), Some(Kind::Image(_)))).take(PREFETCH) {
            cache.want(file, false);
        }
        self.next_image(cx);
    }

    pub(super) fn visible_images(&mut self, pane: Pane, index: usize, cx: &mut Context<Self>) {
        let message = match pane {
            Pane::Thread => self.thread.get(index),
            Pane::Channel => self.roots.get(index).map(|row| &row.message),
        };
        if let Some(m) = message.filter(|m| !m.deleted && !m.attachments.is_empty()) {
            for file in &m.attachments {
                self.previews.want(file, true);
            }
            self.next_image(cx);
        }
    }

    fn next_image(&mut self, cx: &mut Context<Self>) {
        if self.previews.fetching.is_some() {
            return;
        }
        let Some(file) = self.previews.queue.pop() else { return };
        let Some(board) = self.board() else { return };
        if self.previews.ready.len() == KEEP {
            let Some(evicted) = self
                .previews
                .ready
                .keys()
                .find(|id| !self.previews.visible.contains(*id))
                .cloned()
            else {
                return;
            };
            self.previews.ready.remove(&evicted);
        }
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

#[cfg(test)]
mod tests {
    use super::{Attachment, Images, KEEP, PREFETCH};

    #[test]
    fn earlier_visible_files_precede_prefetched_files_without_duplicates_or_unbounded_work() {
        let file = |index: usize| Attachment {
            id: index.to_string(),
            name: format!("{index}.PNG"),
            size: 180,
            content_type: "application/octet-stream".into(),
        };
        let mut images = Images::default();
        for index in 0..PREFETCH {
            images.want(&file(index), false);
        }
        images.want(&file(98), true);
        images.want(&file(98), true);
        assert_eq!(images.queue.pop().unwrap().id, "98");
        assert_eq!(images.queue.len(), PREFETCH);
        for index in 0..(KEEP * 4) {
            images.begin_frame();
            images.want(&file(index), true);
        }
        assert_eq!(images.queue.len(), KEEP);
        assert_eq!(images.queue.pop().unwrap().id, (KEEP * 4 - 1).to_string());
    }
}
