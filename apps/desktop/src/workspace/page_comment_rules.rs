//! A page's comments as Gateway sends them (`GET /v1/pages/{id}/comments`), and the rules the Artifacts tab's
//! comments rail draws by: threads, which are open, who may resolve or delete, and what a new comment sends. No views
//! here; `workspace/page_comments.rs` draws them.

use serde::Deserialize;
use serde_json::{Value, json};

use super::page_comment_anchors::Anchor;

/// The longest comment Gateway takes, in characters.
pub const MAX_BODY: usize = 4000;

/// One comment. A thread's first comment has no `thread_id`; a reply names its thread's first comment.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub id: String,
    #[serde(default)]
    pub thread_id: Option<String>,
    /// The author's name or email. Gateway leaves it out for a reader outside the page's organization.
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub mine: bool,
    pub body: String,
    /// The passage a thread is about, on a doc.
    #[serde(default)]
    pub quote: Option<String>,
    /// The text just before and after the passage, which finds it again.
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub suffix: Option<String>,
    /// The point on a design's board a thread is pinned to.
    #[serde(default)]
    pub pin: Option<Value>,
    /// The version it was made on.
    #[serde(default)]
    pub version: i64,
    #[serde(default)]
    pub resolved_at: Option<String>,
    pub created_at: String,
}

/// A page's comments, oldest first, and whether you own the page: then you may resolve and delete any.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Comments {
    pub comments: Vec<Comment>,
    #[serde(default)]
    pub owner: bool,
}

/// A thread: its first comment and its replies, oldest first.
#[derive(Debug, Clone, PartialEq)]
pub struct Thread {
    pub root: Comment,
    pub replies: Vec<Comment>,
}

impl Thread {
    pub fn open(&self) -> bool {
        self.root.resolved_at.is_none()
    }
}

/// Gather `comments` (oldest first) into threads, oldest thread first. A reply whose thread is gone is dropped.
pub fn threads(comments: &[Comment]) -> Vec<Thread> {
    let mut threads: Vec<Thread> = comments
        .iter()
        .filter(|comment| comment.thread_id.is_none())
        .map(|root| Thread {
            root: root.clone(),
            replies: Vec::new(),
        })
        .collect();
    for reply in comments.iter().filter(|comment| comment.thread_id.is_some()) {
        if let Some(thread) = threads
            .iter_mut()
            .find(|thread| reply.thread_id.as_deref() == Some(thread.root.id.as_str()))
        {
            thread.replies.push(reply.clone());
        }
    }
    threads
}

/// How many threads are open: the count on the header's Comments button.
pub fn open_count(threads: &[Thread]) -> usize {
    threads.iter().filter(|thread| thread.open()).count()
}

/// Which threads the rail lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Open,
    Resolved,
    All,
}

impl Filter {
    pub const ALL: [Filter; 3] = [Filter::Open, Filter::Resolved, Filter::All];

    pub fn label(self) -> &'static str {
        match self {
            Filter::Open => "Open",
            Filter::Resolved => "Resolved",
            Filter::All => "All",
        }
    }

    pub fn shows(self, thread: &Thread) -> bool {
        match self {
            Filter::Open => thread.open(),
            Filter::Resolved => !thread.open(),
            Filter::All => true,
        }
    }

    /// What the rail says when this filter lists nothing.
    pub fn empty(self) -> &'static str {
        match self {
            Filter::Open => "No open comments.",
            Filter::Resolved => "No resolved comments.",
            Filter::All => "No comments yet.",
        }
    }
}

/// Whether you may resolve `thread` or open it again: you started it, or the page is yours.
pub fn can_resolve(thread: &Thread, owner: bool) -> bool {
    owner || thread.root.mine
}

/// Whether you may delete `comment`: you wrote it, or the page is yours.
pub fn can_delete(comment: &Comment, owner: bool) -> bool {
    owner || comment.mine
}

/// Whether Ask Nexus shows on `thread`: only the page's owner may ask, and only on an open thread.
pub fn can_ask(thread: &Thread, owner: bool) -> bool {
    owner && thread.open()
}

/// Whether the head shows Ask Nexus on every open thread: the page is yours and more than one thread is open.
pub fn can_ask_all(threads: &[Thread], owner: bool) -> bool {
    owner && open_count(threads) > 1
}

/// The name a comment shows under.
pub fn author(comment: &Comment) -> String {
    match comment.author.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => name.to_string(),
        _ if comment.mine => "You".into(),
        _ => "Someone outside your organization".into(),
    }
}

/// Up to two initials for an avatar: "Ana Ruiz" is "AR", "ana@acme.com" is "A".
pub fn initials(name: &str) -> String {
    let name = name.split('@').next().unwrap_or(name);
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// Why a new comment cannot be sent: it is empty, or too long.
#[derive(Debug, PartialEq, Eq)]
pub enum Draft {
    Empty,
    TooLong(usize),
}

/// The body of `POST /v1/pages/{id}/comments` for `text`: a reply in `thread`, or a new thread on `anchor` (a passage
/// or a pin) or on the whole page, made on `version` when it is known.
pub fn new_comment(
    text: &str,
    thread: Option<&str>,
    anchor: Option<&Anchor>,
    version: Option<u32>,
) -> Result<Value, Draft> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Draft::Empty);
    }
    let length = text.chars().count();
    if length > MAX_BODY {
        return Err(Draft::TooLong(length));
    }
    let mut body = json!({ "body": text });
    match thread {
        Some(thread) => body["threadId"] = json!(thread),
        None => {
            if let Some(version) = version {
                body["version"] = json!(version);
            }
            if let (Some(body), Some(Value::Object(fields))) = (body.as_object_mut(), anchor.map(Anchor::fields)) {
                body.extend(fields);
            }
        }
    }
    Ok(body)
}

/// What a refused comment call says, by Gateway's code; `None` for one the caller words itself.
pub fn refusal(code: Option<&str>) -> Option<&'static str> {
    match code? {
        "page_comment_limit" => {
            Some("This page has 1,000 comments, the most it can hold. Resolve or delete some first.")
        }
        "page_comment_forbidden" => Some("Only its author or the page's owner can change that."),
        "pages_off" => Some("Your organization turned pages off."),
        "page_not_found" => Some("This page is no longer shared with you."),
        "page_owner_only" => Some("Only the page's owner can ask Nexus to change it."),
        _ => None,
    }
}

/// Whether a refusal means comments are not for you on this page at all: the rail and its button then hide.
pub fn hides_comments(status: u16, code: Option<&str>) -> bool {
    status == 404 || code == Some("pages_off")
}

#[cfg(test)]
#[path = "page_comment_rules_tests.rs"]
mod tests;
