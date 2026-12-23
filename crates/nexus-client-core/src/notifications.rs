//! Gateway's notification routes: the inbox, its settings and the one switch for the monthly usage report, and the
//! ask to an organization's owner.
//!
//! Each path is named once here. The caller sends the call with its own transport and reads the answer as it always
//! did. [`mark_all_read`] is the one call here that takes many requests.

use std::collections::HashSet;

use futures::StreamExt as _;
use serde_json::{Value, json};

use crate::Result;
use crate::http::{Http, Method, call};
use crate::url::enc;

/// `GET`: a page of the inbox, newest first ([`page`]).
pub const INBOX: &str = "/v1/notifications";
/// `GET`: the inbox's first page, unread only.
pub const UNREAD: &str = "/v1/notifications?unread=true";
/// `GET` and `PUT`: the person's channels (email, push) per notification group.
pub const SETTINGS: &str = "/v1/notifications/settings";
/// `GET` and `PUT`: the monthly usage report's switch (`on`).
pub const MONTH_REPORT: &str = "/v1/notifications/settings/month-report";
/// `POST`: ask the organization's owner to fix a blocked setup (`block`).
pub const ASK_OWNER: &str = "/v1/notifications/ask-owner";
/// `GET`: the public key a browser subscribes to Web Push with (`publicKey`). A 503 means this Gateway sends no push.
pub const PUSH_KEY: &str = "/v1/notifications/push-key";
/// `POST`: register a device for push, or refresh it (`platform`, `token`). The same token answers the same device.
pub const DEVICES: &str = "/v1/notifications/devices";
/// `PUT`: whether the person is at this computer (`computerId`, `active`). Gateway holds an `active: true` for two
/// minutes and sends no phone push while one holds.
pub const PHONE_PUSH_PRESENCE: &str = "/v1/notifications/phone-push/presence";
/// `POST`: a push to the person's phones that names a moment of a session and nothing of its content (`kind`,
/// `computerId`, `sessionId`, `seq`). Gateway sends each moment once.
pub const PHONE_PUSH_SEND: &str = "/v1/notifications/phone-push/send";

/// `GET`: a page of the inbox: the first, or the one after `cursor`, and `unread` leaves the read ones out.
pub fn page(cursor: Option<&str>, unread: bool) -> String {
    let mut query = Vec::new();
    if let Some(cursor) = cursor {
        query.push(format!("cursor={}", enc(cursor)));
    }
    if unread {
        query.push("unread=true".to_string());
    }
    if query.is_empty() {
        INBOX.to_string()
    } else {
        format!("{INBOX}?{}", query.join("&"))
    }
}

/// `GET`: the unread items after `cursor`, to walk every unread page.
pub fn unread_after(cursor: &str) -> String {
    format!("{UNREAD}&cursor={}", enc(cursor))
}

/// `POST`: mark one item (`action` is `read` or `done`). Gateway answers with the item.
pub fn mark(id: &str, action: &str) -> String {
    format!("{INBOX}/{}/{action}", enc(id))
}

/// `DELETE`: stop push to one of the person's devices, `signed_out` when they sign out on it. 404: it is gone.
pub fn device(id: &str, signed_out: bool) -> String {
    let reason = if signed_out { "?reason=signed_out" } else { "" };
    format!("{DEVICES}/{}{reason}", enc(id))
}

/// The unread pages [`mark_all_read`] reads for ids: 50 a page, so up to 1,000 notifications.
const MAX_PAGES: usize = 20;
/// The marks it has in flight at once.
const PARALLEL: usize = 8;

/// Marks one item (`action` is `read` or `done`), and gives the item as Gateway has it now.
pub async fn send_mark<H: Http>(http: &H, id: &str, action: &str) -> Result<Value> {
    call(http, Method::POST, &mark(id, action), Some(json!({}))).await
}

/// Marks read every unread item: those on screen (`known`) and those on pages not read yet. Gateway has no bulk mark,
/// so each is a request of its own. One answer per item, and one more when a page could not be read.
pub async fn mark_all_read<H: Http>(http: &H, known: Vec<String>) -> Vec<Result<Value>> {
    let mut results = Vec::new();
    let mut ids = known;
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let path = cursor.as_deref().map_or_else(|| UNREAD.to_string(), unread_after);
        let page = match call(http, Method::GET, &path, None).await {
            Ok(page) => page,
            Err(error) => {
                results.push(Err(error));
                break;
            }
        };
        let items = page.get("items").and_then(Value::as_array).into_iter().flatten();
        let unread = items.filter(|item| item.get("readAt").is_none_or(Value::is_null));
        ids.extend(unread.filter_map(|item| item.get("id")?.as_str().map(String::from)));
        let next = page.get("nextCursor").and_then(Value::as_str);
        cursor = next.filter(|next| !next.is_empty()).map(String::from);
        if cursor.is_none() {
            break;
        }
    }
    let mut seen = HashSet::new();
    ids.retain(|id| seen.insert(id.clone()));
    let marks = futures::stream::iter(ids)
        .map(|id| async move { send_mark(http, &id, "read").await })
        .buffer_unordered(PARALLEL)
        .collect::<Vec<_>>()
        .await;
    results.extend(marks);
    results
}

#[cfg(test)]
#[path = "notifications_tests.rs"]
mod tests;
