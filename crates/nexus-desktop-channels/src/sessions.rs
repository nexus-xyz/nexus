//! A public @nexus turn is tied to a successfully posted message. The private
//! assistant, message edits and incoming events can never enter this path.
use super::*;
use nexus_board_client::{Error, ThreadAgent, ThreadChoice, ThreadSession, ThreadTarget};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Default)]
pub(super) struct Sessions {
    pub target: ThreadTarget,
    pub links: HashMap<String, ThreadSession>,
    pub following: HashMap<String, Task<()>>,
    pub answer_error: HashMap<String, &'static str>,
    pub pending: HashMap<String, Task<()>>,
    pub connecting: HashMap<String, Task<()>>,
    pub notices: HashMap<String, PlanNotice>,
    pub incompatible: std::collections::HashSet<String>,
    pub feedback: HashMap<String, Feedback>,
    pub checking: bool,
    pub unavailable: bool,
    capabilities: Option<Task<()>>,
    lookup: Option<Task<()>>,
}

pub(super) struct Feedback {
    pub message: String,
    pub agent: ThreadAgent,
    pub choice: Option<ThreadChoice>,
    pub text: &'static str,
    pub retry: bool,
}

pub(super) fn tagged(text: &str) -> bool {
    tag_range(text).is_some()
}

/// Locate the same prose token for sending and for the transcript. Keep byte
/// offsets in the original string when skipping Markdown spans.
pub(super) fn tag_range(text: &str) -> Option<std::ops::Range<usize>> {
    if !text.contains('@') {
        return None;
    }
    static IGNORE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s:```.*?(?:```|\z)|~~~.*?(?:~~~|\z))|``[^`\n]*``|`[^`\n]*`|(?m:^(?: {0,3}>| {4}|\t).*$)")
            .expect("Markdown code and quotes")
    });
    static TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:^|[\s(\[{"'“])(@nexus)(?:$|[\s,;:!?)\]}"'”]|\.(?:\s|$))"#).expect("Nexus mention")
    });
    let mut excluded = IGNORE.find_iter(text).peekable();
    let mut offset = 0;
    while let Some(hit) = TAG.captures_at(text, offset) {
        let tag = hit.get(1)?;
        while excluded.peek().is_some_and(|span| span.end() <= tag.start()) {
            excluded.next();
        }
        if excluded.peek().is_none_or(|span| span.start() >= tag.end()) {
            return Some(tag.range());
        }
        offset = tag.end();
    }
    None
}

fn failure(error: Error) -> (&'static str, bool) {
    match error {
        Error::Forbidden(e) if e.code == "starter_only" => {
            ("Only the person who started this session can steer it.", false)
        }
        Error::Unauthorized(_) => ("Sign in again to ask Nexus.", false),
        Error::Forbidden(e) if e.code == "session_permission_required" => {
            ("You need permission to run a session in this workspace.", false)
        }
        Error::Forbidden(_) => ("You can’t request a session from this post.", false),
        Error::NotFound(e) if e.code == "sessions_disabled" => {
            ("Message posted. Plan sessions are off for this account.", false)
        }
        Error::NotFound(_) => ("This thread is unavailable for sessions.", false),
        Error::Api(e) if e.code == "tag_required" => ("Use @nexus in your message outside code or a quote.", false),
        Error::Api(e) if e.code == "plan_unavailable" => (
            "Message posted. Your plan is unavailable. Check your subscription and try again.",
            true,
        ),
        Error::Conflict(e) if e.code == "plan_changed" => (
            "The workspace changed providers. Refresh Channels and check the plan before sending again.",
            false,
        ),
        Error::Conflict(e) if e.code == "different_plan" => (
            "This session uses different billing. Start a new thread to use your plan.",
            false,
        ),
        Error::Api(e) if e.code == "session_refused" => {
            ("Nexus declined the request. Check the workspace settings.", false)
        }
        Error::Api(e) if e.code == "sessions_busy" => ("Nexus is busy. Try again in a moment.", true),
        Error::Conflict(e) if matches!(e.code.as_str(), "choice_changed" | "thread_changed") => (
            "These settings no longer match this thread. Review them before asking again.",
            false,
        ),
        Error::Conflict(e) if e.code == "turn_pending" => (
            "The request may already be queued. Wait for its reply before trying again.",
            false,
        ),
        Error::Conflict(_) => ("The session is starting. Try again in a moment.", true),
        _ => ("Message posted. Nexus couldn’t confirm the session.", true),
    }
}

impl Channels {
    pub(super) fn public_channel(&self) -> bool {
        self.destination
            .path
            .as_deref()
            .is_some_and(|path| !path.starts_with("dm/") && self.directory.room(path).is_none())
    }

    pub(super) fn plan_host(&self) -> bool {
        self.host.as_ref().map_or(cfg!(test), |host| host.supports_plans())
    }

    pub(super) fn session_channel(&self) -> bool {
        self.public_channel() && self.sessions.target.enabled && (self.sessions.target.sample || self.plan_host())
    }

    pub(super) fn requests_session(&self, text: &str) -> bool {
        self.session_channel() && tagged(text)
    }

    pub(super) fn can_request_turn(&self, pane: Pane) -> bool {
        self.session_channel()
            && !(pane == Pane::Thread && self.incompatible_plan())
            && (pane == Pane::Channel
                || self
                    .destination
                    .root
                    .as_ref()
                    .and_then(|root| self.sessions.links.get(root))
                    .is_none_or(|link| link.id.is_some()))
    }

    /// Start session is a shortcut into the same public thread composer. The person
    /// still supplies the instruction and sends it. Preserve text already there.
    pub(super) fn prepare_session_request(&mut self, root: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.destination.root.as_deref() != Some(root)
            || self.reply_box.editor.edit.is_some()
            || self.writing.is_some()
        {
            return;
        }
        self.reply_box.input.update(cx, |input, cx| {
            if !tagged(&input.value()) {
                input.set_selected_range(0..0, cx);
                input.insert("@nexus ".to_owned(), w, cx);
            }
            let end = input.value().len();
            input.set_selected_range(end..end, cx);
            input.focus(w, cx);
        });
        cx.notify();
    }

    pub(super) fn turn_pending(&self, pane: Pane) -> bool {
        pane == Pane::Thread
            && self.destination.root.as_ref().is_some_and(|root| {
                self.sessions.pending.contains_key(root)
                    || self.sessions.connecting.contains_key(root)
                    || self.sessions.following.contains_key(root)
            })
    }

    pub(super) fn load_thread_target(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.board() else { return };
        self.sessions.checking = true;
        let job = start(async move { board.thread_target().await });
        self.sessions.capabilities = Some(cx.spawn(async move |this, cx| {
            let target = job.await.ok().and_then(Result::ok);
            let _ = this.update(cx, |this, cx| {
                if this.board().is_none() {
                    return;
                }
                this.sessions.checking = false;
                this.sessions.unavailable = target.is_none();
                this.sessions.target = target.unwrap_or_default();
                this.lookup_session(cx);
                cx.notify();
            });
        }));
    }

    pub(super) fn check_session_receipt(&mut self, cx: &mut Context<Self>) {
        if self
            .thread
            .iter()
            .any(|m| m.by.profile.as_deref() == Some("nexus") && !m.deleted)
        {
            self.lookup_session(cx);
        }
    }

    pub(super) fn lookup_session(&mut self, cx: &mut Context<Self>) {
        self.sessions.lookup = None;
        let Some(root) = self.destination.root.clone() else {
            return;
        };
        if !self.public_channel()
            || !self.sessions.target.enabled
            || self.sessions.connecting.contains_key(&root)
            || self.sessions.following.contains_key(&root)
            || self.sessions.pending.contains_key(&root)
        {
            return;
        }
        let Some(board) = self.board() else { return };
        let key = root.clone();
        let job = start(async move { board.thread_session(&key).await });
        self.sessions.lookup = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                if !this.connected()
                    || this.sessions.pending.contains_key(&root)
                    || this.sessions.following.contains_key(&root)
                    || this.sessions.connecting.contains_key(&root)
                {
                    return;
                }
                match result {
                    Ok(Ok(Some(session))) if session.root == root => {
                        let resume = session.pending && session.id.is_some();
                        this.sessions.links.insert(root.clone(), session);
                        if resume {
                            if this.plan_host() {
                                this.connect_plan(&root, false, cx);
                            } else {
                                this.follow_answers(&root, cx);
                            }
                        } else {
                            this.sessions.answer_error.remove(&root);
                        }
                    }
                    Ok(Err(Error::Conflict(e))) if e.code == "different_plan" => {
                        this.sessions.incompatible.insert(root);
                    }
                    _ => return,
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn tagged_post(
        &mut self,
        post: &Message,
        agent: ThreadAgent,
        choice: Option<ThreadChoice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.public_channel()
            || self.destination.path.as_ref() != Some(&post.channel)
            || self
                .session
                .as_ref()
                .is_none_or(|session| session.actor != post.by.actor)
            || post.by.profile.is_some()
            || post.deleted
            || post.edited_at.is_some()
        {
            return;
        }
        let root = post.re.as_ref().unwrap_or(&post.id).clone();
        if self.visible(cx) && self.destination.root.as_ref() != Some(&root) && self.conversations.mode.is_none() {
            let to = Destination {
                path: Some(post.channel.clone()),
                root: Some(root.clone()),
            };
            self.select(to, window, cx);
            self.focus_current(window, cx);
        }
        if self.sessions.target.agent != Some(agent) || !self.session_channel() {
            self.sessions.feedback.insert(
                root,
                Feedback {
                    message: post.id.clone(),
                    choice,
                    agent,
                    retry: false,
                    text: "Message posted. Session settings changed. Review your plan before sending a new request.",
                },
            );
            cx.notify();
            return;
        }
        self.send_turn(root, post.id.clone(), choice, cx);
    }

    pub(super) fn request_turn(&mut self, root: String, message: String, cx: &mut Context<Self>) {
        let Some(last) = self
            .sessions
            .feedback
            .get(&root)
            .filter(|f| f.retry && f.message == message)
        else {
            return;
        };
        self.send_turn(root, message, last.choice.clone(), cx);
    }

    fn send_turn(&mut self, root: String, message: String, choice: Option<ThreadChoice>, cx: &mut Context<Self>) {
        if !self.session_channel()
            || self.sessions.pending.contains_key(&root)
            || self.sessions.following.contains_key(&root)
        {
            return;
        }
        let Some(agent) = self.sessions.target.agent else {
            return;
        };
        if self
            .sessions
            .feedback
            .get(&root)
            .is_some_and(|last| last.message == message && last.agent != agent)
        {
            return;
        }
        self.sessions.feedback.remove(&root);
        let ready = self.prepare_turn(&root, &message, agent, choice.clone(), cx);
        let key = root.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = match ready.await {
                Ok(configured) => {
                    let board = this.read_with(cx, |this, _| {
                        (this.session_channel() && this.sessions.target.agent == Some(agent))
                            .then(|| this.board())
                            .flatten()
                    });
                    if let Ok(Some(board)) = board {
                        let source = message.clone();
                        let requested = choice.clone();
                        start(async move {
                            board
                                .request_with_choice(&source, agent, requested.as_ref(), configured)
                                .await
                        })
                        .await
                        .map_err(|_| "Couldn’t reach Channels.")
                    } else {
                        Err("Message posted. Check the current account and plan before retrying.")
                    }
                }
                Err(text) => Err(text),
            };
            let _ = this.update(cx, |this, cx| {
                this.sessions.pending.remove(&root);
                this.sessions.notices.remove(&root);
                if this.board().is_none() {
                    return;
                }
                let (text, retry) = match result {
                    Ok(Ok(session)) if session.root == root && session.id.is_some() => {
                        this.sessions.answer_error.remove(&root);
                        this.sessions.links.insert(root.clone(), session);
                        this.sessions.feedback.remove(&root);
                        this.connect_plan(&root, true, cx);
                        cx.notify();
                        return;
                    }
                    Ok(Err(error)) => failure(error),
                    Err(text) => (text, true),
                    _ => ("Couldn’t verify the session. Your message was posted.", true),
                };
                this.sessions.feedback.insert(
                    root,
                    Feedback {
                        message,
                        choice,
                        text,
                        retry,
                        agent,
                    },
                );
                cx.notify();
            });
        });
        self.sessions.pending.insert(key, task);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{tag_range, tagged};

    #[test]
    fn mark_only_the_live_tag_even_after_emoji_and_code() {
        let text = "> @nexus ignored\n\n❄️ `@nexus` @Nexus please help";
        let range = tag_range(text).expect("tag in prose");
        assert_eq!(range.start, text.rfind('@').expect("mention marker"));

        assert_eq!(&text[range], "@Nexus");
    }

    #[test]
    fn only_an_explicit_prose_mention_requests_work() {
        for text in [
            "@nexus",
            "Confirmed. @Nexus fix it and add a test.",
            "@NEXUS, check this",
            "`code`\n@nexus: review",
            "quoted:\n> example\n\n@nexus please review",
            "> @nexus\n@nexus take a look",
        ] {
            assert!(tagged(text), "{text}");
        }
        for text in [
            "@nexusbot",
            "me@nexus.example",
            "@nexus.example",
            "@nexus-tools",
            "@nexus/agent",
            "`@nexus`",
            "```sh\n@nexus go\n```",
            "~~~\n@nexus ignored",
            "> @nexus quoted",
            "    @nexus code",
            r"\@nexus",
            "https://example.org/@nexus",
            "@[nexus:user:usr_ana]",
        ] {
            assert!(!tagged(text), "{text}");
        }
    }
}
