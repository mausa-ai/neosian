use super::*;

#[test]
fn every_sentence_the_code_names_is_in_the_asset() {
    let source = [
        include_str!("../connect.rs"),
        include_str!("../device.rs"),
        include_str!("../project.rs"),
        include_str!("../steps.rs"),
        include_str!("../import/finish.rs"),
        include_str!("../import/entry.rs"),
        include_str!("../import/consent.rs"),
        include_str!("../import/report.rs"),
    ]
    .concat();
    let pattern = fancy_regex::Regex::new(r#"(?:say|fill)\(\s*"([a-z_]+)""#).unwrap();
    let mut keys: Vec<String> = pattern
        .captures_iter(&source)
        .map(|found| found.unwrap().get(1).unwrap().as_str().to_owned())
        .collect();
    keys.extend(["capture_on", "capture_off", "refreshed", "connected"].map(String::from));
    keys.extend(crate::clients::setup_outcome::PARTS.map(|p| format!("part_{p}")));
    let unbound = ["unknown", "unnamed", "unassigned", "twice"];
    keys.extend(unbound.map(|why| format!("unbound_{why}")));
    assert!(keys.len() > 40, "{keys:?}");
    for key in keys {
        assert!(quoted(WORDS, &key).is_some(), "login.yaml lacks {key}");
    }
}
