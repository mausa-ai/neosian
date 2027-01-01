//! The screens in `screens/` are real ones of Vibe 3.2.10 and agy 1.6.7, kept on
//! 2027-01-01 from a window of 110 by 44. Only the folder and the address were changed.

use super::*;

macro_rules! screen {
    ($name:literal) => {
        drawn(include_str!(concat!("screens/", $name, ".txt")))
    };
}

fn drawn(text: &str) -> Picture {
    Picture {
        rows: text.lines().map(str::to_owned).collect(),
        pastes: true,
    }
}

fn field(text: &str, works: bool) -> Foot {
    Foot::Field {
        text: text.into(),
        works,
        stops: works,
    }
}

fn asks(kind: Kind, picture: &Picture) -> Dialog {
    match kind.foot(picture) {
        Foot::Asks(dialog) => dialog,
        other => panic!("{other:?}"),
    }
}

fn lines(count: usize) -> String {
    let all = (1..=count).map(|one| format!("Line {one} of what the person wrote"));
    all.collect::<Vec<_>>().join("\n")
}

fn words(count: usize) -> String {
    let all = (0..count).map(|one| format!("word{one}"));
    all.collect::<Vec<_>>().join(" ")
}

const RAN: &str = "sleep 20 && echo one";

#[test]
fn an_empty_field_is_known_at_rest_and_at_work() {
    assert_eq!(Kind::Vibe.foot(&screen!("vibe-empty")), field("", false));
    assert_eq!(Kind::Vibe.foot(&screen!("vibe-works")), field("", true));
    assert_eq!(Kind::Vibe.foot(&screen!("vibe-stopped")), field("", false));
    // It says there itself how it works.
    assert_eq!(Kind::Agy.foot(&screen!("agy-empty")), field("", false));
    assert_eq!(Kind::Agy.foot(&screen!("agy-works")), field("", true));
    assert_eq!(Kind::Agy.foot(&screen!("agy-stopped")), field("", false));
}

#[test]
fn work_that_was_left_running_is_no_part_of_the_field() {
    let wanted = "Now run exactly this second shell command and nothing else: sleep 1 && echo four";
    assert_eq!(Kind::Agy.foot(&screen!("agy-tasks")), field("", false));
    assert_eq!(Kind::Agy.foot(&screen!("agy-tasks-works")), field("", true));
    let text = Kind::Agy.foot(&screen!("agy-tasks-text"));
    assert_eq!(text, field(wanted, false));
    assert!(Kind::Agy.holds(wanted, wanted));
    let dialog = asks(Kind::Agy, &screen!("agy-tasks-asks"));
    let about = |command: &str| About::Command(command.into());
    let key = Kind::Agy.yes(&dialog, &about("sleep 1 && echo four"), "");
    assert_eq!(key, Some('1'));
    assert_eq!(
        Kind::Agy.yes(&dialog, &about("sleep 60 && echo three"), ""),
        None
    );
    // Anything else there is not known.
    let mut other = screen!("agy-tasks");
    let row = other.rows.iter_mut().rfind(|row| row.contains("● ["));
    *row.unwrap() = "  Save what you typed?".into();
    assert_eq!(Kind::Agy.foot(&other), Foot::Unknown);
}

#[test]
fn what_was_pasted_is_found_in_the_field() {
    let all = [
        (Kind::Vibe, screen!("vibe-command"), "/help ".to_owned()),
        (Kind::Vibe, screen!("vibe-lines"), lines(3)),
        (Kind::Vibe, screen!("vibe-nine"), lines(9)),
        (Kind::Vibe, screen!("vibe-wrapped"), words(60)),
        (Kind::Vibe, screen!("vibe-many"), lines(40)),
        (Kind::Vibe, screen!("vibe-long"), words(900)),
        (Kind::Agy, screen!("agy-command"), "/help ".to_owned()),
        (Kind::Agy, screen!("agy-lines"), lines(3)),
        (Kind::Agy, screen!("agy-nine"), lines(9)),
        (Kind::Agy, screen!("agy-wrapped"), words(60)),
        (Kind::Agy, screen!("agy-many"), lines(40)),
        (Kind::Agy, screen!("agy-long"), words(900)),
    ];
    for (kind, picture, wanted) in &all {
        let Foot::Field {
            text, works: false, ..
        } = kind.foot(picture)
        else {
            panic!("no field for {wanted}");
        };
        assert!(kind.holds(&text, wanted), "{kind:?} {text}");
        assert!(!kind.holds(&text, "something else"), "{kind:?} {text}");
        // A long one is only counted there, and the count has to fit.
        let other = [lines(42), words(901)];
        let counted = text.starts_with('[');
        assert!(!counted || !other.iter().any(|one| kind.holds(&text, one)));
    }
    assert!(!Kind::Vibe.holds("", "anything"));
}

#[test]
fn a_list_that_is_open_takes_no_keys_of_neosian() {
    // The field holds the sign of a command, so it is not empty.
    assert_eq!(Kind::Vibe.foot(&screen!("vibe-menu")), field("/", false));
    assert_eq!(Kind::Agy.foot(&screen!("agy-menu")), Foot::Unknown);
}

#[test]
fn a_question_is_allowed_once_and_only_for_what_it_shows() {
    let all = [
        (Kind::Vibe, screen!("vibe-asks")),
        (Kind::Agy, screen!("agy-asks")),
    ];
    for (kind, picture) in &all {
        let dialog = asks(*kind, picture);
        let yes = |command: &str| kind.yes(&dialog, &About::Command(command.into()), "");
        assert_eq!(dialog.options.len(), 4);
        assert_eq!(yes(RAN), Some('1'));
        assert_eq!(yes("sleep 20"), None);
        assert_eq!(yes("echo one"), None);
        assert_eq!(yes("sleep 20 && echo one && rm x"), None);
        assert_eq!(yes("sleep  20 && echo one"), None);
        assert_eq!(yes(""), None);
        assert_eq!(kind.yes(&dialog, &About::Other, ""), None);
        assert_eq!(kind.yes(&dialog, &About::File(RAN.into()), ""), None);
    }
}

/// A box of Vibe with these rows, above its last row.
fn boxed(rows: &[&str]) -> Picture {
    let line = "─".repeat(70);
    let rows = rows.iter().map(|row| format!("│ {row:<69}│\n"));
    let rows = rows.collect::<String>();
    drawn(&format!(
        "> do it\n⠉⠁ Editing file… (5s ↓385)\n┌{line}┐\n{rows}└{line}┘\n/home/ada/demo   1%\n"
    ))
}

const KEYS: &str = "↑↓/jk navigate  Enter select  Esc reject";

#[test]
fn a_change_of_a_file_is_known_by_the_file() {
    let whole = "/home/ada/demo/note.txt";
    let seen = |row: &str, path: &str| {
        let rows = [
            "Permission for the file_system.edit tool",
            row.lines().next().unwrap(),
            row.lines().nth(1).unwrap_or(""),
            "   2 - beta",
            "   2 + gamma",
            "",
            "  1. Allow once",
            "  2. Allow for remainder of this session (edits inside this workspace)",
            "  3. Deny",
            "",
            KEYS,
        ];
        let dialog = asks(Kind::Vibe, &boxed(&rows));
        Kind::Vibe.yes(&dialog, &About::File(path.into()), "")
    };
    assert_eq!(seen("File: /home/ada/demo/note.txt", whole), Some('1'));
    assert_eq!(seen("File: note.txt", whole), Some('1'));
    // What is to be written there can name other files.
    assert_eq!(seen("File: a.txt\nFile: note.txt", whole), None);
    assert_eq!(
        seen("Resolved path: /home/ada/demo/note.txt", whole),
        Some('1')
    );
    assert_eq!(seen("File: ote.txt", whole), None);
    assert_eq!(seen("File: ../demo/note.txt", whole), None);
    assert_eq!(seen("File: /home/ada/demo/other.txt", whole), None);
}

#[test]
fn what_cannot_be_read_whole_can_only_be_refused() {
    let tiny = [
        "Enlarge terminal to review command, or Deny",
        "  1. Deny",
        "Esc reject",
    ];
    let dialog = asks(Kind::Vibe, &boxed(&tiny));
    let yes = |dialog: &Dialog, command: &str| {
        Kind::Vibe.yes(dialog, &About::Command(command.into()), "")
    };
    assert_eq!(yes(&dialog, "ls"), None);

    // A long command that scrolls inside the box.
    let part = ["line 7", "line 8", "  1. Allow once", "  2. Deny", "", KEYS];
    let dialog = asks(Kind::Vibe, &boxed(&part));
    assert_eq!(yes(&dialog, "line 6\nline 7\nline 8"), None);
    // What is above it cannot be seen.
    assert_eq!(yes(&dialog, "line 7\nline 8"), None);
}

#[test]
fn a_question_about_more_than_the_command_can_only_be_refused() {
    let asks = |rows: &[&str], more: bool| {
        let mut all = vec!["Allow Vibe to run this command?"];
        all.extend(rows);
        let long = "  2. Allow for remainder of this session";
        all.extend(["", "  1. Allow once"]);
        all.extend(more.then_some(long));
        all.extend([if more { "  3. Deny" } else { "  2. Deny" }, "", KEYS]);
        let dialog = asks(Kind::Vibe, &boxed(&all));
        Kind::Vibe.yes(
            &dialog,
            &About::Command("git status\ngit log".into()),
            "Look",
        )
    };
    let all = ["git status", "git log"];
    assert_eq!(asks(&all, false), Some('1'));
    assert_eq!(asks(&["Look", all[0], all[1]], false), Some('1'));
    let own = ["git status *", "git log *", "Outside workspace: /etc"];
    assert_eq!(asks(&[&all[..], &own].concat(), true), Some('1'));
    // Without a longer grant nothing of Vibe stands there.
    assert_eq!(asks(&[&all[..], &own].concat(), false), None);
    assert_eq!(asks(&[&all[..], &["rm -r x"]].concat(), true), None);
    assert_eq!(asks(&["rm -r x", all[0], all[1]], true), None);
}

#[test]
fn a_command_that_looks_like_the_question_of_antigravity_changes_nothing() {
    let across = "─".repeat(70);
    let seen = |rows: &str| {
        let text = format!(
            "Command\n{across}\nRequesting permission for:\n{rows}\nRun this command?\n\
             > 1. Yes, run command\n  2. Yes, and always allow\n  3. No, cancel\n\n\
             \x20 ↑/↓ navigate · tab amend\nesc to cancel"
        );
        let dialog = asks(Kind::Agy, &drawn(&text));
        Kind::Agy.yes(&dialog, &About::Command("ls".into()), "")
    };
    assert_eq!(seen("   ls"), Some('1'));
    assert_eq!(seen("   rm x\n   ls"), None);
    assert_eq!(seen("   ls\n   rm x"), None);
    let within = format!("   rm x\n   {across}\n   Requesting permission for:\n   ls");
    assert_eq!(seen(&within), None);
}

#[test]
fn a_command_that_looks_like_the_options_changes_nothing() {
    let command = "echo '\n1. Allow once\n2. Deny\n'";
    let rows = [
        "Allow Vibe to run this command?",
        "echo '",
        "1. Allow once",
        "2. Deny",
        "'",
        "",
        "  1. Deny",
        "",
        KEYS,
    ];
    let dialog = asks(Kind::Vibe, &boxed(&rows));
    assert_eq!(dialog.options, [('1', "Deny".to_owned())]);
    assert_eq!(
        Kind::Vibe.yes(&dialog, &About::Command(command.into()), ""),
        None
    );
}

#[test]
fn another_box_or_another_screen_is_not_known() {
    let offer = [
        "Update Vibe?",
        "  1. Update now",
        "  2. Later",
        "",
        "Enter select",
    ];
    assert_eq!(Kind::Vibe.foot(&boxed(&offer)), Foot::Unknown);
    let question = [
        "Which one?",
        "  1. This",
        "  2. That",
        "",
        "Enter select  Esc cancel",
    ];
    assert_eq!(Kind::Vibe.foot(&boxed(&question)), Foot::Unknown);
    for kind in [Kind::Vibe, Kind::Agy] {
        assert_eq!(kind.foot(&drawn("")), Foot::Unknown);
        assert_eq!(kind.foot(&drawn("$ ls\nnote.txt\n$")), Foot::Unknown);
    }
    // One program's looks are not the other's.
    assert_eq!(Kind::Agy.foot(&screen!("vibe-asks")), Foot::Unknown);
    assert_eq!(Kind::Vibe.foot(&screen!("agy-asks")), Foot::Unknown);
}
