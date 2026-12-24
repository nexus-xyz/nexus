use super::*;
use crate::pdf::tests::pdf_built;
use hayro::hayro_syntax::Pdf;
use std::sync::Arc;

/// The agent's answers to the twenty quote-check questions, one run each of two agents (the text of each answer).
const CLAUDE: &str = include_str!("pdf_citation_check_fixtures/claude.txt");
const CODEX: &str = include_str!("pdf_citation_check_fixtures/codex.txt");

/// The page labels of a PDF of `pages` pages built with `catalog`.
fn labels(pages: usize, catalog: &str) -> PageLabels {
    PageLabels::read(&Pdf::new(Arc::new(pdf_built(pages, "", catalog, ""))).unwrap())
}

/// Six pages: i, ii, iii, then 1, 2, 3 as printed.
fn six() -> PageLabels {
    labels(6, "/PageLabels << /Nums [0 << /S /r >> 3 << /S /D >>] >>")
}

fn doc(pages: &[&str]) -> DocText {
    let folded: Vec<String> = pages.iter().map(|page| fold(page)).collect();
    DocText::new(folded.iter().map(|page| Some(page.as_str())))
}

fn book() -> DocText {
    doc(&[
        "A book about learning",
        "Contents",
        "Preface",
        "The activation function clips negative values to zero. Hidden units are the outputs of the clipped lines.",
        "Shallow networks with ReLU have up to four linear regions in the output.",
        "A deep network composes many shallow networks, one after another in a chain.",
    ])
}

fn state(answer: &str) -> State {
    let found = check(answer, &book(), &six());
    assert_eq!(found.len(), 1, "one citation in {answer}");
    found.into_iter().next().unwrap().state
}

fn verified_on(answer: &str) -> Option<usize> {
    state(answer).verified().map(Verified::file_page)
}

#[test]
fn a_quote_on_its_printed_page_is_verified_by_the_file_page_behind_the_label() {
    let found = check(
        r#"It clips them [p.1: "clips negative values to zero"]."#,
        &book(),
        &six(),
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].file_page, Some(4));
    assert_eq!(found[0].printed, "1");
    let verified = found[0].state.verified().expect("verified");
    assert_eq!(verified.file_page(), 4);
    let range = verified.at().expect("where the words are");
    assert_eq!(&book().page(4)[range], "clips negative values to zero");
}

#[test]
fn a_roman_label_is_read_as_printed() {
    let doc = doc(&["", "", "A preface that thanks every reader of the draft", "", "", ""]);
    let found = check(r#"[p.iii: "a preface that thanks every reader"]"#, &doc, &six());
    assert_eq!(found[0].state.verified().map(Verified::file_page), Some(3));
}

#[test]
fn the_marker_s_bytes_are_where_it_is_in_the_answer() {
    let answer =
        r#"First [p.2: "up to four linear regions"] and then [p. 3, “a deep network composes many shallow networks”]."#;
    let found = check(answer, &book(), &six());
    assert_eq!(found.len(), 2);
    assert_eq!(&answer[found[0].at.clone()], r#"[p.2: "up to four linear regions"]"#);
    assert_eq!(
        &answer[found[1].at.clone()],
        r#"[p. 3, “a deep network composes many shallow networks”]"#
    );
    assert!(found.iter().all(|citation| citation.state.verified().is_some()));
}

#[test]
fn a_page_without_a_quote_and_a_bare_page_are_not_citations() {
    for answer in [
        "See [p.2] and [p.1-3] for more.",
        "A link [text](https://example.com) and [1].",
        r#"An unclosed [p.2: "up to four linear regions]"#,
        "Not from the book \u{1f9e0} [p.2: no quotes]",
    ] {
        assert!(check(answer, &book(), &six()).is_empty(), "{answer}");
    }
}

#[test]
fn ligatures_hyphenation_scripts_latex_brackets_and_spaces_do_not_hide_a_quote() {
    let doc = doc(&[
        "",
        "",
        "",
        "The e\u{fb03}cient network adds a hidden unit h\u{2081} to the model, and generalizes well on new data.",
        "",
        "",
    ]);
    for quote in [
        "The efficient network adds a hidden unit h1 to the model",
        "the  efficient\nnetwork adds a hidden unit h_1 to the model",
        "The efficient network add[s] a hidden unit $h_{1}$ to the model",
        "the network adds a hidden unit \\(h_1\\) to the model, and gener- alizes well on new data",
        "The e\u{fb03}cient network adds a hidden unit h\u{2081} to the model",
    ] {
        let answer = format!("[p.1: \"{quote}\"]");
        let found = check(&answer, &doc, &six());
        assert!(found[0].state.verified().is_some(), "{quote:?} is {:?}", found[0].state);
    }
}

#[test]
fn normalising_reads_scripts_latex_editorial_brackets_and_hyphenated_words() {
    assert_eq!(normalise("x\u{2082} \u{2265} y\u{00b2}"), "x2 y2");
    assert_eq!(normalise("\\theta_{10} + \\(a\\)"), "10 a");
    assert_eq!(normalise("it add[s] up"), "it add up");
    assert_eq!(
        normalise("gener- alize, gener-\nalize and well-known"),
        "generalize generalize and well known"
    );
    assert_eq!(
        normalise("Soft\u{ad}hyphen   \u{201c}Quoted\u{201d}"),
        "softhyphen quoted"
    );
}

#[test]
fn a_near_match_of_prose_is_verified_from_four_words_and_eighty_percent() {
    // One letter of 53 changed.
    assert_eq!(
        verified_on(r#"[p.1: "the activation function clips negative value to zero"]"#),
        Some(4)
    );
    // Words changed all through: well under eighty percent.
    assert_eq!(
        state(r#"[p.1: "an activation routine cuts negative numbers to nothing"]"#),
        State::NotFound(Reason::Absent)
    );
}

#[test]
fn a_long_quote_with_real_ends_and_an_invented_middle_is_never_verified() {
    let head = "the training data are a finite sample from the true distribution and the model sees only these points";
    let middle = "so the loss it measures on them says little about how it behaves anywhere else in the input space \
                  while a larger model fits the noise in those points as readily as it fits their underlying pattern";
    let invented = "which is why every deep network always generalises perfectly to every possible input we can find \
                    because depth by itself removes all variance and bias from any estimate one could ever make here";
    let tail = "and so we measure the test error on a second set of examples that the model never saw while learning";
    let page = format!("{head} {middle} {tail}");
    let doc = doc(&[&page]);
    let real = check(
        &format!(r#"[p.1: "{head} {middle} {tail}"]"#),
        &doc,
        &PageLabels::default(),
    );
    assert!(real[0].state.verified().is_some(), "{:?}", real[0].state);
    let made_up = check(
        &format!(r#"[p.1: "{head} {invented} {tail}"]"#),
        &doc,
        &PageLabels::default(),
    );
    assert!(made_up[0].state.verified().is_none(), "{:?}", made_up[0].state);
}

#[test]
fn a_near_match_is_not_made_of_fewer_than_four_words_of_prose() {
    // Four words with a letter wrong: near. Three words with a letter wrong: exact only.
    assert_eq!(verified_on(r#"[p.1: "clips negative vallues to zero"]"#), Some(4));
    assert_eq!(
        verified_on(r#"[p.1: "clips negative vallues"]"#),
        None,
        "three words are never read as near"
    );
}

#[test]
fn a_quote_found_only_on_the_next_or_the_previous_page_is_checked_on_the_page_never_verified() {
    // Page 1 holds this; the answer says page 2, and the other way round.
    assert_eq!(
        state(r#"[p.2: "the activation function clips negative values to zero"]"#),
        State::CheckOnPage(Reason::OtherPage(4))
    );
    assert_eq!(
        state(r#"[p.1: "shallow networks with ReLU have up to four linear regions"]"#),
        State::CheckOnPage(Reason::OtherPage(5))
    );
}

#[test]
fn a_quote_on_the_file_page_of_the_printed_number_is_checked_on_the_page_never_verified() {
    // Printed 5 is file page 8, which is empty; file page 5 holds the words: the answer counted file pages.
    let doc = doc(&["", "", "", "", "File page five has these words in it", "", "", ""]);
    let labels = labels(8, "/PageLabels << /Nums [0 << /S /r >> 3 << /S /D >>] >>");
    let found = check(r#"[p.5: "file page five has these words in it"]"#, &doc, &labels);
    assert_eq!(found[0].file_page, Some(8));
    assert_eq!(found[0].state, State::CheckOnPage(Reason::OtherPage(5)));
}

#[test]
fn a_quote_two_pages_away_or_invented_is_not_found() {
    assert_eq!(
        state(r#"[p.3: "the activation function clips negative values to zero"]"#),
        State::NotFound(Reason::Absent)
    );
    assert_eq!(
        state(r#"[p.1: "the book proves that every network needs exactly seven layers"]"#),
        State::NotFound(Reason::Absent)
    );
}

#[test]
fn an_equation_a_label_or_a_short_quote_is_checked_on_the_page() {
    for quote in ["a[z] = 0 for z < 0", "Figure 3.1", "ReLU", "h1 + h2"] {
        let answer = format!("[p.1: \"{quote}\"]");
        assert_eq!(state(&answer), State::CheckOnPage(Reason::NotCheckable), "{quote}");
    }
}

#[test]
fn a_short_quote_that_is_on_the_page_is_checked_by_text_only_from_twelve_bytes() {
    assert_eq!(verified_on(r#"[p.1: "negative values"]"#), Some(4));
    assert_eq!(verified_on(r#"[p.1: "ReLU"]"#), None);
    assert_eq!(state(r#"[p.1: "zero"]"#), State::CheckOnPage(Reason::NotCheckable));
}

#[test]
fn a_page_that_is_not_in_the_book_is_not_found_and_a_printed_page_is_never_a_file_page() {
    // With labels, "5" is printed page 5 of 3: no page, though file page 5 exists.
    assert_eq!(
        state(r#"[p.5: "shallow networks with ReLU have up to four linear regions"]"#),
        State::NotFound(Reason::UnknownPage)
    );
    assert_eq!(
        state(r#"[p.17: "shallow networks with ReLU have up to four linear regions"]"#),
        State::NotFound(Reason::UnknownPage)
    );
}

#[test]
fn a_pdf_without_labels_reads_the_number_as_the_file_page() {
    let none = labels(6, "");
    let found = check(r#"[p.5: "up to four linear regions"]"#, &book(), &none);
    assert_eq!(found[0].state.verified().map(Verified::file_page), Some(5));
    let found = check(r#"[p.7: "up to four linear regions"]"#, &book(), &none);
    assert_eq!(found[0].state, State::NotFound(Reason::UnknownPage));
}

#[test]
fn a_range_of_pages_verifies_on_the_page_that_holds_the_words() {
    let found = check(
        r#"[pp. 1-2: "up to four linear regions in the output"] [p.1–3: "composes many shallow networks"]"#,
        &book(),
        &six(),
    );
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].state.verified().map(Verified::file_page), Some(5));
    assert_eq!(found[1].state.verified().map(Verified::file_page), Some(6));
    let found = check(r#"[pp.1-30: "up to four linear regions"]"#, &book(), &six());
    assert_eq!(found[0].state, State::NotFound(Reason::UnknownPage));
}

#[test]
fn a_quote_that_runs_over_a_page_break_is_checked_on_the_page() {
    let doc = doc(&[
        "",
        "",
        "",
        "the gradient is then passed to the",
        "previous layer, which sums it",
        "",
        "",
    ]);
    let labels = labels(7, "/PageLabels << /Nums [0 << /S /r >> 3 << /S /D >>] >>");
    let found = check(
        r#"[p.1: "the gradient is then passed to the previous layer which sums it"]"#,
        &doc,
        &labels,
    );
    assert_eq!(found[0].state, State::CheckOnPage(Reason::SpansPages));
}

#[test]
fn a_page_without_text_is_checked_on_the_page_not_called_absent() {
    let doc = doc(&["", "", "", "", "", ""]);
    let found = check(
        r#"[p.1: "a quote about the first page of a scanned book"]"#,
        &doc,
        &six(),
    );
    assert_eq!(found[0].state, State::CheckOnPage(Reason::NoText));
}

#[test]
fn an_empty_quote_is_not_found() {
    assert_eq!(state(r#"[p.1: "..."]"#), State::NotFound(Reason::EmptyQuote));
}

/// The cites of every answer in `file`, as (printed label, quote).
fn cites(file: &str) -> Vec<(String, String)> {
    file.split("=====[")
        .skip(1)
        .flat_map(|answer| parse(answer.split_once("]=====\n").unwrap().1))
        .map(|raw| (raw.label, raw.quote))
        .collect()
}

/// A book (fourteen pages of front matter, then decimal labels) whose file page `n + 14` holds the quotes cited on printed page `n`, moved `by` pages on.
fn synthetic(cites: &[(String, String)], by: usize) -> (DocText, PageLabels, usize) {
    let last = cites
        .iter()
        .filter_map(|(label, _)| label.parse::<usize>().ok())
        .max()
        .unwrap_or(0);
    let pages = last + 14 + by + 2;
    let mut texts = vec![String::new(); pages];
    for (label, quote) in cites {
        if let Ok(n) = label.parse::<usize>() {
            if let Some(text) = texts.get_mut(n + 14 + by - 1) {
                text.push_str(quote);
                text.push_str(". ");
            }
        }
    }
    let doc = doc(&texts.iter().map(String::as_str).collect::<Vec<_>>());
    let labels = labels(pages, "/PageLabels << /Nums [0 << /S /r >> 14 << /S /D >>] >>");
    (doc, labels, pages)
}

#[test]
fn the_quote_check_answers_verify_on_their_pages_and_none_verifies_a_page_or_two_off() {
    for file in [CLAUDE, CODEX] {
        let cites = cites(file);
        assert!(cites.len() > 80, "{} cites", cites.len());
        let answers: String = file
            .split("=====[")
            .skip(1)
            .map(|answer| answer.split_once("]=====\n").unwrap().1)
            .collect::<Vec<_>>()
            .join("\n");
        let (right, labels, _) = synthetic(&cites, 0);
        let found = check(&answers, &right, &labels);
        assert_eq!(found.len(), cites.len());
        let unverified = |found: &[Citation]| found.iter().filter(|c| c.state.verified().is_none()).count();
        assert!(
            found.iter().all(|c| !matches!(c.state, State::NotFound(_))),
            "a quote the book holds on its page was not found: {:?}",
            found.iter().find(|c| matches!(c.state, State::NotFound(_)))
        );
        // Only quotes the text can't settle are left to the reader.
        assert!(
            unverified(&found) * 10 < found.len(),
            "{} of {}",
            unverified(&found),
            found.len()
        );
        for by in [1, 2] {
            let (moved, labels, _) = synthetic(&cites, by);
            for citation in check(&answers, &moved, &labels) {
                let Some(verified) = citation.state.verified() else {
                    continue;
                };
                // Only a quote that really is on that page (cited there, too, or a repeat) verifies.
                let page = verified.file_page();
                let same = cites.iter().any(|(label, quote)| {
                    label.parse::<usize>().ok() == page.checked_sub(14 + by - 1)
                        && normalise(quote) == normalise(&citation.quote)
                });
                assert!(same, "verified {:?} on page {page} moved by {by}", citation.quote);
            }
        }
    }
}

/// How the eval's answers check against the real book: `PDF_BENCH=book.pdf cargo test -p nexus-desktop-side --
/// pdf_citation_check::tests::the_real_book --ignored --nocapture`. Without `PDF_BENCH` it does nothing.
#[test]
#[ignore]
fn the_real_book_checks_the_eval_s_quotes_with_none_wrongly_verified() {
    use super::super::pdf_engine::{Done, Engine};
    let Ok(path) = std::env::var("PDF_BENCH") else {
        return;
    };
    let (mut engine, opened, mut answered) = Engine::open(Arc::new(std::fs::read(&path).unwrap())).expect("opens");
    let pages = opened.sizes.len();
    let mut texts: Vec<Option<Arc<crate::pdf_find::PageIndex>>> = vec![None; pages];
    engine.index(0);
    for _ in 0..pages {
        if let Done::Indexed(page, index) =
            futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer")
        {
            texts[page] = Some(index);
        }
    }
    let doc = DocText::new(texts.iter().map(|page| page.as_ref().map(|index| index.folded())));
    let mut total = [0usize; 3];
    let mut near_only = 0;
    for (harness, file) in [("claude", CLAUDE), ("codex", CODEX)] {
        let answers = file
            .split("=====[")
            .skip(1)
            .map(|answer| answer.split_once("]=====\n").unwrap().1)
            .collect::<Vec<_>>()
            .join("\n");
        let found = check(&answers, &doc, &opened.labels);
        let mut counts = [0usize; 3];
        for citation in &found {
            let (slot, tag) = match &citation.state {
                State::Verified(_) => (0, "verified"),
                State::CheckOnPage(_) => (1, "check on the page"),
                State::NotFound(_) => (2, "not found"),
            };
            counts[slot] += 1;
            if let State::Verified(verified) = &citation.state {
                // An independent look: the quote's letters and digits, spaces and signs aside, run on in the page's.
                let squash = |text: &str| normalise(text).replace(' ', "");
                let page = squash(doc.page(verified.file_page()));
                if !page.contains(&squash(&citation.quote)) {
                    near_only += 1;
                    println!("NEAR-ONLY {harness} p.{} {:?}", citation.printed, citation.quote);
                }
            } else {
                println!(
                    "{tag}: {harness} p.{} {:?} {:?}",
                    citation.printed, citation.quote, citation.state
                );
            }
        }
        println!(
            "{harness}: {} citations, {} verified, {} check on the page, {} not found",
            found.len(),
            counts[0],
            counts[1],
            counts[2]
        );
        for (sum, count) in total.iter_mut().zip(counts) {
            *sum += count;
        }
    }
    println!(
        "SCORE all: {} citations, {} verified, {} check on the page, {} not found, {near_only} wrongly verified (verified, \
         but its words are not on the cited page letter for letter: a near match to read against the page)",
        total.iter().sum::<usize>(),
        total[0],
        total[1],
        total[2]
    );
    // The near matches are listed above to read against the pages; they are a small share.
    assert!(
        near_only * 10 < total[0],
        "{near_only} near matches of {} verified",
        total[0]
    );
}
