//! The files a Code session's message carried, at their old path (`nexus-desktop-transcript`), with what reads this
//! computer.

use std::path::Path;

pub use nexus_desktop_transcript::attached_files::*;

/// The saved file, to attach again under the name the person gave it (the saved one starts with its place).
pub fn incoming(file: &SentFile) -> nexus_desktop_services::attachments::Incoming {
    nexus_desktop_services::attachments::Incoming {
        name: file.name.clone(),
        ..nexus_desktop_services::attachments::from_path(Path::new(&file.path))
    }
}

/// The files a person attached, without the sources of the artifacts the message referenced: those were sent as files
/// too (`attachments::Draft::take_artifacts`), and show as the artifacts' own chips.
pub fn without_artifact_sources(
    files: Vec<SentFile>,
    refs: &[nexus_desktop_services::artifact_refs::ArtifactRef],
) -> Vec<SentFile> {
    files
        .into_iter()
        .filter(|file| !refs.iter().any(|reference| reference.source_file() == file.name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use nexus_workbench::attachments::{FileInput, prepare};

    /// An artifact's source went to the agent as a file too; its chip shows it, so it gets no card.
    #[test]
    fn an_artifacts_source_is_not_a_file_card() {
        use nexus_desktop_services::artifact_refs::{self, ArtifactRef, Reader, Target};
        let plan = ArtifactRef {
            title: "Plan".into(),
            kind: "Doc".into(),
            target: Target::Page("pag_1".into()),
            version: Some(1),
            link: None,
        };
        let text = artifact_refs::with_block("Read it", std::slice::from_ref(&plan), Reader::Chat);
        let sent = format!(
            "{text}\n\n{HEADER}\n- \"{}\": \"/tmp/a/1-x\"\n- \"notes.txt\": \"/tmp/a/2-notes.txt\"",
            plan.source_file()
        );
        let (body, files) = split(&sent);
        let (body, refs) = artifact_refs::split(&body);
        assert_eq!(body, "Read it");
        let files = without_artifact_sources(files, &refs);
        assert_eq!(
            files.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(),
            ["notes.txt"]
        );
    }

    /// The saved file starts with its place; it attaches again under the name the person gave it.
    #[test]
    fn a_saved_file_attaches_again_under_its_own_name() {
        let (_, files) = split(&format!("Look\n\n{HEADER}\n- \"a.pdf\": \"/s/1-a.pdf\""));
        assert_eq!(incoming(&files[0]).name, "a.pdf");
    }

    fn inline(name: &str) -> FileInput {
        FileInput {
            name: name.into(),
            data: Some(base64::engine::general_purpose::STANDARD.encode(b"x")),
            upload: None,
        }
    }

    /// What the session's agent got, as `prepare` writes it, reads back as the text and the files, whatever the names.
    #[test]
    fn the_list_prepare_writes_reads_back_as_its_files() {
        let root = std::env::temp_dir().join(format!("nexus-attached-files-{}", uuid::Uuid::new_v4()));
        // Windows can't store a name with `"` or `:`, so there the quoted name is left to
        // `a_quoted_name_reads_back_from_its_json`.
        let names: Vec<&str> = [
            "Proposta_TCC.pdf",
            "README.md",
            "a \"quoted\": name.doc",
            "relatório ünïcode.txt",
        ]
        .into_iter()
        .filter(|name| cfg!(not(windows)) || !name.contains(['"', ':']))
        .collect();
        let files: Vec<FileInput> = names.iter().map(|name| inline(name)).collect();
        let (sent, _) = prepare(&root, "t_1", "What is this?", &files).unwrap_or_else(|e| panic!("{e}"));
        let (text, read) = split(&sent);
        assert_eq!(text, "What is this?");
        assert_eq!(read.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(), names);
        assert!(read.iter().all(|file| Path::new(&file.path).exists()), "{read:?}");
        assert_eq!(block_start(&sent), Some("What is this?".len()));
        // A message of files only has no text.
        let (sent, _) = prepare(&root, "t_1", "", &files[..1]).unwrap_or_else(|e| panic!("{e}"));
        let (text, read) = split(&sent);
        assert_eq!((text.as_str(), read.len()), ("", 1));
        let _ = std::fs::remove_dir_all(root);
    }
}
