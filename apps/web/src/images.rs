//! Images and data files in a chat's message, as Desktop takes them (`nexus_desktop_ui::{message_image, message_file}`):
//! a person pastes, drops or picks one, it shows as a card over the text, and goes up with the message.

use std::rc::Rc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures::future::LocalBoxFuture;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{App, ClipboardEntry, ClipboardItem, Context, Entity, SharedString, Window, div, px};
use nexus_desktop_composer::attachment_chips::{OnChip, attachment_chips};
use nexus_desktop_ui::attachments::{Attachment, Draft};
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::composer_parts::{attach_ring, drop_overlay};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::message_file::{self, FILE_COUNT, data_file_type};
use nexus_desktop_ui::message_image::{self, IMAGE_TOTAL_BYTES, Prepared, is_image_type};
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::tooltip::Tip as _;
use nexus_protocol::args::UploadAttachmentArgs;
use nexus_protocol::ops::UploadAttachment;
use nexus_protocol_client::{CallError, Client};

use crate::app::{NexusWeb, Phase, narrow};
use crate::conversation::{Conversation, change};

/// The largest chunk of an upload, before base64 (`UploadAttachmentArgs`).
const CHUNK: usize = 512 * 1024;

/// Gateway refuses them there (`sendSessionMessage`).
pub(crate) const NOT_IN_CODE: &str = "Code sessions can't take images or files in the browser yet.";
const NOT_IN_SAMPLES: &str = "Sample chats can't take images or files.";
const NOT_THIS: &str = "A chat takes images and data files (CSV, JSON, text and Excel).";

/// What a person sends in a chat.
#[derive(Debug, Clone, Default)]
pub struct Message {
    pub text: String,
    pub images: Draft,
}

impl From<String> for Message {
    fn from(text: String) -> Message {
        Message {
            text,
            images: Draft::default(),
        }
    }
}

/// The line under a message that says what came with it, in Gateway's words for a stored one. None: nothing did.
pub fn names(images: &Draft) -> Option<SharedString> {
    let names: Vec<&str> = images.all().map(|one| one.name.as_str()).collect();
    (!names.is_empty()).then(|| format!("Attached: {}", names.join(", ")).into())
}

/// Why a message with `had` does not take `next` too.
fn no_room(had: &Draft, next: &Attachment) -> Option<String> {
    let total: usize = had.all().chain([next]).map(Attachment::size).sum();
    if next.media_type.is_some() {
        if had.files.is_empty() {
            return message_image::no_room(had.images.len(), total);
        }
        // The files count in the total, so its words name both.
        if let Some(why) = message_image::no_room(had.images.len(), 0) {
            return Some(why);
        }
    } else if had.files.len() >= FILE_COUNT {
        return Some(format!("A message takes at most {FILE_COUNT} files."));
    }
    let most = IMAGE_TOTAL_BYTES / (1024 * 1024);
    (total > IMAGE_TOTAL_BYTES).then(|| format!("A message's images and files may total at most {most} MB."))
}

/// Sends `images` to the server for a message in `session`, and gives their ids there.
pub async fn upload(client: Client, session: String, images: Draft) -> Result<Vec<String>, CallError> {
    let mut ids = Vec::new();
    for one in images.all() {
        let media_type = one.media_type.or_else(|| data_file_type(&one.name));
        let upload = Client::new_key();
        let mut chunks = one.bytes.chunks(CHUNK).peekable();
        while let Some(chunk) = chunks.next() {
            let done = chunks.peek().is_none();
            let args = UploadAttachmentArgs {
                session: Some(session.clone()),
                upload: upload.clone(),
                name: one.name.clone(),
                media_type: media_type.unwrap_or("application/octet-stream").to_owned(),
                data: STANDARD.encode(chunk),
                done,
                idempotency_key: Client::new_key(),
            };
            let answer = change::<UploadAttachment>(&client, args).await?;
            if done {
                let id = answer.attachment;
                ids.push(id.ok_or_else(|| CallError::Unreadable("an upload without an id".into()))?);
            }
        }
    }
    Ok(ids)
}

/// A file a person pasted, dropped or picked, before it is read.
pub struct Offered {
    pub name: String,
    pub media_type: String,
    pub size: usize,
    pub bytes: LocalBoxFuture<'static, Result<Vec<u8>, String>>,
}

/// The images on the clipboard as GPUI gives them.
pub fn on_clipboard(item: &ClipboardItem) -> Vec<Offered> {
    let images = item.entries().iter().filter_map(|entry| match entry {
        ClipboardEntry::Image(image) => Some(image),
        _ => None,
    });
    images
        .map(|image| {
            let (name, media_type) = message_image::pasted(image);
            let bytes = image.bytes.clone();
            Offered {
                name,
                media_type: media_type.to_owned(),
                size: bytes.len(),
                bytes: Box::pin(async move { Ok(bytes) }),
            }
        })
        .collect()
}

/// The image as it is sent, drawn by the browser when it is too large. A GIF stays: it may move.
#[cfg(target_family = "wasm")]
async fn small(media_type: String, bytes: Vec<u8>) -> (String, Vec<u8>) {
    if media_type == "image/gif" || !message_image::is_image_type(Some(&media_type)) {
        return (media_type, bytes);
    }
    let smaller = crate::browser::smaller(&media_type, &bytes, message_image::SEND_SIDE).await;
    smaller.unwrap_or((media_type, bytes))
}

/// Reads one file and makes it ready to send, or says why not.
async fn ready(offered: Offered, cx: &gpui_kit::AsyncApp) -> Result<Prepared, String> {
    let Offered {
        name,
        media_type,
        size,
        bytes,
    } = offered;
    let name = message_file::sent_name(&name);
    let image = is_image_type(Some(&media_type));
    if !image && data_file_type(&name).is_none() {
        return Err(NOT_THIS.to_owned());
    }
    // Before the read: a page has little memory.
    if !image && let Some(why) = message_file::too_large(&name, size) {
        return Err(why);
    }
    let bytes = bytes.await.map_err(|error| {
        log::warn!("attach: {error}");
        format!("{name} could not be read.")
    })?;
    if !image {
        return message_file::prepare(&name, bytes);
    }
    #[cfg(target_family = "wasm")]
    let (media_type, bytes) = small(media_type, bytes).await;
    let work = async move { message_image::prepare(&name, Some(&media_type), &bytes) };
    cx.background_executor().spawn(work).await
}

/// What a person does with files over the page.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub enum Files {
    /// They drag some over the page, or no longer do.
    Dragged(bool),
    /// They dropped or picked these.
    Given(Vec<Offered>),
}

impl NexusWeb {
    /// Hears files dragged over the page, dropped on it, or picked with the attach button.
    #[cfg(target_family = "wasm")]
    pub(crate) fn follow_files(window: &Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let handle = window.window_handle();
        let cx = cx.to_async();
        crate::browser::on_files(move |files| {
            handle
                .update(&mut cx.clone(), |_, window, cx| {
                    view.update(cx, |this, cx| this.on_files(files, window, cx))
                })
                .ok();
        });
    }

    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn on_files(&mut self, files: Files, window: &mut Window, cx: &mut Context<Self>) {
        // A channel over the chat takes files with its own button only, as in Desktop.
        let shown = *self.phase() == Phase::Ready
            && !self.open().missing
            && !self.covered()
            && !(narrow(window) && self.sidebar_open(window));
        let dragged = shown && self.takes_files(cx) && matches!(files, Files::Dragged(true));
        if self.files_over != dragged {
            self.files_over = dragged;
            cx.notify();
        }
        if let Files::Given(files) = files
            && shown
        {
            self.paste_note = None;
            self.attach(files, false, window, cx);
            // The person goes on with the words.
            self.composer.update(cx, |composer, cx| composer.focus(window, cx));
        }
    }

    /// Whether the open chat takes images and files. Code sessions, and the start of one, do not in the browser, and the
    /// samples go nowhere.
    fn takes_files(&self, cx: &App) -> bool {
        !self.open().code && self.start_project(cx).is_none() && !self.is_preview()
    }

    /// The composer's "+", which opens the browser's file picker.
    pub(crate) fn attach_button(&self, palette: Palette, cx: &App) -> Option<gpui_kit::AnyElement> {
        let button = attach_ring("attach", false, palette)
            .debug_selector(|| "composer-attach".into())
            .aria_label("Attach images or files")
            .tip_icon(tr("Attach images or files"));
        // Inside the press: the browser opens its picker only then.
        #[cfg(target_family = "wasm")]
        let button = button.on_click(|_, _, _| crate::browser::pick_files());
        self.takes_files(cx)
            .then(|| focusable(button, palette).into_any_element())
    }

    /// Says, over the composer, what a drop does.
    pub(crate) fn drop_overlay(&self, palette: Palette) -> Option<impl IntoElement + use<>> {
        let label = tr(message_file::DROP_LABEL);
        self.files_over
            .then(|| drop_overlay(label, tr(message_file::DROP_HINT), palette))
    }

    /// Hears a paste with a file in it. The composer's field takes only the text of one.
    #[cfg(target_family = "wasm")]
    pub(crate) fn follow_file_pastes(window: &Window, cx: &mut Context<Self>) {
        use gpui_kit::Focusable as _;
        let view = cx.entity().downgrade();
        let handle = window.window_handle();
        let cx = cx.to_async();
        crate::browser::on_file_paste(move |files, words| {
            let view = view.clone();
            handle
                .update(&mut cx.clone(), |_, window, cx| {
                    view.update(cx, |this, cx| {
                        if this.composer.focus_handle(cx).is_focused(window) {
                            this.attach(files, words, window, cx);
                        }
                    })
                })
                .ok();
        });
    }

    /// Reads what the person gave and adds it to the open chat's message, or says why not. `words`: the field gets
    /// text from the same paste.
    pub(crate) fn attach(&mut self, offered: Vec<Offered>, words: bool, window: &mut Window, cx: &mut Context<Self>) {
        if offered.is_empty() {
            return;
        }
        self.words_follow = words;
        cx.notify();
        self.paste_note = match (self.open().code || self.start_project(cx).is_some(), self.is_preview()) {
            (true, _) => Some(NOT_IN_CODE.into()),
            (_, true) => Some(NOT_IN_SAMPLES.into()),
            _ => None,
        };
        if self.paste_note.is_some() {
            return;
        }
        self.attaching += 1;
        let chat = self.chat().clone();
        cx.spawn_in(window, async move |this, cx| {
            let (mut ready, mut problem) = (Vec::new(), None);
            for file in offered {
                match self::ready(file, cx).await {
                    Ok(file) => ready.push(Attachment::from(file)),
                    Err(why) => problem = Some(why),
                }
            }
            this.update_in(cx, |this, window, cx| this.attached(&chat, ready, problem, window, cx))
                .ok();
        })
        .detach();
    }

    fn attached(
        &mut self,
        chat: &Entity<Conversation>,
        ready: Vec<Attachment>,
        mut problem: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.attaching -= 1;
        let id = chat.read(cx).id(cx).map(str::to_owned);
        for image in ready {
            match no_room(self.drafts.images(&id), &image) {
                Some(why) => problem = Some(why),
                None => self.drafts.attach(id.clone(), image),
            }
        }
        cx.notify();
        if chat != self.chat() {
            return;
        }
        // The person pressed Enter before the image was ready.
        let send = self.attaching == 0 && std::mem::take(&mut self.send_when_ready);
        match problem {
            Some(why) => self.paste_note = Some(why.into()),
            None if send => self.submit(window, cx),
            None => {}
        }
    }

    /// The images and files of the open chat's message, over its text: Desktop's cards.
    pub(crate) fn render_images(&self, palette: Palette, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let images = self.drafts.images(&self.open().id);
        let remove: OnChip = Rc::new(cx.processor(|this: &mut Self, id, _, cx| {
            this.drafts.detach(&this.open().id.clone(), id);
            cx.notify();
        }));
        let cards = (!images.is_empty())
            .then(|| attachment_chips("composer-attachment", images, palette, Some(remove), None, None));
        let preparing = (self.attaching > 0).then(|| {
            div()
                .text_size(px(13.))
                .text_color(palette.muted)
                .child(tr("Preparing attachments…"))
        });
        (cards.is_some() || preparing.is_some()).then(|| {
            v_flex()
                .relative()
                .debug_selector(|| "composer-images".into())
                .gap(px(8.))
                .pt(px(14.))
                .pr(px(12.))
                .pl(px(16.))
                .children(cards)
                .children(preparing)
        })
    }
}
