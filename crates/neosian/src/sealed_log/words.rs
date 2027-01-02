//! What is said of sealed logs, from `assets/prompts/sealed.yaml`.

use crate::assets::{SEALED, quoted};

/// A sentence by key; a missing key is a build defect that a test catches.
pub fn say(key: &str) -> String {
    quoted(SEALED, key).unwrap_or_else(|| panic!("sealed.yaml carries {key}"))
}

#[cfg(test)]
mod tests {
    /// Every `say("…")` and `refused("…")` here has its sentence, and none is left over.
    #[test]
    fn every_sentence_is_there_and_used() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src/sealed_log");
        let mut used = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir(folder).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            if !text.contains("use super::words::say;") {
                continue;
            }
            for call in ["say(\"", "refused(\""] {
                for after in text.split(call).skip(1) {
                    let key = after.split('"').next().unwrap();
                    if key
                        .chars()
                        .all(|one| one.is_ascii_lowercase() || one == '_')
                    {
                        used.insert(key.to_string());
                    }
                }
            }
        }
        for key in &used {
            super::say(key);
        }
        let kept = crate::assets::SEALED.lines();
        let kept = kept.filter(|line| !line.starts_with('#')).count();
        assert_eq!(used.len(), kept, "{used:?}");
    }
}
