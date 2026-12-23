//! The images and files of a question, over the core protocol: each goes in pieces before the question, which names it.
use super::{Client, change};
use crate::attachments::{Attachment, Draft};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::args::UploadAttachmentArgs;
use nexus_protocol::ops::UploadAttachment;

/// The most bytes of one piece, as the protocol says.
const PIECE: usize = 512 * 1024;

/// Whether the protocol carries all of `payload`. It has no word for a Library artifact.
pub(super) fn go(payload: &Draft) -> bool {
    payload.files.iter().all(|file| file.artifact.is_none())
}

/// Sends the images, then the files, and gives the ids that the message names them by. None: one did not go.
pub(super) async fn send(client: &Client, session: &str, payload: &Draft) -> Option<Vec<String>> {
    let mut ids = Vec::new();
    for file in payload.all() {
        ids.push(upload(client, session, file).await?);
    }
    Some(ids)
}

async fn upload(client: &Client, session: &str, file: &Attachment) -> Option<String> {
    let upload = Client::new_key();
    let mut id = None;
    // An empty file is one empty piece.
    let pieces = file.bytes.len().div_ceil(PIECE).max(1);
    for piece in 0..pieces {
        let start = piece * PIECE;
        let args = UploadAttachmentArgs {
            session: Some(session.to_owned()),
            upload: upload.clone(),
            name: file.name.clone(),
            media_type: file.media_type.unwrap_or("application/octet-stream").to_owned(),
            data: STANDARD.encode(&file.bytes[start..file.bytes.len().min(start + PIECE)]),
            done: piece + 1 == pieces,
            idempotency_key: Client::new_key(),
        };
        id = change::<UploadAttachment>(client, args).await.ok()?.attachment;
    }
    id
}
