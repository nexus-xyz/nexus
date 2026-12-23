//! How an edited message goes out with its images and files: a sent message edited in place, and a queued one
//! rewritten. The editor itself is `nexus_desktop_composer::message_editor`, which builds for the browser too.

use nexus_desktop_ui::attachments::{self, Draft};
use nexus_session_types::attachments::FileInput;
use serde_json::{Value, json};

use crate::runs::Runs;

/// Send an edited message to a Code session or a side chat once its rewind is done, as their composers send: images
/// whole, files through the engine (a large one in pieces first, `attachments::sendable_files`). Without files it
/// is the plain `wb_send`, so an older host takes it. Words alone go to the server that has a cloud session, as a message
/// from the composer does.
pub async fn send_edited(runs: Runs, thread: String, text: String, draft: Draft) -> Result<Value, String> {
    let images = attachments::session_images(&draft);
    if draft.files.is_empty() {
        if images.is_empty() && runs.send_again(&thread, &text).await? {
            return Ok(Value::Null);
        }
        return runs
            .call("wb_send", json!({"threadId": thread, "text": text, "images": images}))
            .await
            .unwrap_or_else(|_| Err("The edited message's answer was lost.".into()));
    }
    let files = upload_files(&runs, &thread, &draft).await?;
    runs.call(
        "wb_send_files",
        json!({"threadId": thread, "text": text, "images": images, "files": files}),
    )
    .await
    .unwrap_or_else(|_| Err("The edited message's answer was lost.".into()))
}

/// A draft's files as session `thread` takes them (`attachments::sendable_files`): a large one is uploaded in pieces
/// first. Shared by an edited message's send and a queued message's rewrite (`queued_edit.rs`).
pub async fn upload_files(runs: &Runs, thread: &str, draft: &Draft) -> Result<Vec<FileInput>, String> {
    attachments::sendable_files(
        thread,
        draft,
        |chunk| {
            let read = runs.call(
                "wb_attachment_chunk",
                serde_json::to_value(chunk).unwrap_or(Value::Null),
            );
            async move {
                read.await
                    .map_err(|_| "The upload answer was lost.".to_string())?
                    .and_then(|value| serde_json::from_value(value).map_err(|error| error.to_string()))
            }
        },
        |id| {
            let read = runs.call("wb_attachment_cancel", json!({"uploadId": id, "threadId": thread}));
            async move {
                read.await
                    .map_err(|_| "The upload cancellation was lost.".to_string())?
                    .map(drop)
            }
        },
    )
    .await
}

/// Rewrite a queued message and let the queue go after uploading its new attachments.
pub async fn save_with(runs: Runs, thread: String, seq: i64, text: String, draft: Draft) -> Result<(), String> {
    let images = attachments::session_images(&draft);
    let files = upload_files(&runs, &thread, &draft).await?;
    runs.queue_edit_attached(thread, seq, text, images, files).await
}
