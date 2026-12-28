//! `neosian memory search` for a person: the documents, when each last changed, and
//! the words that were looked for in their places. Scores, scopes and actors are behind
//! `--verbose`.

use super::{Hit, Order, Page};
use crate::look::when::Clock;
use crate::look::{Mark, page};
use crate::store::time::Stamp;
use std::io::{self, Write};

/// How much of a passage is shown, in characters.
const CUT: usize = 160;

/// One line of `text` with the first of `words` in it, cut between words.
fn around(text: &str, words: &[String]) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= CUT {
        return text;
    }
    // Lower case can be longer: each of its bytes knows the character it is of.
    let (mut low, mut of) = (String::new(), Vec::new());
    for (n, c) in chars.iter().enumerate() {
        low.extend(c.to_lowercase());
        of.resize(low.len(), n);
    }
    let first = words
        .iter()
        .filter_map(|word| low.find(word.as_str()))
        .min();
    let first = first.map_or(0, |at| of[at]);
    // Some of what stands before it, from the start of a word that is near.
    let mut from = if first + 20 < CUT { 0 } else { first - CUT / 4 };
    let near = from.saturating_sub(20);
    while from > near && chars[from - 1] != ' ' {
        from -= 1;
    }
    let mut to = (from + CUT).min(chars.len());
    while to < chars.len() && to > from + CUT / 2 && chars[to] != ' ' {
        to -= 1;
    }
    let part: String = chars[from.min(chars.len())..to].iter().collect();
    let before = if from > 0 { "\u{2026} " } else { "" };
    let after = if to < chars.len() { " \u{2026}" } else { "" };
    format!("{before}{part}{after}")
}

/// `text` from its first whole word: what is cut out of a document starts anywhere.
fn whole_words<'a>(text: &'a str, offset: usize, words: &[String]) -> &'a str {
    let Some((first, rest)) = text.split_once(char::is_whitespace) else {
        return text;
    };
    let first = first.to_lowercase();
    if offset == 0 || first.is_empty() || words.iter().any(|word| first.contains(word.as_str())) {
        return text;
    }
    rest
}

/// The places of a hit, each once: its first one is often among the others, which
/// also know their headings.
fn lines(hit: &Hit, words: &[String]) -> Vec<String> {
    let passages = hit.passages.as_deref().unwrap_or_default();
    let excerpt = &hit.excerpt;
    let end = excerpt.offset + excerpt.text.chars().count();
    let mut said = Vec::new();
    let known = passages.iter().any(|passage| {
        let to = passage.offset + passage.text.chars().count();
        passage.field == excerpt.field && passage.offset < end && excerpt.offset < to
    });
    if !known {
        let text = whole_words(&excerpt.text, excerpt.offset, words);
        said.push(around(text, words));
    }
    for passage in passages {
        let text = around(whole_words(&passage.text, passage.offset, words), words);
        let line = match &passage.heading {
            Some(heading) => format!("{heading}: {text}"),
            None => text,
        };
        if !said.contains(&line) {
            said.push(line);
        }
    }
    said
}

/// `clock` is this computer's, or a test's.
pub fn render(
    found: &Page,
    query: &str,
    limit: usize,
    clock: &Clock,
    out: &mut impl Write,
) -> io::Result<()> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut view = page(out);
    let count = match found.hits.len() {
        0 => "Nothing was found".to_owned(),
        1 => "1 document".into(),
        full if full >= limit => format!("The first {full} documents"),
        more => format!("{more} documents"),
    };
    let order = match found.order {
        _ if found.hits.is_empty() => "",
        Some(Order::Relevance) => ", best first",
        Some(Order::Newest) => ", newest first",
        _ => ", by path",
    };
    view.step(&format!("{count} about \u{201c}{query}\u{201d}{order}"))?;
    if let Some(reason) = &found.fallback {
        view.gap()?;
        view.mark(Mark::Warn, reason)?;
    }
    for hit in &found.hits {
        let changed = Stamp::parse(&hit.updated_at).map(|at| clock.say(at));
        let changed = changed.map_or(String::new(), |at| format!("changed {at}"));
        view.found(hit.reference.as_deref().unwrap_or(&hit.path), &changed)?;
        for line in lines(hit, &words) {
            view.say_marking(&line, &words)?;
        }
    }
    let Some(first) = found.hits.first() else {
        return view.foot("One of the words is enough. All documents: neosian memory view /");
    };
    let first = first.reference.as_deref().unwrap_or(&first.path);
    view.foot(&format!("Read one: neosian memory view {first}"))?;
    if let Some(cursor) = &found.next_cursor {
        view.quiet(
            0,
            &format!("The next ones: the same command with --cursor {cursor}"),
        )?;
    } else if found.hits.len() >= limit {
        view.quiet(0, "More: the same command with --limit 100")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_place_is_said_once_and_from_a_whole_word() {
        let hit = |passages: serde_json::Value| -> Hit {
            serde_json::from_value(serde_json::json!({
                "scope": "user:one", "path": "a", "version": 1, "created_at": "", "updated_at": "",
                "actor": null, "matched_fields": ["content"], "passages": passages,
                "excerpt": {"field": "content", "metadata_key": null, "offset": 40,
                    "text": "ording to the port 5433"},
            }))
            .unwrap()
        };
        let words = ["port".to_owned()];
        let passage = |offset: usize, text: &str| {
            serde_json::json!({"field": "content", "metadata_key": null, "offset": offset,
                "text": text, "heading": "Network"})
        };
        assert_eq!(
            lines(&hit(serde_json::json!(null)), &words),
            ["to the port 5433"]
        );
        let near = passage(50, "e port 5433 is open");
        let far = passage(900, "ports are closed");
        assert_eq!(
            lines(&hit(serde_json::json!([near, far, far])), &words),
            ["Network: port 5433 is open", "Network: ports are closed"]
        );
    }

    #[test]
    fn a_long_passage_is_cut_around_the_word() {
        let words = ["needle".to_owned()];
        assert_eq!(around("a\n\nshort  one", &words), "a short one");
        let long = format!("{}needle {}", "hay ".repeat(100), "straw ".repeat(100));
        let cut = around(&long, &words);
        assert!(
            cut.starts_with("\u{2026} hay ") && cut.ends_with(" straw \u{2026}"),
            "{cut}"
        );
        assert!(
            cut.contains("needle") && cut.chars().count() <= CUT + 4,
            "{cut}"
        );
        // Far behind letters that are longer in lower case, and with no space near.
        let grown = format!("{}needle tail", "\u{130}".repeat(400));
        assert!(around(&grown, &words).ends_with("needle tail"));
        assert!(around(&"x".repeat(500), &words).chars().count() <= CUT + 4);
        assert!(around(&"\u{130}".repeat(500), &words).chars().count() <= CUT + 4);
    }
}
