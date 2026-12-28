use super::*;

/// The list after these keys, and how it was drawn last.
fn after(ticked: &[bool], pressed: &[Key]) -> (Option<Vec<usize>>, Vec<String>) {
    let list = List {
        labels: &["Claude Code", "Codex", "Cursor"],
        ticked: ticked.to_vec(),
        at: 0,
    };
    let (mut pressed, mut last) = (pressed.iter().cloned(), Vec::new());
    let read = || pressed.next().ok_or(io::ErrorKind::UnexpectedEof.into());
    let answer = keys(list, read, |rows| {
        last = rows.to_vec();
        Ok(())
    });
    (answer.unwrap(), last)
}

#[test]
fn arrows_and_space_tick_the_line_they_stand_on() {
    let all = [true; 3];
    let (picked, shown) = after(&all, &[Key::ArrowDown, Key::Char(' '), Key::Enter]);
    assert_eq!(picked, Some(vec![0, 2]));
    let left = [
        "    1. [x] Claude Code",
        "    2. [ ] Codex",
        "    3. [x] Cursor",
    ];
    assert_eq!(shown, left, "what stays has no cursor and no keys");
    // Space and then Enter unticks the first; it used to connect all of them.
    let (picked, _) = after(&all, &[Key::Char(' '), Key::Enter]);
    assert_eq!(picked, Some(vec![1, 2]));
    // Up from the first is the last, and down from there the first again.
    let round = [
        Key::ArrowUp,
        Key::Char(' '),
        Key::ArrowDown,
        Key::Char(' '),
        Key::Enter,
    ];
    assert_eq!(after(&all, &round).0, Some(vec![1]));
    // A number stands for its line; one without a line, or another key, for nothing.
    let typed = "29x\t"
        .chars()
        .map(Key::Char)
        .chain([Key::Home, Key::Enter]);
    assert_eq!(after(&all, &typed.collect::<Vec<_>>()).0, Some(vec![0, 2]));
    let (picked, _) = after(&[true, false, true], &[Key::Enter]);
    assert_eq!(picked, Some(vec![0, 2]), "an unticked line starts unticked");
}

#[test]
fn leaving_the_list_connects_nothing() {
    for key in [Key::Escape, Key::CtrlC, Key::Char('q'), Key::Char('\u{4}')] {
        let (picked, shown) = after(&[true; 3], &[Key::Char(' '), key]);
        assert_eq!(picked, None);
        assert_eq!(shown[0], "  > 1. [ ] Claude Code");
        assert_eq!(shown[3], KEYS);
    }
}

#[test]
fn typed_numbers_are_a_set_and_only_an_empty_line_confirms() {
    let typed = |labels: &[&str], text: &str| {
        let mut shown = Vec::new();
        let ticked = vec![true; labels.len()];
        let answer = select(labels, ticked, &mut text.as_bytes(), &mut shown).unwrap();
        (answer, String::from_utf8(shown).unwrap())
    };
    assert_eq!(typed(&["a", "b"], "1,1\n\n").0, Some(vec![1]));
    assert_eq!(typed(&["a", "b"], "1 2\r\n\r\n").0, Some(vec![]));
    assert_eq!(typed(&["a"], "9\nq\n").0, None);
    assert_eq!(typed(&["a"], "").0, None);
    for unclear in [" \n", "\x1b[B\n", ",\n", "0\n"] {
        let (picked, shown) = typed(&["a"], &format!("{unclear}q\n"));
        assert_eq!(picked, None, "{unclear:?} is no answer");
        assert!(shown.contains("Enter numbers from the list."));
    }
}

#[test]
fn an_agent_left_unticked_stays_so_until_it_is_connected() {
    let home = std::env::temp_dir().join(format!("neosian-ticks-{}", uuid::Uuid::new_v4()));
    let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let keep = |offered: &[&str], connected: &[&str]| {
        remember(&home, &names(offered), &names(connected)).unwrap();
        unticked(&home)
    };
    assert!(keep(&["codex", "pi"], &["codex", "pi"]).is_empty());
    assert!(!home.exists(), "nothing to remember writes nothing");
    assert_eq!(
        keep(&["codex", "cursor", "pi"], &["codex"]),
        ["cursor", "pi"]
    );
    // Cursor was not on the list this time: it stays as it was.
    assert_eq!(keep(&["codex", "pi"], &["pi"]), ["codex", "cursor"]);
    assert_eq!(keep(&[], &["cursor"]), ["codex"], "named by --client");
    assert!(keep(&["codex"], &["codex"]).is_empty());
    std::fs::remove_dir_all(home).unwrap();
}
