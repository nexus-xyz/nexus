//! Gateway's routes for a page's comments: the threads people leave on a doc's passage, a design's board or the whole
//! page, and the owner's ask to Nexus to make the change a thread asks for.
//!
//! Each path is named once here. The caller sends the call with its own transport and reads the answer as it always
//! did.

use crate::url::enc;

/// `GET`: the page's comments, oldest first, with whether you own the page. `POST`: a new thread or a reply.
pub fn list(page: &str) -> String {
    format!("/v1/pages/{}/comments", enc(page))
}

/// `PATCH` (`{"resolved": bool}`) resolves a thread or opens it again; `DELETE` removes a comment, and a thread's
/// replies with it.
pub fn comment(page: &str, comment: &str) -> String {
    format!("{}/{}", list(page), enc(comment))
}

/// `POST`: the owner asks Nexus to make the change one thread asks for. Gateway opens a chat and answers with it and
/// the instruction to send there.
pub fn ask(page: &str, comment: &str) -> String {
    format!("{}/ask", self::comment(page, comment))
}

/// `POST` (`{"threadIds": [...]}`, or no ids for every open thread): the owner asks Nexus about several threads in
/// one chat.
pub fn ask_many(page: &str) -> String {
    format!("{}/ask", list(page))
}

#[cfg(test)]
#[path = "page_comments_tests.rs"]
mod tests;
