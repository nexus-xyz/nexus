//! A text copy of the window for screen readers and the browser's find (Ctrl or Cmd + F): the chat list as links,
//! the open chat as a log that announces new messages.
//!
//! GPUI's web platform draws everything into one canvas and gives assistive technology nothing to read. The copy is
//! out of sight, in the page's DOM. It holds settled messages only: an answer joins it when it finishes, so a screen
//! reader announces it once.

/// What the copy shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    /// The open chat's title.
    pub title: String,
    pub chats: Vec<Link>,
    /// The open chat's id. None: a new chat.
    pub chat: Option<String>,
    pub messages: Vec<Line>,
    pub error: Option<String>,
}

/// A chat in the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub href: String,
    pub title: String,
    pub current: bool,
}

/// A message in the open chat.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub mine: bool,
    pub text: String,
}

/// How the log changes from one snapshot to the next.
#[derive(Debug, PartialEq, Eq)]
pub enum LogChange {
    Same,
    /// New messages from this index on: the screen reader announces them.
    Append(usize),
    /// Another chat: the log starts again, without announcing.
    Replace,
}

pub fn log_change(before: &Snapshot, after: &Snapshot) -> LogChange {
    let old = before.messages.len();
    // A new chat gets its id with its first answer; it is still the same chat.
    let other_chat = before.chat.is_some() && before.chat != after.chat;
    if other_chat || after.messages.len() < old || after.messages[..old] != before.messages[..] {
        LogChange::Replace
    } else if after.messages.len() > old {
        LogChange::Append(old)
    } else {
        LogChange::Same
    }
}

/// An answer's Markdown as the words a screen reader should say: link text without its URL, no `**`, `__`, backticks
/// or heading marks. Single `*` and `_` stay, so `snake_case` survives.
pub fn plain(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    for (index, line) in markdown.lines().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let hashes = line.len() - line.trim_start_matches('#').len();
        let line = match line[hashes..].strip_prefix(' ') {
            Some(heading) if (1..=6).contains(&hashes) => heading,
            _ => line,
        };
        inline(line, &mut out);
    }
    out
}

fn inline(mut rest: &str, out: &mut String) {
    while let Some(next) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**").or_else(|| rest.strip_prefix("__")) {
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix('`') {
            rest = after;
            continue;
        }
        if let Some(inner) = rest.strip_prefix("![").or_else(|| rest.strip_prefix('['))
            && let Some(close) = inner.find("](")
            && let Some(end) = inner[close + 2..].find(')')
        {
            inline(&inner[..close], out);
            rest = &inner[close + 2 + end + 1..];
            continue;
        }
        out.push(next);
        rest = &rest[next.len_utf8()..];
    }
}

#[cfg(target_family = "wasm")]
pub use dom::Mirror;

#[cfg(target_family = "wasm")]
mod dom {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::Closure;
    use web_sys::{Document, Element};

    use super::{Line, LogChange, Snapshot, log_change};

    /// The copy in the page.
    pub struct Mirror {
        document: Document,
        chats: Element,
        heading: Element,
        log: Element,
        alert: Element,
        last: Snapshot,
    }

    impl Mirror {
        pub fn new() -> Option<Mirror> {
            let document = web_sys::window()?.document()?;
            let root = element(&document, "div", &[("id", "nexus-a11y")])?;
            // Out of sight, still read and found: the usual visually-hidden pattern.
            let style = root.dyn_ref::<web_sys::HtmlElement>()?.style();
            for (name, value) in [
                ("position", "absolute"),
                ("width", "1px"),
                ("height", "1px"),
                ("overflow", "hidden"),
                ("clip-path", "inset(50%)"),
                ("white-space", "normal"),
            ] {
                style.set_property(name, value).ok()?;
            }
            let nav = element(&document, "nav", &[("aria-label", "Chats")])?;
            let chats = element(&document, "ul", &[])?;
            nav.append_child(&chats).ok()?;
            let main = element(&document, "main", &[])?;
            let heading = element(&document, "h1", &[])?;
            let log = element(
                &document,
                "div",
                &[("role", "log"), ("aria-live", "polite"), ("aria-label", "Messages")],
            )?;
            let alert = element(&document, "div", &[("role", "alert")])?;
            for child in [&heading, &log, &alert] {
                main.append_child(child).ok()?;
            }
            root.append_child(&nav).ok()?;
            root.append_child(&main).ok()?;
            document.body()?.append_child(&root).ok()?;
            follow_links(&nav);
            Some(Mirror {
                document,
                chats,
                heading,
                log,
                alert,
                last: Snapshot::default(),
            })
        }

        pub fn sync(&mut self, next: Snapshot) {
            if next == self.last {
                return;
            }
            if next.title != self.last.title {
                self.heading.set_text_content(Some(&next.title));
            }
            if next.chats != self.last.chats {
                self.chats.set_text_content(None);
                for chat in &next.chats {
                    let current = if chat.current { "page" } else { "false" };
                    let (Some(item), Some(link)) = (
                        element(&self.document, "li", &[]),
                        element(&self.document, "a", &[("href", &chat.href), ("aria-current", current)]),
                    ) else {
                        continue;
                    };
                    link.set_text_content(Some(&chat.title));
                    item.append_child(&link).ok();
                    self.chats.append_child(&item).ok();
                }
            }
            match log_change(&self.last, &next) {
                LogChange::Same => {}
                LogChange::Append(from) => self.append(&next.messages[from..]),
                LogChange::Replace => {
                    self.log.set_attribute("aria-busy", "true").ok();
                    self.log.set_text_content(None);
                    self.append(&next.messages);
                    self.log.remove_attribute("aria-busy").ok();
                }
            }
            if next.error != self.last.error {
                self.alert.set_text_content(next.error.as_deref());
            }
            self.label_composer();
            self.last = next;
        }

        fn append(&self, lines: &[Line]) {
            for line in lines {
                let Some(article) = element(&self.document, "article", &[]) else {
                    continue;
                };
                let who = element(&self.document, "h2", &[]);
                // `dir="auto"`: the browser picks each paragraph's direction, so a screen reader reads Arabic or Hebrew
                // as right to left.
                let text = element(&self.document, "p", &[("dir", "auto")]);
                if let (Some(who), Some(text)) = (who, text) {
                    who.set_text_content(Some(if line.mine { "You" } else { "Nexus" }));
                    text.set_text_content(Some(&line.text));
                    article.append_child(&who).ok();
                    article.append_child(&text).ok();
                }
                self.log.append_child(&article).ok();
            }
        }

        /// GPUI types through a hidden text area it creates; name it, so a screen reader says what it is for.
        fn label_composer(&self) {
            if let Ok(Some(area)) = self.document.query_selector("body > textarea")
                && !area.has_attribute("aria-label")
            {
                area.set_attribute("aria-label", "Message Nexus").ok();
            }
        }
    }

    fn element(document: &Document, tag: &str, attributes: &[(&str, &str)]) -> Option<Element> {
        let element = document.create_element(tag).ok()?;
        for (name, value) in attributes {
            element.set_attribute(name, value).ok()?;
        }
        Some(element)
    }

    /// A chat link opens the chat in place, as a click on its row does: the address changes, and the app follows it as
    /// it follows Back and Forward (`browser::on_history`).
    fn follow_links(nav: &Element) {
        let listener = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(|event: web_sys::MouseEvent| {
            let link = event
                .target()
                .and_then(|target| target.dyn_into::<Element>().ok())
                .and_then(|target| target.closest("a").ok().flatten());
            let Some(href) = link.and_then(|link| link.get_attribute("href")) else {
                return;
            };
            if event.ctrl_key() || event.meta_key() || event.shift_key() || event.button() != 0 {
                return;
            }
            event.prevent_default();
            crate::browser::push(&href);
            if let (Some(window), Ok(event)) = (web_sys::window(), web_sys::Event::new("popstate")) {
                window.dispatch_event(&event).ok();
            }
        });
        if nav
            .add_event_listener_with_callback("click", listener.as_ref().unchecked_ref())
            .is_ok()
        {
            listener.forget();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(chat: Option<&str>, texts: &[&str]) -> Snapshot {
        Snapshot {
            chat: chat.map(String::from),
            messages: texts
                .iter()
                .map(|text| Line {
                    mine: false,
                    text: text.to_string(),
                })
                .collect(),
            ..Snapshot::default()
        }
    }

    #[test]
    fn new_messages_in_the_same_chat_are_announced() {
        let before = snapshot(Some("a"), &["hi"]);
        assert_eq!(
            log_change(&before, &snapshot(Some("a"), &["hi", "hello"])),
            LogChange::Append(1)
        );
        assert_eq!(log_change(&before, &before.clone()), LogChange::Same);
        // A new chat takes its id with its first answer.
        assert_eq!(
            log_change(&snapshot(None, &["hi"]), &snapshot(Some("a"), &["hi", "hello"])),
            LogChange::Append(1)
        );
    }

    #[test]
    fn markdown_reads_as_its_words() {
        assert_eq!(
            plain("See [the docs](https://example.com/docs) and the **bold** part."),
            "See the docs and the bold part."
        );
        assert_eq!(
            plain("## Steps\nRun `cargo test`, then ![a chart](c.png)."),
            "Steps\nRun cargo test, then a chart."
        );
        // Not Markdown: left as written.
        assert_eq!(
            plain("snake_case, [no link], #hashtag, 2 * 3"),
            "snake_case, [no link], #hashtag, 2 * 3"
        );
    }

    #[test]
    fn another_chat_starts_the_log_again() {
        let before = snapshot(Some("a"), &["hi"]);
        assert_eq!(
            log_change(&before, &snapshot(Some("b"), &["hi", "more"])),
            LogChange::Replace
        );
        assert_eq!(
            log_change(&before, &snapshot(Some("a"), &["changed"])),
            LogChange::Replace
        );
        assert_eq!(log_change(&before, &snapshot(Some("a"), &[])), LogChange::Replace);
    }
}
