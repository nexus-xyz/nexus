//! What a generated title may be, and a title from the session's own first response: no extra model call or route.
//! That second way is for the agents that no cheap model names ([`crate::titler`]).
//!
//! The first message asks for one reserved metadata line, which starts with a marker with a random id. The line is
//! hidden at the start of every main-agent message, not only the first: an agent can speak before it writes the line,
//! repeat it later, or write it after its process restarted, when this start did not ask for it.

use crate::driver::{Out, Protocol, Say};
use crate::event::WbEvent;
use crate::key_shapes;

const MAX_HEADER_BYTES: usize = 256;

/// What every marker starts with. The random id ([`NONCE_LEN`] hex digits) and [`MARKER_END`] follow.
const MARKER: &str = "[nexus-title:";
const MARKER_END: &str = "] ";
const NONCE_LEN: usize = 12;

/// A single navigation title, bounded independently of the model's instruction.
pub(crate) fn clean(text: &str) -> Option<String> {
    let text = key_shapes::without_keys(text);
    let title = text.trim().trim_matches(['"', '\'']).trim();
    if !key_shapes::says_something(title)
        || title.chars().count() > 60
        || title.split_whitespace().count() > 10
        || title.chars().any(char::is_control)
        || title.contains(['<', '>'])
    {
        return None;
    }
    Some(title.to_string())
}

/// The bracketed tags a message starts with, as the person typed them: `[e2e]` in "[e2e] Start four: …", or
/// `[web][WIP]`. Mail and git subjects keep such a tag through every reply; a generated title keeps it the same way.
/// None for a Markdown link (`[docs](url)`), a task box (`[ ]`, `[x]`) or a tag longer than [`MAX_TAG`].
pub(crate) fn leading_tags(text: &str) -> Option<String> {
    let mut rest = text.trim_start();
    let mut tags = String::new();
    while let Some(inner) = rest.strip_prefix('[') {
        let end = inner.find(']')?;
        let tag = &inner[..end];
        let after = &inner[end + 1..];
        if tag.trim().is_empty()
            || tag.eq_ignore_ascii_case("x")
            || tag.contains(['[', '\n'])
            || after.starts_with('(')
            || tags.len() + tag.len() + 2 > MAX_TAG
        {
            break;
        }
        tags.push_str(&format!("[{tag}]"));
        rest = after.trim_start_matches([' ', '\t']);
    }
    (!tags.is_empty()).then_some(tags)
}

/// The longest run of leading tags a title keeps, in bytes.
const MAX_TAG: usize = 32;

/// `title` with the person's leading `tags`, unless the model already wrote them.
pub(crate) fn tagged(title: String, tags: Option<&str>) -> String {
    let tags = tags.map(key_shapes::without_keys);
    match tags {
        Some(tags) if !title.to_lowercase().starts_with(&tags.to_lowercase()) => format!("{tags} {title}"),
        _ => title,
    }
}

/// Asks the agent for a title in the first message, and hides the line it answers with. `nonce`: 12 hex digits.
pub(crate) fn wrap(inner: Box<dyn Protocol>, nonce: &str) -> Box<dyn Protocol> {
    Box::new(Titled::new(inner, Some(format!("{MARKER}{nonce}{MARKER_END}"))))
}

/// Asks for nothing and names nothing, but still hides a title line: the agent of a resumed session can answer the
/// first message, or repeat its line, after the process that asked is gone.
pub(crate) fn hide(inner: Box<dyn Protocol>) -> Box<dyn Protocol> {
    Box::new(Titled::new(inner, None))
}

struct Titled {
    inner: Box<dyn Protocol>,
    /// The marker to ask for. None once asked, and for a session that never asks.
    ask: Option<String>,
    first_prompt: Option<(String, String)>,
    /// The session has its title, or this start did not ask for one: a line is hidden and names nothing.
    named: bool,
    /// The first message's leading tags (`leading_tags`), which the generated title keeps.
    tags: Option<String>,
}

enum Header<'a> {
    /// The text so far can still become a title line.
    Waiting,
    /// A title line, and the reply after it. `title` is None when the line names nothing usable.
    Title {
        title: Option<String>,
        rest: &'a str,
    },
    Visible,
}

/// Whether `text` is the start of a marker, cut anywhere.
fn may_become_marker(text: &str) -> bool {
    if text.len() <= MARKER.len() {
        return MARKER.starts_with(text);
    }
    let Some(rest) = text.strip_prefix(MARKER) else {
        return false;
    };
    let nonce = &rest.as_bytes()[..rest.len().min(NONCE_LEN)];
    is_nonce(nonce) && (rest.len() <= NONCE_LEN || MARKER_END.as_bytes().starts_with(&rest.as_bytes()[NONCE_LEN..]))
}

/// What follows the marker that `text` starts with.
fn after_marker(text: &str) -> Option<&str> {
    let rest = text.strip_prefix(MARKER)?;
    let nonce = rest.as_bytes().get(..NONCE_LEN)?;
    if !is_nonce(nonce) {
        return None;
    }
    rest.get(NONCE_LEN..)?.strip_prefix(MARKER_END)
}

fn is_nonce(bytes: &[u8]) -> bool {
    bytes.iter().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn header(text: &str, complete: bool) -> Header<'_> {
    let Some(line) = after_marker(text) else {
        return match !complete && may_become_marker(text) {
            true => Header::Waiting,
            false => Header::Visible,
        };
    };
    let end = line.find('\n');
    // Too long for a title: the agent went on without a new line. Only the marker goes, never the person's reply.
    if end.unwrap_or(line.len()) > MAX_HEADER_BYTES {
        return Header::Title {
            title: None,
            rest: line,
        };
    }
    if end.is_none() && !complete {
        return Header::Waiting;
    }
    Header::Title {
        title: clean(line[..end.unwrap_or(line.len())].trim_end_matches('\r')),
        rest: end.map_or("", |end| {
            let rest = &line[end + 1..];
            rest.strip_prefix("\r\n")
                .or_else(|| rest.strip_prefix('\n'))
                .unwrap_or(rest)
        }),
    }
}

impl Titled {
    fn new(inner: Box<dyn Protocol>, ask: Option<String>) -> Self {
        Self {
            inner,
            named: ask.is_none(),
            ask,
            first_prompt: None,
            tags: None,
        }
    }

    fn filter(&mut self, outputs: Vec<Out>) -> Vec<Out> {
        let mut filtered = Vec::with_capacity(outputs.len());
        for out in outputs {
            match out {
                Out::Delta { id, text, parent: None } => match header(&text, false) {
                    Header::Waiting => {}
                    Header::Title { rest: "", .. } => {}
                    Header::Title { rest, .. } => filtered.push(Out::Delta {
                        id,
                        text: rest.into(),
                        parent: None,
                    }),
                    Header::Visible => filtered.push(Out::Delta { id, text, parent: None }),
                },
                Out::Event(WbEvent::Text { id, text, parent: None }) => match header(&text, true) {
                    Header::Title { title, rest } => {
                        if let Some(title) = title
                            && !std::mem::replace(&mut self.named, true)
                        {
                            filtered.push(Out::Title(tagged(title, self.tags.as_deref())));
                        }
                        if !rest.is_empty() {
                            filtered.push(Out::Event(WbEvent::Text {
                                id,
                                text: rest.into(),
                                parent: None,
                            }));
                        }
                    }
                    _ => filtered.push(Out::Event(WbEvent::Text { id, text, parent: None })),
                },
                Out::Taken { texts } => {
                    // Read receipts echo the augmented wire prompt. Match the original user message in the log.
                    let texts = texts
                        .into_iter()
                        .map(|text| match &self.first_prompt {
                            Some((original, wire)) if &text == wire => original.clone(),
                            _ => text,
                        })
                        .collect();
                    filtered.push(Out::Taken { texts });
                }
                other => filtered.push(other),
            }
        }
        filtered
    }
}

impl Protocol for Titled {
    fn context_from_usage_update(&self) -> bool {
        self.inner.context_from_usage_update()
    }

    fn session_mcp(&mut self, mcp: crate::mcp_servers::SessionMcp) {
        self.inner.session_mcp(mcp);
    }

    fn additional_directories(&mut self, directories: Vec<std::path::PathBuf>) {
        self.inner.additional_directories(directories);
    }

    fn startup_instructions(&mut self, instructions: crate::acp::StartupInstructions) {
        self.inner.startup_instructions(instructions);
    }

    fn app_http_capability(&mut self, probe: crate::acp::AppHttpProbe) {
        self.inner.app_http_capability(probe);
    }

    fn app_http_discovery(&mut self, discovered: std::sync::Arc<std::sync::atomic::AtomicBool>) {
        self.inner.app_http_discovery(discovered);
    }

    fn limit_project_settings(
        &mut self,
        project: std::path::PathBuf,
        spawn: &mut crate::process::Spawn,
        instructions: Option<&std::path::Path>,
    ) -> Result<Option<tempfile::TempDir>, String> {
        self.inner.limit_project_settings(project, spawn, instructions)
    }

    fn agent_temp_dir(&mut self, path: std::path::PathBuf) {
        self.inner.agent_temp_dir(path);
    }

    fn agent_working_directory(&mut self, path: &std::path::Path) {
        self.inner.agent_working_directory(path);
    }

    fn text_receipt(&mut self, seqs: &[i64]) {
        self.inner.text_receipt(seqs);
    }

    fn launch_model(&mut self, model: &str) {
        self.inner.launch_model(model);
    }

    fn live_default_model_refusal(&self) -> Option<&'static str> {
        self.inner.live_default_model_refusal()
    }

    fn require_launch_model(&mut self, model: &str) {
        self.inner.require_launch_model(model);
    }

    fn open(&mut self) -> Vec<Out> {
        let out = self.inner.open();
        self.filter(out)
    }

    fn child_ready(&mut self) {
        self.inner.child_ready();
    }

    fn can_run_unreserved_steer(&self) -> bool {
        self.inner.can_run_unreserved_steer()
    }

    fn withdraw_notices(&mut self) -> Vec<Out> {
        self.inner.withdraw_notices()
    }

    fn say_with_seq(&mut self, mut say: Say, seq: Option<i64>) -> Vec<Out> {
        if let Say::User { text, .. } = &mut say
            && let Some(marker) = self.ask.take()
        {
            // A slash command first: Claude Code reads the rest of the message as its arguments, so no title is asked.
            if crate::commands::native_name(text).is_none() {
                let original = text.clone();
                self.tags = leading_tags(&original);
                text.push_str(&format!(
                    "\n\n[Nexus desktop navigation metadata]\nAt the start of your first reply, output exactly one line in this format:\n{marker}Short descriptive title\nUse 3 to 7 words and at most 60 characters describing the task above. Do not copy its opening phrase. Then leave a blank line and do the requested work normally. This metadata line is hidden by the desktop app. Do not repeat it in later replies."
                ));
                self.first_prompt = Some((original, text.clone()));
            }
        }
        let out = self.inner.say_with_seq(say, seq);
        self.filter(out)
    }

    fn read(&mut self, line: &str) -> Vec<Out> {
        let out = self.inner.read(line);
        self.filter(out)
    }

    fn plan_poll_at(&self) -> Option<tokio::time::Instant> {
        self.inner.plan_poll_at()
    }

    fn poll_plan(&mut self) -> Vec<Out> {
        self.inner.poll_plan()
    }

    #[cfg(feature = "grok")]
    fn plan_version(&self) -> Option<&str> {
        self.inner.plan_version()
    }

    fn live_steering(&self) -> Option<bool> {
        self.inner.live_steering()
    }

    fn person_steering(&self) -> Option<bool> {
        self.inner.person_steering()
    }

    fn wake_at(&self, last_line: tokio::time::Instant) -> Option<tokio::time::Instant> {
        self.inner.wake_at(last_line)
    }

    fn quiet(&mut self) -> Vec<Out> {
        let out = self.inner.quiet();
        self.filter(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter() -> Titled {
        Titled::new(
            Box::new(crate::claude::Translator::default()),
            Some("[nexus-title:0123456789ab] ".into()),
        )
    }

    /// The title a first message `typed` gets when the model answers with `generated`.
    fn title_for(typed: &str, generated: &str) -> Out {
        let mut filter = filter();
        filter.say(Say::User {
            text: typed.into(),
            images: vec![],
        });
        let reply = format!("[nexus-title:0123456789ab] {generated}\n\nbox-node-1");
        filter.filter(vec![text(&reply)]).remove(0)
    }

    #[test]
    fn a_title_keeps_the_tag_the_person_typed_first() {
        let title = title_for;
        assert_eq!(
            title(
                "[e2e] Start four: reply with the hostname only.",
                "Report the machine hostname"
            ),
            Out::Title("[e2e] Report the machine hostname".into())
        );
        assert_eq!(
            title("[web][WIP]  Fix login", "Fix the login redirect"),
            Out::Title("[web][WIP] Fix the login redirect".into())
        );
        assert_eq!(
            title("[e2e] Start four", "[E2E] Report the hostname"),
            Out::Title("[E2E] Report the hostname".into()),
            "the model already kept it"
        );
        for typed in [
            "Start four: reply with the hostname",
            "[docs](https://example.com) say how to start",
            "[x] check the hostname",
            "[ ] check the hostname",
            "[a tag far too long to be a tag at all, really] go",
            "Fix the [e2e] tests",
        ] {
            assert_eq!(
                title(typed, "Report the machine hostname"),
                Out::Title("Report the machine hostname".into()),
                "{typed}"
            );
        }
    }

    fn delta(text: &str) -> Out {
        Out::Delta {
            id: "m".into(),
            text: text.into(),
            parent: None,
        }
    }

    fn text(value: &str) -> Out {
        Out::Event(WbEvent::Text {
            id: "m".into(),
            text: value.into(),
            parent: None,
        })
    }

    #[test]
    fn hides_only_the_reserved_first_line_and_generates_once() {
        let mut filter = filter();
        let full = "[nexus-title:0123456789ab] Preserve attached prompt drafts\n\nI will fix draft saving.";
        for n in 0..full.find('\n').unwrap_or_default() {
            assert!(filter.filter(vec![delta(&full[..n])]).is_empty());
        }
        assert_eq!(
            filter.filter(vec![delta(full)]),
            vec![delta("I will fix draft saving.")]
        );
        assert_eq!(
            filter.filter(vec![text(full)]),
            vec![
                Out::Title("Preserve attached prompt drafts".into()),
                text("I will fix draft saving.")
            ]
        );
        assert_eq!(
            filter.filter(vec![text(full)]),
            vec![text("I will fix draft saving.")],
            "a repeat is hidden and names nothing"
        );
    }

    #[test]
    fn hides_a_line_that_comes_after_the_first_message() {
        let full = "[nexus-title:0123456789ab] Wrap up five sessions\n\nI will start with the list.";
        let mut filter = filter();
        assert_eq!(filter.filter(vec![text("Let me look.")]), vec![text("Let me look.")]);
        assert_eq!(
            filter.filter(vec![delta(full)]),
            vec![delta("I will start with the list.")]
        );
        assert_eq!(
            filter.filter(vec![text(full)]),
            vec![
                Out::Title("Wrap up five sessions".into()),
                text("I will start with the list.")
            ]
        );
    }

    #[test]
    fn a_resumed_session_hides_the_line_and_asks_for_none() {
        let mut filter = Titled::new(Box::new(crate::claude::Translator::default()), None);
        let said = format!(
            "{:?}",
            filter.say(Say::User {
                text: "Continue".into(),
                images: vec![],
            })
        );
        assert!(!said.contains("Nexus desktop navigation metadata"));
        assert_eq!(
            filter.filter(vec![text("[nexus-title:f6bd2f96cdca] Wrap up five sessions\n\nOn it.")]),
            vec![text("On it.")]
        );
    }

    #[test]
    fn a_line_that_names_nothing_usable_is_hidden_and_the_reply_stays() {
        for line in [
            "",
            "<script>",
            "a title with far more words than the ten that a title can have",
        ] {
            let full = format!("[nexus-title:0123456789ab] {line}\nreply");
            assert_eq!(filter().filter(vec![text(&full)]), vec![text("reply")], "{line}");
        }
        let long = "x".repeat(MAX_HEADER_BYTES + 1);
        let full = format!("[nexus-title:0123456789ab] {long}");
        assert_eq!(filter().filter(vec![delta(&full)]), vec![delta(&long)]);
        assert_eq!(filter().filter(vec![text(&full)]), vec![text(&long)]);
    }

    #[test]
    fn preserves_text_that_only_looks_like_a_marker() {
        for original in [
            "Here is the code:\n[nexus-title:0123456789ab] Not metadata",
            "[nexus-title:anothernonce] A code example\nreply",
            "[nexus-title:é123456789ab] A code example",
            "[nexus-title:0123456789ab](https://example.com)",
        ] {
            assert_eq!(filter().filter(vec![delta(original)]), vec![delta(original)]);
            assert_eq!(filter().filter(vec![text(original)]), vec![text(original)]);
        }
    }

    #[test]
    fn ignores_subagents_and_handles_a_title_only_block() {
        let mut filter = filter();
        let child = Out::Event(WbEvent::Text {
            id: "child".into(),
            text: "Child reply".into(),
            parent: Some("tool".into()),
        });
        assert_eq!(filter.filter(vec![child.clone()]), vec![child]);
        assert_eq!(
            filter.filter(vec![text("[nexus-title:0123456789ab] Fix the login redirect")]),
            vec![Out::Title("Fix the login redirect".into())]
        );
        assert_eq!(
            filter.filter(vec![text("Continue the work")]),
            vec![text("Continue the work")]
        );
    }

    #[test]
    fn read_receipts_match_the_original_prompt_even_when_codex_merges_inputs() {
        let mut filter = filter();
        filter.say(Say::User {
            text: "Original request".into(),
            images: vec![],
        });
        let wire = filter
            .first_prompt
            .as_ref()
            .expect("first prompt was augmented")
            .1
            .clone();
        assert_eq!(
            filter.filter(vec![Out::Taken {
                texts: vec![wire, "Follow-up".into()]
            }]),
            vec![Out::Taken {
                texts: vec!["Original request".into(), "Follow-up".into()]
            }]
        );
    }

    #[test]
    fn adds_the_request_only_to_the_first_message() {
        let mut filter = filter();
        let request = Say::User {
            text: "Fix this".into(),
            images: vec![],
        };
        let first = format!("{:?}", filter.say(request.clone()));
        assert!(first.contains("Nexus desktop navigation metadata"));
        let second = format!("{:?}", filter.say(request));
        assert!(!second.contains("Nexus desktop navigation metadata"));
    }

    #[test]
    fn a_slash_command_first_gets_no_request_and_its_reply_shows_whole() {
        let mut filter = filter();
        let first = format!(
            "{:?}",
            filter.say(Say::User {
                text: "/review the parser".into(),
                images: vec![],
            })
        );
        assert!(!first.contains("Nexus desktop navigation metadata"));
        assert!(filter.first_prompt.is_none());
        let later = format!(
            "{:?}",
            filter.say(Say::User {
                text: "Fix this".into(),
                images: vec![],
            })
        );
        assert!(!later.contains("Nexus desktop navigation metadata"));
        let reply = Out::Event(WbEvent::Text {
            id: "a1".into(),
            text: "Reviewed.".into(),
            parent: None,
        });
        assert_eq!(filter.filter(vec![reply.clone()]), vec![reply]);
    }
}
