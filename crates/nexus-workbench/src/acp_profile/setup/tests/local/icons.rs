use super::*;
use image::{Rgba, RgbaImage};

fn proposal(f: &Fixture, icon: &Path) -> Proposals {
    let mut json: serde_json::Value =
        serde_json::from_str(&f.proposal().profile.portable_json()).expect("parse the fixture JSON");
    json["icon"] = json!(icon);
    let queue = active(f.owner);
    let proposal = validate(&json.to_string()).expect("validate the icon proposal");
    queue.submit(f.owner, proposal, ()).expect("submit the icon proposal");
    queue
}

fn svg(color: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="{color}"/></svg>"#
    )
}

#[test]
fn approval_saves_without_an_icon_when_the_review_reports_it_is_too_large() {
    let f = Fixture::new();
    let icon = f.dir.path().join("icon.svg");
    let mut oversized = svg("red").into_bytes();
    oversized.resize(crate::acp_profile::icon::MAX_BYTES + 1, b' ');
    fs::write(&icon, oversized).expect("write a valid SVG over the size limit");
    let mut profiles = f.open();
    let queue = proposal(&f, &icon);
    let draft = f.stage(&queue, &profiles);
    assert!(draft.review().icon().notice().is_some());
    assert!(draft.review().icon().pixels().is_none());
    let (id, ()) = queue
        .commit(f.owner, &draft, &mut profiles, allow)
        .expect("approve the preview");
    let mut reopened = f.open();
    assert!(reopened.resolve(id, f.owner.scope).is_some());
    assert!(reopened.icon(id, f.owner.scope).is_none());
}

#[test]
fn approved_artwork_survives_source_changes_and_registry_reopen() {
    let f = Fixture::new();
    let icon = f.dir.path().join("icon.png");
    let original = Rgba([211, 34, 91, 255]);
    let replacement = Rgba([43, 188, 92, 255]);
    let paint = |pixel| {
        RgbaImage::from_pixel(8, 8, pixel)
            .save(&icon)
            .expect("write the PNG fixture")
    };
    paint(original);
    let bytes = fs::read(&icon).expect("read the original image");
    let mut profiles = f.open();
    let queue = proposal(&f, &icon);
    let draft = f.stage(&queue, &profiles);
    let (id, ()) = queue
        .commit(f.owner, &draft, &mut profiles, allow)
        .expect("approve the preview");
    let saved_bytes: Vec<u8> = f
        .connection()
        .query_row(
            "select icon_bytes from acp_approvals where id=?1",
            [id.to_string()],
            |row| row.get(0),
        )
        .expect("read the frozen artwork from the registry");
    assert_eq!(saved_bytes, bytes);
    drop(profiles);

    paint(replacement);
    let mut reopened = f.open();
    assert!(reopened.resolve(id, f.owner.scope).is_some());
    assert_eq!(
        *reopened
            .icon(id, f.owner.scope)
            .expect("decode the frozen artwork")
            .get_pixel(0, 0),
        original
    );
}

#[test]
fn approval_requires_a_new_preview_when_the_reviewed_icon_changes() {
    let f = Fixture::new();
    let icon = f.dir.path().join("icon.svg");
    let paint = |color| fs::write(&icon, svg(color)).expect("write the SVG fixture");
    paint("red");
    let mut profiles = f.open();
    let queue = proposal(&f, &icon);
    let draft = f.stage(&queue, &profiles);
    let reviewed = draft
        .review()
        .icon()
        .pixels()
        .expect("decode the first preview")
        .clone();

    paint("blue");
    assert!(matches!(
        queue.commit(f.owner, &draft, &mut profiles, allow),
        Err(SaveError::PreviewChanged)
    ));
    assert_eq!(f.rows(), 0);
    let fresh = f.stage(&queue, &profiles);
    let (id, ()) = queue
        .commit(f.owner, &fresh, &mut profiles, allow)
        .expect("approve the updated preview");
    let saved = profiles.icon(id, f.owner.scope).expect("decode the saved icon");
    assert_eq!(
        &saved,
        fresh.review().icon().pixels().expect("decode the updated preview")
    );
    assert_ne!(saved, reviewed);
}
