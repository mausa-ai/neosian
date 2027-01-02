//! What a sessions document says its session was asked: the last prompt, which every landing
//! writes anew, and from the second turn on the first one, which says what the session is for.
//! An erasure takes along what the erased turns left here.

use super::listing::Erased;
use super::{pairs, turns_of};

const FIRST: &str = "- first prompt: ";
const LAST: &str = "- last prompt: ";
const NONE: &str = "-";

/// The line with the first prompt for the document after `content`, or nothing.
pub fn first_line(content: &str) -> String {
    let fields = pairs(content);
    let value = |name: &str| fields.iter().find(|(key, _)| *key == name);
    let found = match turns_of(content) {
        Some(1) => value("last prompt"),
        _ => value("first prompt"),
    };
    found
        .filter(|(_, prompt)| *prompt != NONE)
        .map_or_else(String::new, |(_, prompt)| format!("{FIRST}{prompt}\n"))
}

/// `content` without the prompts of erased turns; None when it holds none of them.
pub fn cleared(content: &str, erased: &Erased) -> Option<String> {
    let covers = |turn: Option<u64>| turn.is_none_or(|turn| erased.covers(turn, turn));
    let (first, last) = (covers(Some(1)), covers(turns_of(content)));
    let mut text = String::with_capacity(content.len());
    for line in content.split_inclusive('\n') {
        match line {
            line if first && line.starts_with(FIRST) => {}
            line if last && line.starts_with(LAST) => text += &format!("{LAST}{NONE}\n"),
            line => text += line,
        }
    }
    (text != content).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conversation::sessions::sessions_document;
    use crate::store::time::Stamp;

    fn after(prior: Option<&str>, turn: u64, prompt: &str) -> String {
        let first = prior.map_or_else(String::new, first_line);
        let started = Stamp::parse("2027-01-02T10:00:00.000000Z").unwrap();
        sessions_document("codex", "s", started, (&first, Some(prompt)), turn, "", &[])
    }

    #[test]
    fn the_first_prompt_stays_from_the_second_turn_on() {
        let one = after(None, 1, "Draw a zebra.");
        assert!(!one.contains(FIRST));
        let two = after(Some(&one), 2, "yes");
        assert!(two.contains("- first prompt: Draw a zebra.\n- last prompt: yes\n- turns: 2\n"));
        let three = after(Some(&two), 3, "go on");
        assert!(three.contains("- first prompt: Draw a zebra.\n- last prompt: go on\n"));
        // A document from before this line has lost it, and a silent beginning has none.
        assert_eq!(first_line(&three.replace(FIRST, "- other: ")), "");
        assert_eq!(first_line(&after(None, 1, " ")), "");
    }

    #[test]
    fn an_erasure_takes_along_what_these_turns_asked() {
        let one = after(None, 1, "Draw a zebra.");
        let two = after(Some(&one), 2, "yes");
        let gone = cleared(&one, &Erased::Through(1)).unwrap();
        assert!(!gone.contains("zebra") && gone.contains("- last prompt: -\n"));
        assert_eq!(first_line(&gone), "");
        let gone = cleared(&two, &Erased::Turns(&[1])).unwrap();
        assert!(!gone.contains("zebra") && gone.contains("- last prompt: yes\n"));
        let gone = cleared(&two, &Erased::Turns(&[2])).unwrap();
        assert!(gone.contains("zebra") && gone.contains("- last prompt: -\n"));
        assert_eq!(cleared(&gone, &Erased::Turns(&[2])), None);
        assert_eq!(cleared(&two, &Erased::Turns(&[7])), None);
    }
}
