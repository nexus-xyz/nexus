use super::*;
use image::{Rgba, RgbaImage};

fn proposal(f: &Fixture, icon: &Path) -> Proposals {
    let mut json: serde_json::Value = serde_json::from_str(&f.proposal().profile.portable_json()).unwrap();
    json["icon"] = json!(icon);
    let queue = active(f.owner);
    queue.submit(f.owner, validate(&json.to_string()).unwrap(), ()).unwrap();
    queue
}

#[test]
fn approval_saves_without_an_icon_when_the_review_reports_it_is_too_large() {
    let f = Fixture::new();
    let icon = f.dir.path().join("icon.png");
    fs::write(&icon, vec![0; crate::acp_profile::icon::MAX_BYTES + 1]).unwrap();
    let mut profiles = f.open();
    let queue = proposal(&f, &icon);
    let draft = f.stage(&queue, &profiles);
    assert!(draft.review().icon().notice().is_some());
    assert!(draft.review().icon().pixels().is_none());
    let (id, ()) = queue.commit(f.owner, &draft, &mut profiles, allow).unwrap();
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
    let paint = |pixel| RgbaImage::from_pixel(8, 8, pixel).save(&icon).unwrap();
    paint(original);
    let bytes = fs::read(&icon).unwrap();
    let mut profiles = f.open();
    let queue = proposal(&f, &icon);
    let draft = f.stage(&queue, &profiles);
    let (id, ()) = queue.commit(f.owner, &draft, &mut profiles, allow).unwrap();
    let saved_bytes: Vec<u8> = f
        .connection()
        .query_row(
            "select icon_bytes from acp_approvals where id=?1",
            [id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(saved_bytes, bytes);
    drop(profiles);

    paint(replacement);
    let mut reopened = f.open();
    assert!(reopened.resolve(id, f.owner.scope).is_some());
    assert_eq!(*reopened.icon(id, f.owner.scope).unwrap().get_pixel(0, 0), original);
}

#[test]
fn approval_requires_a_new_preview_when_the_reviewed_icon_changes() {
    let f = Fixture::new();
    let icon = f.dir.path().join("icon.svg");
    let paint = |color| {
        fs::write(&icon, format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="{color}"/></svg>"#
    )).unwrap()
    };
    paint("red");
    let mut profiles = f.open();
    let queue = proposal(&f, &icon);
    let draft = f.stage(&queue, &profiles);
    let reviewed = draft.review().icon().pixels().unwrap().clone();

    paint("blue");
    assert!(matches!(
        queue.commit(f.owner, &draft, &mut profiles, allow),
        Err(SaveError::PreviewChanged)
    ));
    assert_eq!(f.rows(), 0);
    let fresh = f.stage(&queue, &profiles);
    let (id, ()) = queue.commit(f.owner, &fresh, &mut profiles, allow).unwrap();
    let saved = profiles.icon(id, f.owner.scope).unwrap();
    assert_eq!(&saved, fresh.review().icon().pixels().unwrap());
    assert_ne!(saved, reviewed);
}
