//! The Artifacts tab's media stepper: which of the session's artifacts it steps through, where the shown one sits, and
//! where it stops.
use super::super::artifact_switcher::SessionArtifact;
use super::{media_neighbor, media_paths, media_position};

fn page(id: &str) -> SessionArtifact {
    SessionArtifact::Page {
        id: id.into(),
        title: id.into(),
        format: None,
        version: None,
    }
}

fn media(path: &str) -> SessionArtifact {
    SessionArtifact::Media { path: path.into() }
}

fn paths() -> Vec<String> {
    media_paths(&[
        page("plan"),
        page("notes"),
        media(".nexus/artifacts/after.png"),
        media(".nexus/artifacts/flow.webm"),
        media(".nexus/artifacts/before.png"),
    ])
}

#[test]
fn the_stepper_counts_media_only_in_the_switchers_order() {
    assert_eq!(
        paths(),
        [
            ".nexus/artifacts/after.png",
            ".nexus/artifacts/flow.webm",
            ".nexus/artifacts/before.png"
        ]
    );
    assert!(
        media_paths(&[page("plan")]).is_empty(),
        "a session with pages only has no media to step through"
    );
}

#[test]
fn the_shown_media_has_its_place_and_the_count() {
    let paths = paths();
    assert_eq!(media_position(&paths, ".nexus/artifacts/after.png"), Some((1, 3)));
    assert_eq!(media_position(&paths, ".nexus/artifacts/before.png"), Some((3, 3)));
    assert_eq!(media_position(&paths, ".nexus/artifacts/gone.png"), None);
}

#[test]
fn stepping_moves_one_at_a_time_and_stops_at_either_end() {
    let paths = paths();
    assert_eq!(
        media_neighbor(&paths, ".nexus/artifacts/flow.webm", true).as_deref(),
        Some(".nexus/artifacts/before.png")
    );
    assert_eq!(
        media_neighbor(&paths, ".nexus/artifacts/flow.webm", false).as_deref(),
        Some(".nexus/artifacts/after.png")
    );
    assert_eq!(
        media_neighbor(&paths, ".nexus/artifacts/after.png", false),
        None,
        "the first does not wrap"
    );
    assert_eq!(
        media_neighbor(&paths, ".nexus/artifacts/before.png", true),
        None,
        "the last does not wrap"
    );
    assert_eq!(media_neighbor(&paths, ".nexus/artifacts/gone.png", true), None);
}
