use super::*;
use crate::pdf_export::tests::{a_card, three_pages};
use crate::pdf_export::{read_annotations, write_copy};

/// A Greek font the repository carries (the web app's), so these tests do not depend on the machine's fonts.
fn greek() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/web/fonts/greek.641315019413763e.ttf")
}

#[test]
fn greek_words_are_drawn_as_outlines_and_latin_words_stay_text() {
    let fonts = Fonts::from_paths([greek()]);
    let (content, text) = card_text("Sigma σ and Ω", (8., 100.), 200., 5, 10., &fonts);
    assert!(text, "the Latin words use the Helvetica resource");
    assert!(!content.contains('?'), "no fallback: {content}");
    assert!(content.contains("(Sigma ) Tj"), "Latin stays text: {content}");
    assert!(content.contains("( and ) Tj"), "{content}");
    assert!(content.contains(" c\n") && content.contains(" m\n") && content.contains("h\nf\n"));
}

#[test]
fn a_card_of_only_greek_needs_no_font_resource() {
    let fonts = Fonts::from_paths([greek()]);
    let (content, text) = card_text("σΩ", (8., 100.), 200., 5, 10., &fonts);
    assert!(!text);
    assert!(!content.contains("Tj"));
    assert_eq!(content.matches("f\n").count(), 2, "one fill per glyph: {content}");
}

#[test]
fn a_character_no_font_has_is_still_a_question_mark() {
    let fonts = Fonts::from_paths(Vec::<PathBuf>::new());
    let (content, text) = card_text("Ω", (8., 100.), 200., 5, 10., &fonts);
    assert!(text);
    assert!(content.contains("(?) Tj"), "{content}");
}

#[test]
fn what_latin_1_can_show_never_goes_the_new_way() {
    assert!(!needs_outlines("Café déjà vu, ¿qué? 100 %\nsecond line"));
    assert!(needs_outlines("Café σ"));
    assert!(needs_outlines("日本語"));
}

#[test]
fn a_long_word_and_a_run_of_cjk_wrap_at_the_card_width() {
    let fonts = Fonts::from_paths([greek()]);
    let room = 100.;
    let lines = wrap(&"Ω".repeat(60), 10., room, &fonts);
    assert!(lines.len() > 1);
    for line in &lines {
        assert!(line.iter().map(Piece::width).sum::<f64>() <= room + 1e-9);
    }
    // Words wrap at the spaces, as before.
    let lines = wrap("alpha beta gamma delta epsilon zeta eta theta", 10., room, &fonts);
    assert!(lines.len() > 1);
}

#[test]
fn a_saved_greek_card_has_no_fallback_and_reads_back_whole() {
    let words = "Sigma σ and Ω, café";
    TEST_FONTS.with(|fonts| *fonts.borrow_mut() = Some(vec![greek()]));
    let bytes = three_pages();
    let written = write_copy(&bytes, &a_card(2, words)).expect("written");
    TEST_FONTS.with(|fonts| *fonts.borrow_mut() = None);
    assert!(written.starts_with(&bytes));
    let added = String::from_utf8_lossy(&written[bytes.len()..]).into_owned();
    assert!(!added.contains('?'), "no fallback in the update");
    assert!(added.contains("(Sigma ) Tj") && added.contains("/BaseFont /Helvetica"));
    assert!(added.contains(" c\n") && added.contains("h\nf\n"), "outlines are in it");
    let back = read_annotations(&written).expect("read back");
    assert!(
        back.iter()
            .any(|annotation| annotation.contents.as_deref() == Some(words))
    );
    crate::pdf_export::tests::qpdf_accepts("a copy with Greek cards", &written);
}

#[test]
fn a_saved_latin_card_is_the_text_it_was() {
    let bytes = three_pages();
    let written = write_copy(&bytes, &a_card(2, "Plain words, café")).expect("written");
    let added = String::from_utf8_lossy(&written[bytes.len()..]).into_owned();
    assert!(added.contains("(Plain words, caf\\351) Tj"), "{added}");
    assert!(!added.contains(" c\nh\nf\n"));
}

/// A copy with one card each in Latin, Greek, CJK and accented text, with the machine's own fonts, written to the path in
/// `EXPORT_FONTS_OUT` to be looked at in other viewers: `EXPORT_FONTS_OUT=/tmp/cards.pdf cargo test -- --ignored cards_in`.
#[test]
#[ignore = "writes a file for other viewers"]
fn cards_in_four_scripts_are_written_for_other_viewers() {
    use crate::pdf_notes::{Hue, Kind, PagePoint, to_annotations};
    let Ok(out) = std::env::var("EXPORT_FONTS_OUT") else {
        return;
    };
    let words = [
        "Latin: the loss falls out of the likelihood.",
        "Greek: σ is the noise, Ω the sample space, Δθ small, ΑΒΓ αβγ.",
        "CJK: 損失は尤度から導かれる。 这是噪声的方差。 한국어도 된다.",
        "Accents: café, naïve, Zoë, Ångström, señor, ¿qué?",
    ];
    let notes: Vec<_> = words
        .iter()
        .enumerate()
        .map(|(n, text)| {
            crate::pdf_export::tests::note(
                &format!("card{n}"),
                Kind::Spot {
                    at: PagePoint::new(1, 60., 60. + 120. * n as f32),
                },
                Hue::Apricot,
                Some(crate::pdf_export::tests::card(text, Vec::new())),
            )
        })
        .collect();
    let bytes = three_pages();
    let written = write_copy(&bytes, &to_annotations(&notes, |_| None)).expect("written");
    std::fs::write(out, written).unwrap();
}

#[test]
fn cjk_words_are_outlined_when_the_machine_has_a_font_for_them() {
    let fonts = Fonts::system();
    if fonts.glyph('日').is_none() {
        println!("no CJK font here: not checked");
        return;
    }
    let (content, _) = card_text("日本語のテキスト", (8., 100.), 200., 5, 10., &fonts);
    assert!(!content.contains('?') && content.contains("h\nf\n"), "{content}");
}
