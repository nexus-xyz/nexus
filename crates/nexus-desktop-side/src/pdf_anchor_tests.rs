use super::*;

const PAGE_1: &str = "chapter five loss functions we now apply the recipe to a model that returns one real number";
const PAGE_2: &str = "the network therefore predicts the mean of a normal distribution over the target not the target \
                      itself writing out the likelihood of the training set and taking the negative logarithm every \
                      term that does not depend on the parameters drops away";
const PAGE_3: &str = "this is the least squares loss from chapter two it follows from the assumptions";

fn doc(pages: &[&str]) -> DocText {
    DocText::new(pages.iter().map(|page| Some(*page)))
}

/// The anchor of the first `words` on page `page` (from 1) of `doc`, found by text.
fn anchor_of(doc: &DocText, page: usize, words: &str) -> TextAnchor {
    let start = doc.page(page).find(words).expect("the words are on the page");
    doc.anchor((page, start), (page, start + words.len()))
        .expect("an anchor")
}

fn text_of(doc: &DocText, located: &Located) -> String {
    doc.pages_of(located)
        .into_iter()
        .map(|(page, range)| doc.page(page)[range].to_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_passage_keeps_its_words_their_context_and_where_it_starts() {
    let book = doc(&[PAGE_1, PAGE_2, PAGE_3]);
    let anchor = anchor_of(&book, 2, "predicts the mean of a normal distribution");
    assert_eq!(anchor.quote.exact, "predicts the mean of a normal distribution");
    assert_eq!(
        anchor.quote.prefix, "al number the network therefore ",
        "the context runs over the page break"
    );
    assert_eq!(anchor.quote.prefix.len(), CONTEXT);
    assert_eq!(anchor.quote.suffix, " over the target not the target ");
    assert_eq!(anchor.quote.suffix.len(), CONTEXT);
    assert_eq!(anchor.position, TextPosition { page: 2, start: 22 });
    let at_start = anchor_of(&book, 1, "chapter five");
    assert_eq!(at_start.quote.prefix, "", "nothing before the document's first word");
}

#[test]
fn a_passage_is_found_where_it_was_on_reopening() {
    let book = doc(&[PAGE_1, PAGE_2, PAGE_3]);
    let anchor = anchor_of(&book, 2, "taking the negative logarithm");
    let again = doc(&[PAGE_1, PAGE_2, PAGE_3]);
    let located = locate(&anchor, &again).expect("found");
    assert_eq!(located.found, Found::Position);
    assert_eq!(located.start.0, 2);
    assert_eq!(text_of(&again, &located), "taking the negative logarithm");
}

#[test]
fn a_passage_whose_page_moved_is_found_by_its_quote() {
    let book = doc(&[PAGE_1, PAGE_2, PAGE_3]);
    let anchor = anchor_of(&book, 2, "the mean of a normal distribution");
    // The same text typeset again: a new first page, and the lines broken elsewhere.
    let (head, tail) = PAGE_2.split_at(PAGE_2.find("over the target").unwrap());
    let reset = doc(&["a preface", PAGE_1, head, tail, PAGE_3]);
    let located = locate(&anchor, &reset).expect("found");
    assert_eq!(located.found, Found::Quote);
    assert_eq!(located.start.0, 3);
    assert_eq!(text_of(&reset, &located), "the mean of a normal distribution");
}

#[test]
fn of_two_places_with_the_same_words_the_one_with_the_same_words_around_is_found() {
    let first = "the target is drawn from the data";
    let second = "the network predicts the target itself here";
    let book = doc(&[first, second]);
    let anchor = anchor_of(&book, 2, "the target");
    // A new page before both moves every position: only the context tells them apart.
    let moved = doc(&["front matter", first, second]);
    let located = locate(&anchor, &moved).expect("found");
    assert_eq!(located.found, Found::Quote);
    assert_eq!(located.start.0, 3, "the second page's, as marked");
}

#[test]
fn a_passage_with_a_word_changed_in_a_new_version_is_found_nearby() {
    let book = doc(&[PAGE_1, PAGE_2, PAGE_3]);
    let anchor = anchor_of(
        &book,
        2,
        "writing out the likelihood of the training set and taking the negative logarithm",
    );
    let corrected = PAGE_2.replace("training set", "training data");
    let v2 = doc(&[PAGE_1, &corrected, PAGE_3]);
    let located = locate(&anchor, &v2).expect("found");
    assert!(
        matches!(located.found, Found::Near { errors } if errors <= 4),
        "{located:?}"
    );
    assert_eq!(
        text_of(&v2, &located),
        "writing out the likelihood of the training data and taking the negative logarithm"
    );
}

#[test]
fn a_passage_changed_all_over_is_found_in_the_text_around_where_it_was() {
    let book = doc(&[PAGE_1, PAGE_2, PAGE_3]);
    let words = "predicts the mean of a normal distribution";
    let anchor = anchor_of(&book, 2, words);
    // A letter changed in every sixth: no piece of the quote is left whole to seed from.
    let changed: String = words
        .chars()
        .enumerate()
        .map(|(n, c)| if n % 6 == 2 { 'x' } else { c })
        .collect();
    let v2 = doc(&[PAGE_1, &PAGE_2.replace(words, &changed), PAGE_3]);
    let located = locate(&anchor, &v2).expect("found");
    assert_eq!(located.found, Found::Near { errors: 7 });
    assert_eq!(text_of(&v2, &located), changed);
}

#[test]
fn a_passage_whose_words_are_gone_is_an_orphan() {
    let book = doc(&[PAGE_1, PAGE_2, PAGE_3]);
    let anchor = anchor_of(&book, 2, "predicts the mean of a normal distribution");
    let rewritten = doc(&[
        PAGE_1,
        "an entirely different page about convolutional layers and pooling",
        PAGE_3,
    ]);
    assert_eq!(locate(&anchor, &rewritten), None);
    assert_eq!(locate(&anchor, &DocText::new([None, None])), None, "a scan has no text");
    assert!(!DocText::new([None, Some("  ")]).has_text());
}

#[test]
fn a_short_passage_is_only_found_exactly() {
    let book = doc(&[PAGE_1, PAGE_2, PAGE_3]);
    let anchor = anchor_of(&book, 3, "squares");
    let changed = doc(&[PAGE_1, PAGE_2, "this is the least square loss"]);
    assert_eq!(
        locate(&anchor, &changed),
        None,
        "a near match of a few letters is usually another word"
    );
}

#[test]
fn a_long_passage_is_found_by_its_head_and_tail_after_an_edit_in_its_middle() {
    let long = format!("{PAGE_2} {PAGE_2} {PAGE_2}");
    let book = doc(&[PAGE_1, &long, PAGE_3]);
    let start = 10;
    let end = long.len() - 10;
    let anchor = book.anchor((2, start), (2, end)).unwrap();
    assert!(anchor.quote.exact.len() > LONG);
    let edited = long.replacen("normal distribution", "gaussian distribution", 2);
    let v2 = doc(&["new first page", PAGE_1, &edited, PAGE_3]);
    let located = locate(&anchor, &v2).expect("found");
    assert!(matches!(located.found, Found::Near { .. }), "{located:?}");
    assert_eq!(located.start, (3, start));
    assert_eq!(located.end, (3, edited.len() - 10));
}

#[test]
fn a_passage_across_a_page_break_covers_the_end_of_one_page_and_the_start_of_the_next() {
    let book = doc(&[PAGE_1, PAGE_2, PAGE_3]);
    let start = PAGE_1.find("one real number").unwrap();
    let anchor = book.anchor((1, start), (2, "the network".len())).unwrap();
    assert_eq!(anchor.quote.exact, "one real number the network");
    let located = locate(&anchor, &book).unwrap();
    assert_eq!(
        book.pages_of(&located),
        [(1, start..PAGE_1.len()), (2, 0.."the network".len())]
    );
    let ending = book.anchor((1, start), (1, PAGE_1.len())).unwrap();
    let located = locate(&ending, &book).unwrap();
    assert_eq!(located.end, (1, PAGE_1.len()), "a passage that ends a page ends on it");
    assert_eq!(book.pages_of(&located), [(1, start..PAGE_1.len())]);
}

#[test]
fn an_anchor_outside_the_text_or_empty_is_none() {
    let book = doc(&[PAGE_1]);
    assert_eq!(book.anchor((1, 4), (1, 4)), None);
    assert_eq!(book.anchor((2, 0), (2, 3)), None);
    assert_eq!(book.anchor((1, 0), (1, PAGE_1.len() + 1)), None);
}

#[test]
fn a_near_match_never_changes_more_than_a_quarter_of_the_quote() {
    assert_eq!(most_errors(11), 0);
    assert_eq!(most_errors(40), 10);
    assert_eq!(semi_global(b"normal", b"a nornal one", 1), Some((2, 8, 1)));
    assert_eq!(semi_global(b"normal", b"a xyzzal one", 1), None);
    assert!((similarity(b"abcd", b"abcd") - 1.).abs() < f64::EPSILON);
    assert_eq!(levenshtein(b"kitten", b"sitting"), 3);
}

fn broken_book(first: bool) -> DocText {
    DocText::joined([
        Leaf {
            text: Some("the model learns to gener-"),
            lead: Lead::Unknown,
        },
        Leaf {
            text: Some("alize from the data it sees"),
            lead: Lead::Word("alize", first),
        },
    ])
}

#[test]
fn a_passage_to_the_end_of_a_page_whose_broken_word_was_joined_still_anchors_and_finds_itself() {
    for first in [true, false] {
        let doc = broken_book(first);
        let end = "the model learns to gener-".len();
        let anchor = doc
            .anchor((1, 4), (1, end))
            .expect("a passage to the page's end anchors");
        let located = locate(&anchor, &doc).expect("it finds itself");
        assert!(matches!(located.found, Found::Position), "{:?}", located.found);
        assert_eq!(
            doc.pages_of(&located),
            vec![(1, 4..end)],
            "the page's own text, hyphen included"
        );
        if first {
            assert_eq!(anchor.quote.exact, "model learns to gener");
        } else {
            assert_eq!(anchor.quote.exact, "model learns to generalize");
        }
    }
}

#[test]
fn a_passage_saved_before_broken_words_were_joined_is_found_where_it_was() {
    let old = DocText::new([Some("the model learns to gener-"), Some("alize from the data it sees")]);
    let start = "the model ".len();
    let across = old.anchor((1, start), (2, "alize from".len())).expect("an old anchor");
    assert_eq!(across.quote.exact, "learns to gener- alize from");
    let ending = old
        .anchor((1, start), (1, "the model learns to gener-".len()))
        .expect("an old anchor");
    for first in [true, false] {
        let doc = broken_book(first);
        // Where the word was made whole on its own page, the later page still opens with the rest of it: a passage
        // across the break reads differently now and is found near.
        let exactly: &[&TextAnchor] = if first { &[&across, &ending] } else { &[&ending] };
        for anchor in exactly {
            let located = locate(anchor, &doc).expect("still found");
            assert!(
                matches!(located.found, Found::Position),
                "{:?} for {:?}",
                located.found,
                anchor.quote.exact
            );
            assert_eq!(located.start, (1, start));
        }
        assert_eq!(locate(&across, &doc).expect("still found").start, (1, start));
    }
}
