use super::CopyRead::{Answered, Reading, Unread};
use super::*;
use core::prelude::v1::test;

#[test]
fn a_never_answered_copy_offers_trust() {
    assert_eq!(trust_row(false, [Answered(None)]), Some(TrustRow::Trust));
    assert_eq!(
        trust_row(false, [Answered(Some(true)), Answered(None)]),
        Some(TrustRow::Trust)
    );
}

#[test]
fn a_dont_trust_copy_offers_trust() {
    assert_eq!(trust_row(false, [Answered(Some(false))]), Some(TrustRow::Trust));
    // Known before the other copy's read ends.
    assert_eq!(
        trust_row(false, [Answered(Some(false)), Reading]),
        Some(TrustRow::Trust)
    );
}

#[test]
fn only_trusted_copies_offer_untrust() {
    assert_eq!(trust_row(false, [Answered(Some(true))]), Some(TrustRow::Untrust));
    assert_eq!(
        trust_row(false, [Answered(Some(true)), Answered(Some(true))]),
        Some(TrustRow::Untrust)
    );
}

#[test]
fn a_copy_that_could_not_be_read_offers_trust_not_untrust() {
    // A sleeping cloud machine's copy: the project is not trusted everywhere.
    assert_eq!(trust_row(false, [Answered(Some(true)), Unread]), Some(TrustRow::Trust));
}

#[test]
fn a_read_still_running_waits_before_untrust() {
    assert_eq!(trust_row(false, [Answered(Some(true)), Reading]), None);
}

#[test]
fn no_answer_hides_the_row() {
    assert_eq!(trust_row(false, []), None);
    assert_eq!(trust_row(false, [Unread, Reading]), None);
}

#[test]
fn a_running_write_shows_saving_whatever_was_read() {
    assert_eq!(trust_row(true, []), Some(TrustRow::Saving));
    assert_eq!(trust_row(true, [Answered(None)]), Some(TrustRow::Saving));
    assert_eq!(trust_row(true, [Answered(Some(true))]), Some(TrustRow::Saving));
}

#[test]
fn each_row_writes_the_opposite_of_what_it_fixes() {
    assert_eq!(TrustRow::Trust.writes(), Some(true));
    assert_eq!(TrustRow::Untrust.writes(), Some(false));
    assert_eq!(TrustRow::Saving.writes(), None);
    assert_eq!(TrustRow::Trust.label(), "Trust project");
    assert_eq!(TrustRow::Untrust.label(), "Untrust project");
    assert_eq!(TrustRow::Saving.label(), "Saving…");
}
