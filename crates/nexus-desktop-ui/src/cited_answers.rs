//! Answers whose page citations were checked against a PDF (`nexus-desktop-side`'s `file_view/pdf_quotes.rs`), for the
//! views that draw an answer to ask. The stored answer is never rewritten: a view draws `show(text)` instead of `text`,
//! which is the answer with its citations as links once the check has made them, else the answer itself.
//!
//! A click on one of those links (`nexus-pdf://`) is not the OS's to open: it goes to the handler the window installs
//! ([`install`]), which shows the quote in the PDF.

use gpui_kit::{App, Global, SharedString, Window, WindowId};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// What a link to a quote in a PDF runs, given the link.
pub type Follow = Arc<dyn Fn(&str, &mut Window, &mut App) + Send + Sync>;
/// What starts the check of an answer: the text of the message that named the PDF (its path is in it), and the answer.
pub type Check = Arc<dyn Fn(Option<String>, String, &mut Window, &mut App) + Send + Sync>;

/// The most answers kept checked.
const KEPT: usize = 200;

#[derive(Default)]
struct State {
    /// Each checked answer and how it is drawn.
    drawn: HashMap<String, String>,
    /// Answers asked to check, so each is asked once.
    asked: HashSet<String>,
    /// Each window's handlers: a link or an answer in one window is never handled by another.
    windows: HashMap<WindowId, (Follow, Check)>,
}

#[derive(Default)]
struct Cited(State);

impl Global for Cited {}

/// Install `window`'s handlers: what follows a quote link, and what checks an answer.
pub fn install(window: WindowId, follow: Follow, check: Check, cx: &mut App) {
    cx.default_global::<Cited>().0.windows.insert(window, (follow, check));
}

/// Whether `href` is a link to a quote in a PDF.
pub fn is_quote_link(href: &str) -> bool {
    href.get(.."nexus-pdf://".len())
        .is_some_and(|start| start.eq_ignore_ascii_case("nexus-pdf://"))
}

/// Whether the app made `href` from a checked citation: it is in a checked answer as drawn, and not in the answer's own
/// words. A quote link the model wrote itself is never followed, so an answer cannot open a file nobody asked about.
fn issued(state: &State, href: &str) -> bool {
    state
        .drawn
        .iter()
        .any(|(text, drawn)| drawn.contains(href) && !text.contains(href))
}

/// Follow `href` if it is a link to a quote in a PDF, and say whether it was.
pub fn follow(href: &SharedString, window: &mut Window, cx: &mut App) -> bool {
    if !is_quote_link(href) {
        return false;
    }
    let follow = cx
        .try_global::<Cited>()
        .filter(|cited| issued(&cited.0, href))
        .and_then(|cited| cited.0.windows.get(&window.window_handle().window_id()))
        .map(|(follow, _)| follow.clone());
    if let Some(follow) = follow {
        follow(href, window, cx);
    }
    true
}

/// `text` as it is drawn: with its citations as links when they were checked.
pub fn show<'a>(text: &'a str, cx: &App) -> Cow<'a, str> {
    match cx.try_global::<Cited>().and_then(|cited| cited.0.drawn.get(text)) {
        Some(drawn) => Cow::Owned(drawn.clone()),
        None => Cow::Borrowed(text),
    }
}

/// The answer `text`, finished, wants its citations checked: once, and only when it has any (`[p.N: "…"]`). `named` is
/// the text of the message that named its PDF, when the answer's chat has one.
pub fn want(named: Option<String>, text: &str, window: &mut Window, cx: &mut App) {
    if !text.contains("[p.") && !text.contains("[pp.") && !text.contains("[P.") {
        return;
    }
    let id = window.window_handle().window_id();
    let state = &mut cx.default_global::<Cited>().0;
    let Some((_, check)) = state.windows.get(&id).cloned() else {
        return;
    };
    if state.asked.len() >= KEPT * 4 {
        state.asked.clear();
    }
    if state.drawn.contains_key(text) || !state.asked.insert(text.to_string()) {
        return;
    }
    check(named, text.to_string(), window, cx);
}

/// `text` has been checked: draw it as `drawn`. Answers whose text is a link-bearing copy of it are redrawn by the view
/// that asked.
pub fn set(text: &str, drawn: String, cx: &mut App) {
    let state = &mut cx.default_global::<Cited>().0;
    if state.drawn.len() >= KEPT {
        // Answers dropped here are asked again when they are next drawn.
        state.drawn.clear();
        state.asked.clear();
    }
    state.drawn.insert(text.to_string(), drawn);
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use gpui_kit::TestAppContext;

    #[test]
    fn only_quote_links_are_ours() {
        assert!(is_quote_link("nexus-pdf://open?path=%2Fa.pdf&page=3"));
        assert!(is_quote_link("NEXUS-PDF://open?path=%2Fa.pdf&page=3"));
        assert!(!is_quote_link("https://example.com"));
        assert!(!is_quote_link("nexus://open"));
        assert!(!is_quote_link(""));
    }

    #[gpui_kit::test]
    fn a_checked_answer_draws_with_its_links_and_the_text_asked_for_stays_the_answer(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let answer = "It says [p.3: \"exact words here\"].";
            assert_eq!(show(answer, cx), answer);
            set(answer, "It says [link](nexus-pdf://open?path=a&page=3).".into(), cx);
            assert_eq!(show(answer, cx), "It says [link](nexus-pdf://open?path=a&page=3).");
            assert_eq!(answer, "It says [p.3: \"exact words here\"].");
        });
    }

    #[gpui_kit::test]
    fn an_answer_with_no_citation_is_never_checked_and_one_with_citations_is_asked_once(cx: &mut TestAppContext) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        struct Host;
        impl gpui_kit::Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl gpui_kit::IntoElement {
                gpui_kit::div()
            }
        }
        let asked = Arc::new(AtomicUsize::new(0));
        let (_, cx) = cx.add_window_view(|_, _| Host);
        cx.update(|window, cx| {
            let counter = asked.clone();
            install(
                window.window_handle().window_id(),
                Arc::new(|_, _, _| {}),
                Arc::new(move |_, _, _, _| {
                    counter.fetch_add(1, Ordering::Relaxed);
                }),
                cx,
            );
            want(None, "nothing to cite", window, cx);
            want(None, "see [p.4: \"some exact words\"]", window, cx);
            want(None, "see [p.4: \"some exact words\"]", window, cx);
        });
        assert_eq!(asked.load(Ordering::Relaxed), 1);
    }

    #[gpui_kit::test]
    fn only_a_link_the_app_made_from_a_checked_citation_is_followed(cx: &mut TestAppContext) {
        use std::sync::Mutex;
        struct Host;
        impl gpui_kit::Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl gpui_kit::IntoElement {
                gpui_kit::div()
            }
        }
        let followed = Arc::new(Mutex::new(Vec::<String>::new()));
        let (_, cx) = cx.add_window_view(|_, _| Host);
        cx.update(|window, cx| {
            let seen = followed.clone();
            install(
                window.window_handle().window_id(),
                Arc::new(move |href, _, _| seen.lock().unwrap().push(href.to_string())),
                Arc::new(|_, _, _, _| {}),
                cx,
            );
            let ours = "nexus-pdf://open?path=%2Fbook.pdf&page=3&quote=exact";
            let theirs = "nexus-pdf://open?path=%2Fother.pdf&page=1";
            let answer = format!("It says [p.3: \"exact\"]. Also [see]({theirs}).");
            set(&answer, format!("It says [p.3]({ours}). Also [see]({theirs})."), cx);
            assert!(follow(&SharedString::from(ours), window, cx));
            assert!(
                follow(&SharedString::from(theirs), window, cx),
                "still ours to handle, never the OS's"
            );
        });
        assert_eq!(
            *followed.lock().unwrap(),
            vec!["nexus-pdf://open?path=%2Fbook.pdf&page=3&quote=exact".to_string()]
        );
    }
}
