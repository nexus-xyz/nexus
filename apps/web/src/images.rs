//! Images in a chat's message, as Desktop takes them (`nexus_desktop_ui::message_image`): a person pastes one, it shows
//! as a card over the text, and goes up with the message.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures::future::LocalBoxFuture;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{ClipboardEntry, ClipboardItem, Context, ElementId, Entity, SharedString, Window, div, px};
use nexus_desktop_transcript::file_card::{FileCard, arriving, close_button, detail, file_card};
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::message_image::{self, Prepared};
use nexus_desktop_ui::palette::Palette;
use nexus_protocol::args::UploadAttachmentArgs;
use nexus_protocol::ops::UploadAttachment;
use nexus_protocol_client::{CallError, Client};

use crate::app::NexusWeb;
use crate::conversation::{Conversation, change};

/// The largest chunk of an upload, before base64 (`UploadAttachmentArgs`).
const CHUNK: usize = 512 * 1024;

/// Gateway refuses them there (`sendSessionMessage`).
pub(crate) const NOT_IN_CODE: &str = "Code sessions can't take images in the browser yet.";
const NOT_IN_SAMPLES: &str = "Sample chats can't take images.";

/// An image ready to send.
#[derive(Clone)]
pub struct Attached {
    id: u64,
    image: Arc<Prepared>,
}

impl Attached {
    pub(crate) fn new(image: Prepared) -> Attached {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Attached {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            image: Arc::new(image),
        }
    }

    pub fn id(&self) -> u64 {
        self.id
    }
}

impl PartialEq for Attached {
    fn eq(&self, other: &Attached) -> bool {
        self.id == other.id
    }
}

impl Eq for Attached {}

impl fmt::Debug for Attached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Attached({}, {})", self.id, self.image.name)
    }
}

/// What a person sends in a chat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub text: String,
    pub images: Vec<Attached>,
}

impl From<String> for Message {
    fn from(text: String) -> Message {
        Message {
            text,
            images: Vec::new(),
        }
    }
}

/// The line under a message that says what came with it, in Gateway's words for a stored one. None: nothing did.
pub fn names(images: &[Attached]) -> Option<SharedString> {
    let names: Vec<&str> = images.iter().map(|one| one.image.name.as_str()).collect();
    (!names.is_empty()).then(|| format!("Attached: {}", names.join(", ")).into())
}

/// Sends `images` to the server for a message in `session`, and gives their ids there.
pub async fn upload(client: Client, session: String, images: Vec<Attached>) -> Result<Vec<String>, CallError> {
    let mut ids = Vec::new();
    for Attached { image, .. } in images {
        let upload = Client::new_key();
        let mut chunks = image.bytes.chunks(CHUNK).peekable();
        while let Some(chunk) = chunks.next() {
            let done = chunks.peek().is_none();
            let args = UploadAttachmentArgs {
                session: Some(session.clone()),
                upload: upload.clone(),
                name: image.name.clone(),
                media_type: image.media_type.to_owned(),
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

/// A file a person pasted, before it is read.
pub struct Offered {
    pub name: String,
    pub media_type: String,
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

impl NexusWeb {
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

    /// Reads what the person pasted and adds it to the open chat's message, or says why not. `words`: the field gets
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
            for Offered {
                name,
                media_type,
                bytes,
            } in offered
            {
                let image = match bytes.await {
                    Ok(bytes) => {
                        #[cfg(target_family = "wasm")]
                        let (media_type, bytes) = small(media_type, bytes).await;
                        let work = async move { message_image::prepare(&name, Some(&media_type), &bytes) };
                        cx.background_executor().spawn(work).await
                    }
                    Err(error) => {
                        log::warn!("paste: {error}");
                        Err(format!("{name} could not be read."))
                    }
                };
                match image {
                    Ok(image) => ready.push(Attached::new(image)),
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
        ready: Vec<Attached>,
        mut problem: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.attaching -= 1;
        let id = chat.read(cx).id(cx).map(str::to_owned);
        for image in ready {
            let had = self.drafts.images(&id);
            let total: usize = had.iter().chain([&image]).map(|one| one.image.bytes.len()).sum();
            match message_image::no_room(had.len(), total) {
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

    /// The images of the open chat's message, over its text.
    pub(crate) fn render_images(&self, palette: Palette, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let images = self.drafts.images(&self.open().id);
        let cards = images.iter().map(|Attached { id, image }| {
            let id = *id;
            let button = ElementId::NamedInteger("remove-attachment".into(), id);
            let remove = focusable(close_button(button, tr("Remove"), palette), palette).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.drafts.detach(&this.open().id.clone(), id);
                    cx.notify();
                },
            ));
            let card = FileCard {
                id: ElementId::NamedInteger("composer-image".into(), id),
                name: image.name.clone().into(),
                label: "IMG".into(),
                detail: detail(&tr("Image"), image.bytes.len()).into(),
                thumbnail: image.thumbnail.clone(),
                progress: None,
            };
            arriving(file_card(card, Some(remove.into_any_element()), palette), id)
        });
        let cards = (!images.is_empty()).then(|| h_flex().flex_wrap().gap(px(6.)).children(cards));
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
