use std::fs;
use std::path::Path;

use super::chosen;
use super::select::{matches_short, short_handle};
use crate::testing::Scratch;

fn plant_held(tree: &Path, id: &str, n: u64) {
    let dir = tree.join("held").join(id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(format!("{n}.jsonl")),
        "{\"kind\":\"prompt\",\"text\":\"hi\"}\n",
    )
    .unwrap();
}

#[test]
fn short_handle_extracts_hash_prefix_for_workspace_ids() {
    let long = "w-11111111-2222-3333-4444-555555555555-deadbeef0123456789abcdef";
    assert_eq!(short_handle(long), Some("deadbeef"));
    assert_eq!(short_handle("short-id"), None);
    assert_eq!(
        short_handle("very-long-non-hex-conversation-identifier"),
        Some("very-lon")
    );
    assert!(matches_short(long, "deadbeef"));
    assert!(matches_short(long, "w-11111111"));
    assert!(matches_short(long, "89abcdef"));
    assert!(!matches_short(long, "cafebabe"));
}

#[test]
fn chosen_resolves_unambiguous_short_and_hash_prefixes() {
    let scratch = Scratch::new("held-prefix");
    let tree = scratch.path().join("spool");
    let id1 = "w-11111111-2222-3333-4444-555555555555-deadbeef0123456789abcdef";
    let id2 = "w-11111111-2222-3333-4444-555555555555-cafebabe0123456789abcdef";
    plant_held(&tree, id1, 1);
    plant_held(&tree, id2, 1);
    let trees = vec![tree];

    // Exact full ID still resolves cleanly.
    let exact = chosen(&format!("{id1}/1"), &trees).unwrap();
    assert_eq!(exact.len(), 1);
    assert_eq!(exact[0].1, id1);

    // Unambiguous 8-char hash prefix resolves cleanly.
    let hash = chosen("deadbeef/1", &trees).unwrap();
    assert_eq!(hash.len(), 1);
    assert_eq!(hash[0].1, id1);

    // Unambiguous shorter hash prefix resolves too.
    let short = chosen("cafe/1", &trees).unwrap();
    assert_eq!(short.len(), 1);
    assert_eq!(short[0].1, id2);
}

#[test]
fn chosen_refuses_ambiguous_prefix_with_candidates() {
    let scratch = Scratch::new("held-ambig");
    let tree = scratch.path().join("spool");
    let id1 = "w-11111111-2222-3333-4444-555555555555-deadbeef1111111122222222";
    let id2 = "w-11111111-2222-3333-4444-555555555555-deadbeef9999999988888888";
    plant_held(&tree, id1, 2);
    plant_held(&tree, id2, 2);
    let trees = vec![tree];

    let err = chosen("deadbeef/2", &trees).unwrap_err().to_string();
    assert!(err.contains("is ambiguous"), "{err}");
    assert!(err.contains(id1) && err.contains(id2), "{err}");

    let shared = chosen("w-11111111/2", &trees).unwrap_err().to_string();
    assert!(shared.contains("is ambiguous"), "{shared}");

    // Disambiguating with a longer hash prefix succeeds.
    let resolved = chosen("deadbeef99/2", &trees).unwrap();
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].1, id2);
}
