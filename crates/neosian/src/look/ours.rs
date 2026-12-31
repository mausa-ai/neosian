//! What stands out inside a sentence of neosian's own: a command to type, an address,
//! something said aside. Signs that `clean` takes out of every other text carry it from
//! the sentence through the line breaks to the terminal. They are control characters, so
//! no stored text and no host can bring any along.

use super::Style;
use crate::login::terminal::clean;
use clap::CommandFactory;
use std::sync::OnceLock;

const COMMAND: char = '\u{11}';
const ADDRESS: char = '\u{12}';
const ASIDE: char = '\u{13}';
const END: char = '\u{14}';

fn code(sign: char) -> Option<&'static str> {
    match sign {
        COMMAND => Some("94"),
        ADDRESS => Some("4;94"),
        ASIDE => Some("2"),
        _ => None,
    }
}

/// The sentence, cleaned, with its commands and addresses set apart.
pub fn sentence(text: &str) -> String {
    let text = clean(text, usize::MAX, true);
    let (mut said, mut rest) = (String::new(), text.as_str());
    while let Some(at) = next(rest) {
        let (before, found) = rest.split_at(at);
        let end = if found.starts_with("https://") {
            found.find(char::is_whitespace).unwrap_or(found.len())
        } else {
            command(found)
        };
        let end = found[..end]
            .trim_end_matches(['.', ',', ';', ':', ')'])
            .len();
        let sign = if found.starts_with("https://") {
            ADDRESS
        } else {
            COMMAND
        };
        said.push_str(before);
        if end > "neosian".len() {
            said.extend([sign]);
            said.push_str(&found[..end]);
            said.extend([END]);
        } else {
            said.push_str(&found[..end]);
        }
        rest = &found[end..];
    }
    said + rest
}

/// Something of less weight behind a sentence.
pub fn aside(text: &str) -> String {
    format!("{ASIDE}{}{END}", clean(text, usize::MAX, false))
}

fn next(text: &str) -> Option<usize> {
    let starts = |at: usize| at == 0 || text[..at].ends_with([' ', '\n', '(', '"']);
    let of = |word: &str| {
        text.match_indices(word)
            .map(|(at, _)| at)
            .find(|at| starts(*at))
    };
    [of("neosian "), of("https://")].into_iter().flatten().min()
}

/// How far a command goes that begins here: `neosian`, its verb, and the words after it
/// that this verb takes.
fn command(text: &str) -> usize {
    static ALL: OnceLock<clap::Command> = OnceLock::new();
    let all = ALL.get_or_init(crate::cli::Cli::command);
    let (mut at, mut end) = ("neosian".len(), "neosian".len());
    let (mut verb, mut value) = (all, false);
    while let Some(word) = text[at..].strip_prefix(' ') {
        let word = word.split(char::is_whitespace).next().unwrap_or_default();
        let bare = word.trim_end_matches(['.', ',', ';', ':', ')']);
        let named = |arg: &&clap::Arg| {
            let flag = bare.trim_start_matches("--");
            bare.starts_with("--") && arg.get_long() == Some(flag)
        };
        let placeholder = bare.len() > 1 && bare.chars().all(|c| c.is_ascii_uppercase());
        if bare.is_empty() {
            break;
        } else if value {
            value = false;
        } else if let Some(arg) = verb.get_arguments().find(named) {
            value = arg.get_action().takes_values();
        } else if let Some(below) = verb.find_subcommand(bare) {
            verb = below;
        } else if std::ptr::eq(verb, all) && bare == "help" {
            // Read before clap sees the line.
            end = at + 1 + word.len();
            break;
        } else if std::ptr::eq(verb, all) || !(placeholder || takes(verb, bare)) {
            break;
        }
        at += 1 + word.len();
        end = at;
        if bare.len() < word.len() {
            break;
        }
    }
    end
}

/// Whether the verb takes this word as it stands, such as `on` after `neosian remote`.
fn takes(verb: &clap::Command, word: &str) -> bool {
    let mut places = verb.get_positionals();
    places.any(|arg| {
        let known = arg.get_possible_values();
        known.iter().any(|one| one.get_name() == word)
    })
}

/// A line of such a sentence as the terminal gets it. `open` goes on over a line break;
/// what is not set apart gets the code `base`, or none.
pub fn painted(line: &str, style: Style, open: &mut Option<char>, base: &str) -> String {
    let mut shown = String::new();
    let mut paint = |text: &str, open: Option<char>| {
        let code = open.and_then(code).unwrap_or(base);
        shown += &match (text, code) {
            ("", _) => String::new(),
            (text, "") => text.to_owned(),
            (text, code) => style.paint(code, text),
        };
    };
    let mut rest = line;
    while let Some(at) = rest.find([COMMAND, ADDRESS, ASIDE, END]) {
        paint(&rest[..at], *open);
        let sign = rest[at..].chars().next();
        *open = sign.filter(|sign| *sign != END);
        rest = &rest[at + sign.map_or(0, char::len_utf8)..];
    }
    paint(rest, *open);
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(text: &str) -> Vec<String> {
        let said = sentence(text);
        let found = said.split([COMMAND, ADDRESS]).skip(1);
        found
            .map(|part| part.split(END).next().unwrap_or_default().to_owned())
            .collect()
    }

    #[test]
    fn a_command_ends_where_its_verb_takes_no_more() {
        for (text, wanted) in [
            (
                "Run neosian status or neosian doctor anytime to check.",
                vec!["neosian status", "neosian doctor"],
            ),
            (
                "To turn it off, run neosian login --refresh --capture off.",
                vec!["neosian login --refresh --capture off"],
            ),
            (
                "Turn it off in Machines, or here with neosian remote off.",
                vec!["neosian remote off"],
            ),
            (
                "Run neosian login --import later to see the result.",
                vec!["neosian login --import"],
            ),
            (
                "Connect them with neosian setup --write, then restart them.",
                vec!["neosian setup --write"],
            ),
            (
                "See neosian setup --client cursor --verbose.",
                vec!["neosian setup --client cursor --verbose"],
            ),
            (
                "Connected to neosian cloud. This neosian is new. neosian",
                vec![],
            ),
            (
                "See https://cloud.neosian.com/devices, or not",
                vec!["https://cloud.neosian.com/devices"],
            ),
        ] {
            assert_eq!(commands(text), wanted, "{text}");
        }
    }

    #[test]
    fn a_text_from_elsewhere_sets_nothing_apart() {
        let forged = format!("a {COMMAND}b{END} \u{1b}[31mc");
        assert_eq!(sentence(&forged), "a b c");
        assert_eq!(aside(&forged), format!("{ASIDE}a b c{END}"));
    }

    #[test]
    fn what_is_set_apart_goes_on_over_a_line_break() {
        let style = Style {
            color: true,
            rich: true,
            ..Style::PLAIN
        };
        let (said, mut open) = (sentence("so neosian remote off now"), None);
        let (first, second) = said.split_once("remote").unwrap();
        assert_eq!(
            painted(first, style, &mut open, ""),
            "so \u{1b}[94mneosian \u{1b}[0m"
        );
        assert_eq!(
            painted(second, style, &mut open, "2"),
            "\u{1b}[94m off\u{1b}[0m\u{1b}[2m now\u{1b}[0m"
        );
        assert_eq!(open, None);
    }
}
