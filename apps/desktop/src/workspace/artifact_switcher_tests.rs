// Not `super::*`: GPUI Kit's glob brings its own `test` attribute.
use super::{PageVersions, SessionArtifact, chat_artifacts, code_artifacts, steps};
use crate::code::Block;
use crate::model::PageBlock;

fn page(id: &str, title: Option<&str>, seq: i64) -> Block {
    Block::Page {
        page_id: id.into(),
        title: title.map(str::to_string),
        turn: 1,
        seq,
        written: true,
    }
}

fn code_page(id: &str, title: &str) -> SessionArtifact {
    SessionArtifact::Page {
        id: id.into(),
        title: title.into(),
        format: None,
        version: None,
    }
}

fn media(path: &str) -> SessionArtifact {
    SessionArtifact::Media { path: path.into() }
}

/// Pages first, newest write first and each once, keeping a title an earlier card named; then media, newest first.
#[test]
fn a_code_session_lists_its_pages_newest_first_then_its_media() {
    let blocks = vec![
        page("pag_a", Some("Plan"), 1),
        Block::Text("Saved ![one](.nexus/artifacts/one.png) and [two](.nexus/artifacts/two.webm).".into()),
        page("pag_b", None, 3),
        page("pag_a", None, 4),
        Block::Text("Again ![one](.nexus/artifacts/one.png), and [doc](docs/x.png).".into()),
        page("pag_c", None, 6),
    ];
    assert_eq!(
        code_artifacts(&blocks),
        vec![
            code_page("pag_c", "Nexus page"),
            code_page("pag_a", "Plan"),
            code_page("pag_b", "Nexus page"),
            media(".nexus/artifacts/one.png"),
            media(".nexus/artifacts/two.webm"),
        ]
    );
}

#[test]
fn a_session_with_nothing_lists_nothing() {
    assert!(code_artifacts(&[Block::Text("Hello".into())]).is_empty());
    assert!(chat_artifacts(std::iter::empty()).is_empty());
}

/// A chat names each page's version on its card: the list keeps the newest, and the newest card's title.
#[test]
fn a_chat_lists_each_page_once_at_its_newest_version() {
    let block = |id: &str, version: u32, title: &str, format: &str| PageBlock {
        page_id: id.into(),
        version,
        title: title.into(),
        format: format.into(),
    };
    let pages = [
        block("pag_a", 1, "Draft", "md"),
        block("pag_b", 1, "Board", "board"),
        block("pag_a", 3, "Plan", "md"),
        block("pag_a", 2, "Plan v2", "md"),
    ];
    assert_eq!(
        chat_artifacts(pages.iter()),
        vec![
            SessionArtifact::Page {
                id: "pag_a".into(),
                title: "Plan v2".into(),
                format: Some("md".into()),
                version: Some(3),
            },
            SessionArtifact::Page {
                id: "pag_b".into(),
                title: "Board".into(),
                format: Some("board".into()),
                version: Some(1),
            },
        ]
    );
}

#[test]
fn a_row_notes_its_kind_and_version() {
    let doc = SessionArtifact::Page {
        id: "p".into(),
        title: "Plan".into(),
        format: Some("md".into()),
        version: Some(2),
    };
    assert_eq!((doc.label(), doc.note()), ("Plan".to_string(), "Doc · v2".to_string()));
    assert_eq!(code_page("p", "Site").note(), "Site");
    let video = media(".nexus/artifacts/flow.webm");
    assert_eq!(
        (video.label(), video.note()),
        ("flow.webm".to_string(), "Video".to_string())
    );
    assert_eq!(media(".nexus/artifacts/a.png").note(), "Image");
}

/// The stepper stops at the first version and at the newest the app has seen.
#[test]
fn the_stepper_stops_at_both_ends() {
    assert_eq!(steps(1, 1), (None, None));
    assert_eq!(steps(1, 3), (None, Some(2)));
    assert_eq!(steps(2, 3), (Some(1), Some(3)));
    assert_eq!(steps(3, 3), (Some(2), None));
}

/// Stepping back to an older version keeps the newest one reachable.
#[test]
fn the_newest_version_seen_holds_while_stepping_back() {
    let mut versions = PageVersions::default();
    versions.saw("pag_a", 3);
    versions.saw("pag_a", 2);
    versions.saw("pag_b", 1);
    assert_eq!(versions.newest("pag_a"), Some(3));
    assert_eq!(versions.newest("pag_b"), Some(1));
    assert_eq!(versions.newest("pag_c"), None);
    versions.clear();
    assert_eq!(versions.newest("pag_a"), None);
}
