use super::*;
use crate::pdf_anchor::{DocText, TextPosition, TextQuote};

fn card(text: &str, strokes: Vec<Vec<[f32; 2]>>) -> Card {
    Card {
        text: text.into(),
        ink: Ink { width: 2., strokes },
        ..Card::default()
    }
}

fn passage(page: usize, x: f32, y: f32, exact: &str) -> Passage {
    Passage {
        anchor: TextAnchor {
            quote: TextQuote {
                exact: exact.to_lowercase(),
                prefix: "before ".into(),
                suffix: " after".into(),
            },
            position: TextPosition { page, start: 40 },
        },
        at: PagePoint::new(page, x, y),
        text: exact.into(),
    }
}

fn note(kind: Kind, hue: Hue, card: Option<Card>, at: u64) -> Note {
    Note {
        id: NoteId(format!("note-{at}")),
        hue,
        kind,
        card,
        created: at,
        edited: at + 5,
        lifted: None,
    }
    .normal()
}

/// One note of every kind: a card with words and ink, a lifted card, a highlight, a passage note across a page break
/// with a card and ink, an orphan passage with a card, a desk note with ink, and ink on a page.
fn every_kind() -> Vec<Note> {
    let spot = note(
        Kind::Spot {
            at: PagePoint::new(62, 300.3, 120.7),
        },
        Hue::Apricot,
        Some(card(
            "assumption! Gaussian, fixed σ",
            vec![vec![[4., 30.], [20.25, 31.5], [60., 29.]]],
        )),
        1,
    );
    let mut lifted = note(
        Kind::Spot {
            at: PagePoint::new(62, 40., 500.),
        },
        Hue::Orchid,
        Some(card("check 5.11 sign of log", Vec::new())),
        2,
    );
    lifted.lifted = Some(DeskSpot { x: 24., y: 300.5 });
    let highlight = note(
        Kind::Passage(passage(63, 72., 210., "Squared error is just MLE")),
        Hue::Mint,
        None,
        3,
    );
    let mut with_card = card("This is why MSE falls out of MLE.", vec![vec![[1., 1.], [9., 9.]]]);
    with_card.offset = [380.5, -12.];
    let across = note(
        Kind::Passage(passage(62, 72., 700., "predicts the mean of a normal distribution")),
        Hue::Iris,
        Some(with_card),
        4,
    );
    let mut orphan_card = card("Recheck the derivation", Vec::new());
    orphan_card.offset = [300., 0.];
    let orphan = note(
        Kind::Passage(passage(70, 72., 100., "a passage no longer in this copy")),
        Hue::Ice,
        Some(orphan_card),
        5,
    );
    let desk = note(
        Kind::Desk {
            at: DeskSpot { x: 900., y: 64. },
        },
        Hue::Apricot,
        Some(card(
            "Heavy-tailed noise: still MSE?",
            vec![vec![[10., 10.], [40., 12.]]],
        )),
        6,
    );
    let ink = note(
        Kind::Ink {
            page: 63,
            ink: Ink {
                width: 1.5,
                strokes: vec![
                    vec![[100., 100.], [101.3, 102.9], [140., 98.]],
                    vec![[90., 120.], [95., 125.]],
                ],
            },
        },
        Hue::Iris,
        None,
        7,
    );
    vec![spot, lifted, highlight, across, orphan, desk, ink]
}

/// Where each passage is found now: the highlight on one line of its page, the passage note over a page break, the
/// orphan nowhere.
fn lines(note: &Note) -> Option<Vec<(usize, [f32; 4])>> {
    match &note.kind {
        Kind::Passage(passage) if passage.at.page == 63 => Some(vec![(63, [72., 210., 300.25, 222.])]),
        Kind::Passage(passage) if passage.at.page == 62 => Some(vec![
            (62, [72., 700., 540., 712.]),
            (62, [72., 714., 200., 726.]),
            (63, [72., 60., 310., 72.]),
        ]),
        _ => None,
    }
}

#[test]
fn every_kind_of_note_round_trips_through_pdf_annotations_without_loss() {
    let notes = every_kind();
    let annotations = to_annotations(&notes, lines);
    let (back, skipped) = from_annotations(&annotations);
    assert_eq!(skipped, 0);
    assert_eq!(back, notes);
}

#[test]
fn each_note_maps_to_the_standard_annotation_types_with_its_card_and_ink_grouped_with_it() {
    let notes = every_kind();
    let annotations = to_annotations(&notes, lines);
    let shape: Vec<(&str, usize, &str, Option<&str>)> = annotations
        .iter()
        .map(|a| (a.name.as_str(), a.page, a.subtype.name(), a.in_reply_to.as_deref()))
        .collect();
    assert_eq!(
        shape,
        [
            ("note-1", 62, "FreeText", None),
            ("note-1.ink", 62, "Ink", Some("note-1")),
            ("note-2", 62, "FreeText", None),
            ("note-3", 63, "Highlight", None),
            ("note-4", 62, "Underline", None),
            ("note-4.p63", 63, "Underline", Some("note-4")),
            ("note-4.card", 62, "FreeText", Some("note-4")),
            ("note-4.ink", 62, "Ink", Some("note-4.card")),
            ("note-5", 70, "FreeText", None),
            ("note-6", 1, "Text", None),
            ("note-6.ink", 1, "Ink", Some("note-6")),
            ("note-7", 63, "Ink", None),
        ]
    );
    let named = |name: &str| annotations.iter().find(|a| a.name == name).unwrap();
    // A card's words and box; its ink on the page, at the card's place.
    assert_eq!(
        named("note-1").contents.as_deref(),
        Some("assumption! Gaussian, fixed σ")
    );
    let at = PagePoint::new(62, 300.3, 120.7);
    assert_eq!((at.x * 64., at.y * 64.), (19219., 7725.), "snapped to 1/64");
    let [wide, tall] = CARD_SIZE;
    assert_eq!(named("note-1").rect, [at.x, at.y, at.x + wide, at.y + tall]);
    assert_eq!(named("note-1.ink").ink[0][0], [at.x + 4., at.y + 30.]);
    assert_eq!(
        named("note-1").private,
        Some(Private::default()),
        "a card at rest holds an empty private entry: it marks the note as this reader's own"
    );
    assert_eq!(
        named("note-2").private.as_ref().unwrap().lifted,
        Some(DeskSpot { x: 24., y: 300.5 })
    );
    // A passage: its colour, one box per line, its anchor kept privately; its card where the offset puts it.
    assert_eq!(named("note-3").colour, Some(Hue::Mint.pdf_colour()));
    assert_eq!(named("note-4").quads.len(), 2);
    assert_eq!(named("note-4.p63").quads, [[72., 60., 310., 72.]]);
    assert!(named("note-4").private.as_ref().unwrap().passage.is_some());
    assert_eq!(named("note-4.card").rect[..2], [72. + 380.5, 700. - 12.]);
    // A desk note: its icon on the first page, its ink hidden there.
    assert_eq!(named("note-6").rect, DESK_ICON);
    assert!(named("note-6.ink").hidden && !named("note-6").hidden);
    assert_eq!(named("note-7").width, Some(1.5));
    let highlight_only = to_annotations(&[notes[2].clone()], |_| None);
    assert!(
        highlight_only.is_empty(),
        "a highlight found nowhere has nothing to show"
    );
}

#[test]
fn a_passage_card_follows_its_passage_to_where_it_is_found_now() {
    let notes = every_kind();
    let moved =
        |note: &Note| lines(note).map(|lines| lines.into_iter().map(|(p, b)| (p + 2, b.map(|v| v + 30.))).collect());
    let annotations = to_annotations(&notes[3..4], moved);
    let card = annotations.iter().find(|a| a.name == "note-4.card").unwrap();
    assert_eq!((card.page, card.rect[0], card.rect[1]), (64, 102. + 380.5, 730. - 12.));
    let (back, _) = from_annotations(&annotations);
    assert_eq!(
        back[0].card, notes[3].card,
        "the offset is kept, wherever the passage went"
    );
}

#[test]
fn another_apps_annotations_are_left_out_and_counted() {
    let mut foreign = to_annotations(&every_kind()[2..3], lines);
    foreign[0].private = None;
    foreign[0].name = "someone-elses".into();
    let mut link = foreign[0].clone();
    link.subtype = Subtype::Text;
    let (notes, skipped) = from_annotations(&[foreign[0].clone(), link]);
    assert!(notes.is_empty());
    assert_eq!(skipped, 2);
}

#[test]
fn a_colour_from_another_app_takes_the_nearest_hue() {
    for hue in Hue::ALL {
        assert_eq!(Hue::nearest(hue.pdf_colour()), hue);
    }
    assert_eq!(Hue::nearest([1., 1., 0.]), Hue::Apricot, "a yellow highlight");
    assert_eq!(Hue::nearest([0., 0.8, 1.]), Hue::Ice);
    assert_eq!(Hue::default(), Hue::Apricot);
}

#[test]
fn places_snap_to_a_sixty_fourth_of_a_point_and_a_card_point_gives_its_reading_spot() {
    assert_eq!(snap(1.0 / 3.0), 0.328125);
    assert_eq!(snap(f32::NAN), 0.);
    let at = PagePoint::new(76, 10.01, 396.);
    assert_eq!(at.x, 10.015625);
    assert_eq!(at.spot(792.), Spot { page: 76, down: 0.5 });
    assert_eq!(at.spot(0.), Spot { page: 76, down: 0. });
}

#[test]
fn notes_come_in_page_order_with_the_desk_last_and_a_change_counts() {
    let mut notes = Notes::new(NotesKey("k".into()));
    for note in every_kind().into_iter().rev() {
        notes.add(note).unwrap();
    }
    assert_eq!(notes.revision(), 7);
    let order: Vec<&str> = notes.in_page_order().iter().map(|note| note.id.0.as_str()).collect();
    assert_eq!(
        order,
        ["note-1", "note-2", "note-4", "note-7", "note-3", "note-5", "note-6"]
    );
    let on_62: Vec<&str> = notes.on_page(62).iter().map(|note| note.id.0.as_str()).collect();
    assert_eq!(
        on_62,
        ["note-1", "note-2", "note-4"],
        "the lifted card's outline stays on its page"
    );
    let desk: Vec<&str> = notes.on_desk().iter().map(|note| note.id.0.as_str()).collect();
    assert_eq!(desk, ["note-6", "note-2"]);
    let id = NoteId("note-3".into());
    assert!(notes.recolour(&id, Hue::Orchid));
    assert_eq!(notes.get(&id).unwrap().hue, Hue::Orchid);
    assert!(notes.get(&id).unwrap().edited >= 8, "marked edited");
    assert!(!notes.recolour(&NoteId("none".into()), Hue::Orchid));
    assert!(notes.get(&id).unwrap().is_highlight());
    notes
        .update(&id, |note| note.card = Some(card("words of its own", Vec::new())))
        .unwrap();
    assert!(
        !notes.get(&id).unwrap().is_highlight(),
        "words give a highlight its card"
    );
    let gone = notes.delete(&id).unwrap();
    assert_eq!(gone.id, id);
    assert_eq!(notes.all().len(), 6);
    assert_eq!(notes.revision(), 10);
}

#[test]
fn a_spot_card_always_has_its_card_at_its_spot_and_page_ink_never_has_one() {
    let bare = Note::new(
        Kind::Spot {
            at: PagePoint::new(3, 10., 10.),
        },
        Hue::default(),
        None,
    );
    assert_eq!(bare.card, Some(Card::default()));
    let mut moved = card("x", Vec::new());
    moved.offset = [50., 50.];
    let spot = Note::new(
        Kind::Spot {
            at: PagePoint::new(3, 10., 10.),
        },
        Hue::Ice,
        Some(moved),
    );
    assert_eq!(spot.card.unwrap().offset, [0., 0.]);
    let mut ink = every_kind()[6].clone();
    ink.card = Some(Card::default());
    ink.lifted = Some(DeskSpot { x: 0., y: 0. });
    let ink = ink.normal();
    assert_eq!((ink.card, ink.lifted), (None, None));
}

#[test]
fn a_pdfs_notes_stay_within_their_bounds() {
    let mut notes = Notes::new(NotesKey("k".into()));
    let spot = |n: usize| {
        note(
            Kind::Spot {
                at: PagePoint::new(1 + n % 500, 10., 10.),
            },
            Hue::Mint,
            None,
            n as u64,
        )
    };
    for n in 0..MOST_NOTES {
        notes.add(spot(n)).unwrap();
    }
    assert_eq!(notes.add(spot(MOST_NOTES)), Err(Full));
    assert_eq!(notes.all().len(), MOST_NOTES);
    let mut inked = Notes::new(NotesKey("k".into()));
    let heavy = |n: u64| {
        note(
            Kind::Ink {
                page: 1,
                ink: Ink {
                    width: 1.,
                    strokes: vec![vec![[1., 1.]; MOST_POINTS / 2]],
                },
            },
            Hue::Iris,
            None,
            n,
        )
    };
    inked.add(heavy(1)).unwrap();
    inked.add(heavy(2)).unwrap();
    assert_eq!(
        inked.add(heavy(3)),
        Err(Full),
        "past the ink points every note holds together"
    );
    let id = inked.all()[0].id.clone();
    let more = inked.update(&id, |note| {
        if let Kind::Ink { ink, .. } = &mut note.kind {
            ink.strokes.push(vec![[2., 2.]]);
        }
    });
    assert_eq!(more, Err(Full));
    assert_eq!(inked.all()[0].points(), MOST_POINTS / 2, "unchanged");
    let long = note(
        Kind::Desk {
            at: DeskSpot { x: 0., y: 0. },
        },
        Hue::Ice,
        Some(card(&"é".repeat(MOST_TEXT), Vec::new())),
        1,
    );
    let text = &long.card.unwrap().text;
    assert!(
        text.len() <= MOST_TEXT && text.len() >= MOST_TEXT - 1,
        "cut on a char's edge"
    );
    let loaded = Notes::bounded(NotesKey("k".into()), (0..MOST_NOTES + 10).map(spot).collect());
    assert_eq!(loaded.all().len(), MOST_NOTES, "a huge file loads its first notes only");
}

#[test]
fn notes_reload_as_saved_and_a_damaged_note_is_left_out_but_not_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = b"%PDF-1.4 a book".to_vec();
    let key = key_of(&bytes);
    let mut notes = Notes::new(key.clone());
    for note in every_kind() {
        notes.add(note).unwrap();
    }
    save_to(dir.path(), &notes, "/books/book.pdf", 1);
    let back = load_from(dir.path(), &key, "/books/book.pdf");
    assert_eq!(back.all(), notes.all());
    assert!(!back.carried);
    let file = notes_file(dir.path(), &key);
    let mut all: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    all["notes"][0]["kind"] = json!({ "kind": "sideways" });
    std::fs::write(&file, all.to_string()).unwrap();
    let back = load_from(dir.path(), &key, "/books/book.pdf");
    assert_eq!(back.all(), &notes.all()[1..]);
    std::fs::write(&file, "{ not json").unwrap();
    assert!(load_from(dir.path(), &key, "/books/book.pdf").is_empty());
    let empty = Notes::new(key.clone());
    save_to(dir.path(), &notes, "/books/book.pdf", 2);
    save_to(dir.path(), &empty, "/books/book.pdf", 3);
    assert!(!file.exists(), "all deleted, nothing kept");
    assert!(load_from(dir.path(), &key, "/books/book.pdf").is_empty());
}

#[test]
fn a_pdfs_notes_follow_its_contents_through_a_rename_or_move() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = super::super::pdf::tests::pdf(3);
    let mut notes = Notes::new(key_of(&bytes));
    notes.add(every_kind()[0].clone()).unwrap();
    save_to(dir.path(), &notes, "/Users/me/Downloads/paper.pdf", 1);
    // The same bytes, elsewhere and under another name.
    let moved = load_from(dir.path(), &key_of(&bytes.clone()), "/Users/me/Papers/attention.pdf");
    assert_eq!(moved.all(), notes.all());
    assert!(!moved.carried);
    let other = super::super::pdf::tests::pdf(4);
    assert_ne!(key_of(&other), key_of(&bytes));
    assert!(load_from(dir.path(), &key_of(&other), "/Users/me/Papers/other.pdf").is_empty());
}

#[test]
fn a_file_whose_bytes_changed_carries_the_notes_kept_for_its_path_to_find_again() {
    let dir = tempfile::tempdir().unwrap();
    let v1 = super::super::pdf::tests::pdf(3);
    let mut notes = Notes::new(key_of(&v1));
    notes.add(every_kind()[2].clone()).unwrap();
    save_to(dir.path(), &notes, "/papers/paper.pdf", 1);
    let v2 = super::super::pdf::tests::pdf(5);
    let carried = load_from(dir.path(), &key_of(&v2), "/papers/paper.pdf");
    assert!(carried.carried);
    assert_eq!(carried.key, key_of(&v2), "kept under the new bytes from now on");
    assert_eq!(carried.all(), notes.all());
    save_to(dir.path(), &carried, "/papers/paper.pdf", 2);
    let again = load_from(dir.path(), &key_of(&v2), "/papers/paper.pdf");
    assert!(!again.carried, "carried once");
    assert_eq!(
        load_from(dir.path(), &key_of(&v1), "/elsewhere/v1.pdf").all(),
        notes.all(),
        "the first version keeps its own"
    );
}

#[test]
fn only_the_most_recently_opened_paths_are_remembered() {
    let mut paths = Map::new();
    let key = NotesKey("k".into());
    for n in 0..PATHS_KEPT + 2 {
        remember(&mut paths, &format!("/{n}.pdf"), &key, n as u64, PATHS_KEPT);
    }
    assert_eq!(paths.len(), PATHS_KEPT);
    assert!(!paths.contains_key("/1.pdf") && paths.contains_key("/2.pdf"));
    let dir = tempfile::tempdir().unwrap();
    let mut notes = Notes::new(key);
    notes.add(every_kind()[0].clone()).unwrap();
    save_to(dir.path(), &notes, "/a.pdf", 1);
    save_to(dir.path(), &notes, "/b.pdf", 2);
    assert_eq!(read_paths(dir.path()).len(), 2);
}

#[test]
fn the_key_is_the_length_and_two_xxh64_hashes_of_the_bytes() {
    // The reference implementation's values (`xxhsum -H64`).
    assert_eq!(xxh64(b"", 0), 0xEF46_DB37_51D8_E999);
    assert_eq!(xxh64(b"a", 0), 0xD24E_C4F1_A98C_6E5B);
    assert_eq!(xxh64(b"abc", 0), 0x44BC_2CF5_AD77_0999);
    assert_eq!(xxh64(&[0; 100], 0), 0x17BB_1103_C92C_502F);
    assert_eq!(
        xxh64(b"Nobody inspects the spammish repetition", 0),
        0xFBCE_A83C_8A37_8BF1
    );
    let key = key_of(b"abc");
    assert!(key.0.starts_with("3-44bc2cf5ad770999"), "{}", key.0);
    assert_eq!(key.0.len(), 2 + 32);
}

#[test]
fn a_passage_marked_on_a_reopened_file_anchors_to_the_same_words() {
    // The anchor a passage note keeps, made from the reader's folded page text.
    let doc = DocText::new([Some("we now apply the recipe"), Some("the network predicts the mean")]);
    let anchor = doc.anchor((2, 12), (2, 29)).unwrap();
    let marked = note(
        Kind::Passage(Passage {
            anchor,
            at: PagePoint::new(2, 72., 90.),
            text: "predicts the mean".into(),
        }),
        Hue::Apricot,
        None,
        1,
    );
    let text = serde_json::to_string(&marked).unwrap();
    let back: Note = serde_json::from_str(&text).unwrap();
    assert_eq!(back, marked);
    let Kind::Passage(passage) = &back.kind else {
        panic!("a passage")
    };
    let located = crate::pdf_anchor::locate(&passage.anchor, &doc).unwrap();
    assert_eq!(doc.pages_of(&located), [(2, 12..29)]);
}
