//! The words the stand-in agents act on.

use std::path::{Path, PathBuf};

/// Every Rust file below `dir`.
fn sources(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .expect("read the stand-ins' folder")
        .map(|entry| entry.expect("read an entry").path())
        .flat_map(|path| {
            if path.is_dir() {
                sources(&path)
            } else {
                Vec::from_iter(path.extension().is_some_and(|ext| ext == "rs").then_some(path))
            }
        })
        .collect()
}

/// A stand-in looks for its words anywhere in a message, and Nexus writes random hex ids into messages: a new
/// session's title marker, the ids in a frame. A word an id can spell sets off its behavior in a test that never asked
/// for it, once in a few thousand runs.
#[test]
fn no_random_id_can_spell_a_word_a_stand_in_acts_on() {
    let mut words = Vec::new();
    for path in sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin")) {
        let source = std::fs::read_to_string(&path).expect("read a stand-in");
        for call in source.split(".contains(\"").skip(1) {
            words.extend(call.split('"').next().map(str::to_string));
        }
    }
    assert!(words.iter().any(|word| word == "slow"), "found no words: {words:?}");
    let spelled: Vec<_> = words
        .iter()
        .filter(|word| word.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        .collect();
    assert!(
        spelled.is_empty(),
        "a random id can spell {spelled:?}: use a letter after f"
    );
}
