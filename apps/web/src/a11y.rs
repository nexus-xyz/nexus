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
    /// The organization's Usage, where the chat is not on screen.
    pub usage: Option<crate::usage::Usage>,
    /// The address of an empty chat. None while there is nowhere to write.
    pub new_chat: Option<String>,
    pub chats: Vec<Link>,
    /// nexus.inc's pages the window's buttons lead to: Sign in, Sign out, ...
    pub pages: Vec<Link>,
    /// The open chat's id. None: a new chat.
    pub chat: Option<String>,
    pub messages: Vec<Line>,
    /// What the text field is for, when it is not a message to Nexus.
    pub field: Option<&'static str>,
    /// What goes with the message the person writes.
    pub attached: Option<String>,
    pub error: Option<String>,
}

/// A chat in the list, or one of nexus.inc's pages.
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
    /// Who wrote it, in Channels. None: the person, or Nexus.
    pub from: Option<String>,
    /// As stored. An answer's Markdown becomes its words ([`plain`]) when the line joins the copy, not on each frame.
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

    use super::{Line, Link, LogChange, Snapshot, log_change, plain};
    use crate::usage::Usage;

    /// The copy in the page.
    pub struct Mirror {
        document: Document,
        new_chat: Element,
        chats: Element,
        pages: Element,
        heading: Element,
        usage: Element,
        log: Element,
        /// Says what is attached.
        attached: Element,
        alert: Element,
        last: Snapshot,
    }

    impl Mirror {
        /// Calls `open` with the address of a link the person follows. False: the page goes there itself.
        pub fn new(open: impl Fn(String) -> bool + 'static) -> Option<Mirror> {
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
            let nav = element(&document, "nav", &[("aria-label", "Sessions")])?;
            let chats = element(&document, "ul", &[])?;
            let new_chat = element(&document, "a", &[("hidden", "")])?;
            new_chat.set_text_content(Some("New session"));
            nav.append_child(&new_chat).ok()?;
            nav.append_child(&chats).ok()?;
            let account = element(&document, "nav", &[("aria-label", "Account")])?;
            let pages = element(&document, "ul", &[])?;
            account.append_child(&pages).ok()?;
            let main = element(&document, "main", &[])?;
            let heading = element(&document, "h1", &[])?;
            let usage = element(&document, "div", &[])?;
            let log = element(
                &document,
                "div",
                &[("role", "log"), ("aria-live", "polite"), ("aria-label", "Messages")],
            )?;
            let alert = element(&document, "div", &[("role", "alert")])?;
            let attached = element(&document, "div", &[("role", "status")])?;
            for child in [&heading, &usage, &log, &attached, &alert] {
                main.append_child(child).ok()?;
            }
            root.append_child(&nav).ok()?;
            root.append_child(&main).ok()?;
            root.append_child(&account).ok()?;
            document.body()?.append_child(&root).ok()?;
            follow_links(&root, open);
            Some(Mirror {
                document,
                new_chat,
                chats,
                pages,
                heading,
                usage,
                log,
                attached,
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
            if next.usage != self.last.usage {
                self.totals(next.usage.as_ref());
            }
            if next.chats != self.last.chats {
                self.list(&self.chats, &next.chats);
            }
            if next.pages != self.last.pages {
                self.list(&self.pages, &next.pages);
            }
            if next.new_chat != self.last.new_chat {
                match &next.new_chat {
                    Some(href) => {
                        self.new_chat.set_attribute("href", href).ok();
                        self.new_chat.remove_attribute("hidden").ok();
                    }
                    None => {
                        self.new_chat.set_attribute("hidden", "").ok();
                    }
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
            if next.attached != self.last.attached {
                self.attached.set_text_content(next.attached.as_deref());
            }
            if next.error != self.last.error {
                self.alert.set_text_content(next.error.as_deref());
            }
            self.label_composer(next.field);
            self.last = next;
        }

        /// Usage as a list of names and figures. It is marked busy until the figures come.
        fn totals(&self, usage: Option<&Usage>) -> Option<()> {
            self.usage.set_text_content(None);
            let busy = if usage? == &Usage::Loading { "true" } else { "false" };
            let section = element(
                &self.document,
                "section",
                &[("aria-label", "Usage summary"), ("aria-busy", busy)],
            )?;
            self.usage.append_child(&section).ok()?;
            let Usage::Ready(totals) = usage? else {
                return None;
            };
            let month = element(&self.document, "p", &[("aria-label", "Usage month")])?;
            month.set_text_content(Some(&totals.month));
            section.append_child(&month).ok()?;
            let list = element(&self.document, "dl", &[])?;
            section.append_child(&list).ok()?;
            let metrics = totals.metrics.iter().map(|metric| (&*metric.label, &*metric.value));
            for (label, value) in std::iter::once(("Spent", &*totals.spent)).chain(metrics) {
                for (tag, text) in [("dt", label), ("dd", value)] {
                    let node = element(&self.document, tag, &[])?;
                    node.set_text_content(Some(text));
                    list.append_child(&node).ok()?;
                }
            }
            Some(())
        }

        fn list(&self, list: &Element, links: &[Link]) {
            list.set_text_content(None);
            for link in links {
                let current = if link.current { "page" } else { "false" };
                let (Some(item), Some(anchor)) = (
                    element(&self.document, "li", &[]),
                    element(&self.document, "a", &[("href", &link.href), ("aria-current", current)]),
                ) else {
                    continue;
                };
                anchor.set_text_content(Some(&link.title));
                item.append_child(&anchor).ok();
                list.append_child(&item).ok();
            }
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
                    let name = if line.mine { "You" } else { "Nexus" };
                    who.set_text_content(Some(line.from.as_deref().unwrap_or(name)));
                    // Answers are Markdown; a person's own text stays as they typed it.
                    if line.mine {
                        text.set_text_content(Some(&line.text));
                    } else {
                        text.set_text_content(Some(&plain(&line.text)));
                    }
                    article.append_child(&who).ok();
                    article.append_child(&text).ok();
                }
                self.log.append_child(&article).ok();
            }
        }

        /// GPUI types through a hidden text area it creates; name it, so a screen reader says what it is for.
        fn label_composer(&self, name: Option<&str>) {
            let name = name.unwrap_or("Message Nexus");
            if let Ok(Some(area)) = self.document.query_selector("body > textarea")
                && area.get_attribute("aria-label").as_deref() != Some(name)
            {
                area.set_attribute("aria-label", name).ok();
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

    /// A link to a place of the app opens it in place, as a click on its row does: `open` gets its address.
    fn follow_links(nav: &Element, open: impl Fn(String) -> bool + 'static) {
        let listener = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |event: web_sys::MouseEvent| {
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
            if open(href) {
                event.prevent_default();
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
                    from: None,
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
