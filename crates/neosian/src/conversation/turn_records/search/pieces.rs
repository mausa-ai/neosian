//! What a store's search index holds of a record. The folded text is cut
//! into pieces at white space, so no term spans two of them, and a call's
//! folded name is a piece of its own. A record not indexed yet is matched on
//! the same pieces, so a search answers the same before and after indexing.

use crate::memory::search::matching::lower;

/// A piece ends at the first white space at or after this many bytes.
const PIECE: usize = 4_000;
/// An unbroken run this long of the characters base64 is written with is an
/// image or another file's bytes, not words, and is left out. It would fill
/// the index: 64 KiB of it holds about 32,000 different runs of three bytes.
const OPAQUE: usize = 1_024;
/// The number of the piece that holds a call's name.
const NAME: i32 = -1;

/// A record as the index holds it.
#[derive(Debug, PartialEq, Eq)]
pub struct Pieces {
    /// The record's length as the ranking counts it (`record_facts`), the
    /// runs left out included.
    pub length: u64,
    pub pieces: Vec<(i32, String)>,
}

impl Pieces {
    /// `name` is a tool call's own name, and `None` for any other record.
    pub fn of(name: Option<&str>, text: &str) -> Self {
        let folded = lower(text);
        let mut length = folded.chars().count() as u64;
        let mut pieces = Vec::new();
        if let Some(name) = name {
            let name = lower(name);
            length += name.chars().count() as u64 + 1;
            pieces.push((NAME, name));
        }
        let cut = cut(&words(&folded));
        pieces.extend((0..).zip(cut));
        Self { length, pieces }
    }

    /// Each term's non-overlapping occurrences, counted within the pieces.
    pub fn counts(&self, terms: &[String]) -> Vec<u32> {
        let count = |term: &String| {
            let found = |(_, piece): &(i32, String)| piece.matches(term.as_str()).count();
            u32::try_from(self.pieces.iter().map(found).sum::<usize>()).unwrap_or(u32::MAX)
        };
        terms.iter().map(count).collect()
    }
}

fn opaque(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=' | b'_' | b'-')
}

/// The text with one space in place of each opaque run.
fn words(folded: &str) -> String {
    let bytes = folded.as_bytes();
    let (mut kept, mut from, mut at) = (String::new(), 0, 0);
    while at < bytes.len() {
        let start = at;
        while at < bytes.len() && opaque(bytes[at]) {
            at += 1;
        }
        if at - start >= OPAQUE {
            kept.push_str(&folded[from..start]);
            kept.push(' ');
            from = at;
        }
        // The byte that ended the run belongs to none.
        at += 1;
    }
    kept.push_str(&folded[from..]);
    kept
}

/// The pieces that hold a word, in order.
fn cut(text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let wanted = rest.ceil_char_boundary(PIECE.min(rest.len()));
        let end = rest[wanted..]
            .find(char::is_whitespace)
            .map_or(rest.len(), |space| wanted + space);
        let piece = rest[..end].trim();
        if !piece.is_empty() {
            pieces.push(piece.to_owned());
        }
        rest = rest[end..].trim_start();
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(name: Option<&str>, text: &str) -> Vec<(i32, String)> {
        Pieces::of(name, text).pieces
    }

    #[test]
    fn a_call_keeps_its_name_apart_and_its_length_is_the_rankings() {
        let one = Pieces::of(Some("Bash"), "Run ÉTÉ");
        assert_eq!(one.pieces, [(-1, "bash".into()), (0, "run été".into())]);
        assert_eq!(one.length, 4 + 1 + 7);
        assert_eq!(texts(None, " \n\t "), []);
        assert_eq!(Pieces::of(None, " \n\t ").length, 4);
    }

    #[test]
    fn no_word_is_cut_and_none_is_lost() {
        let text: String = (0..9_000).map(|n| format!("wörd{n}\n")).collect();
        let pieces = texts(None, &text);
        assert!(pieces.len() > 20);
        assert!(pieces.iter().all(|(_, piece)| piece.len() < PIECE + 16));
        let joined: Vec<_> = pieces
            .iter()
            .flat_map(|(_, p)| p.split_whitespace())
            .collect();
        assert_eq!(joined, text.split_whitespace().collect::<Vec<_>>());
        // Text without white space stays one piece however long it is.
        let json = "{\"a\":1},".repeat(5_000);
        assert_eq!(texts(None, &json), [(0, json)]);
    }

    #[test]
    fn a_long_run_of_file_bytes_is_left_out_and_the_words_beside_it_stay() {
        let image = "iVBORw0KGgo+/Ab9".repeat(4_000);
        let text = format!("{{\"file\":{{\"base64\":\"{image}\",\"type\":\"image/png\"}}}}");
        let one = Pieces::of(None, &text);
        let kept = r#"{"file":{"base64":" ","type":"image/png"}}"#;
        assert_eq!(one.pieces, [(0, kept.to_owned())]);
        assert_eq!(one.length, text.chars().count() as u64);
        let short = "a".repeat(OPAQUE - 1);
        assert_eq!(texts(None, &short), [(0, short)]);
        assert_eq!(texts(None, &"a".repeat(OPAQUE)), []);
    }

    #[test]
    fn counts_are_the_rankings_when_nothing_is_left_out() {
        use super::super::{super::Kind, record_facts};
        use crate::conversation::{message, turn_records::records_of};
        let data = serde_json::json!({"role":"assistant","tool_calls":[
            {"id":"c","name":"Amber_amber","arguments":{"q":"amber ambeR aaaa"}}]});
        let records = records_of(&[message::from_json(&data).unwrap()]).unwrap();
        let call = records.iter().find(|r| r.kind == Kind::ToolCall).unwrap();
        let terms = ["aa".to_string(), "amber".into(), "absent".into()];
        let one = Pieces::of(call.name.as_deref(), &call.text);
        assert_eq!((one.counts(&terms), one.length), record_facts(call, &terms));
        assert_eq!(one.counts(&terms), [2, 4, 0]);
    }
}
