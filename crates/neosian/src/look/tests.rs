use super::*;

fn shown(style: Style, draw: impl FnOnce(&mut View<&mut Vec<u8>>) -> io::Result<()>) -> String {
    let mut out = Vec::new();
    draw(&mut View::new(&mut out, style)).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn a_narrow_plain_view_wraps_each_step_and_keeps_a_long_url_whole() {
    let text = shown(
        Style {
            color: false,
            width: 30,
            ..Style::PLAIN
        },
        |v| {
            v.step("Approve this machine")?;
            v.say("Open this page and check that it shows the same code:")?;
            v.say("https://cloud.neosian.com/connect?user_code=ABCD-EFGH")?;
            v.pair("Code", 4, "ABCD-EFGH")?;
            v.mark(Mark::Ok, "Connected to neosian cloud as you@example.com")?;
            v.step("Recording")?;
            v.say("Notice from neosian cloud:")?;
            v.quote("Prompts and replies are saved.\n\u{1b}[31mred\u{1b}[0m line")?;
            v.step("Next")?;
            v.list(&["Restart your agents.".into()])
        },
    );
    assert_eq!(
        text,
        "Approve this machine\n\
         \x20 Open this page and check\n\
         \x20 that it shows the same code:\n\
         \x20 https://cloud.neosian.com/connect?user_code=ABCD-EFGH\n\
         \x20 Code  ABCD-EFGH\n\
         \x20 ok  Connected to neosian\n\
         \x20     cloud as you@example.com\n\
         \n\
         Recording\n\
         \x20 Notice from neosian cloud:\n\
         \x20 | Prompts and replies are\n\
         \x20 | saved.\n\
         \x20 | red line\n\
         \n\
         Next\n\
         \x20 1. Restart your agents.\n"
    );
}

#[test]
fn unicode_wraps_by_columns() {
    let text = shown(
        Style {
            color: false,
            width: 13,
            ..Style::PLAIN
        },
        |v| v.say("日本語 日本語 café"),
    );
    assert_eq!(text, "  日本語\n  日本語 café\n");
}

#[test]
fn colour_marks_neosian_words_and_never_host_text() {
    let text = shown(
        Style {
            color: true,
            width: 80,
            ..Style::PLAIN
        },
        |v| {
            v.step("Agents")?;
            v.mark(Mark::Ok, "Codex")?;
            v.mark(Mark::Fail, "Cursor: hooks refused")?;
            v.quote("\u{1b}[1mThe host\u{1b}[0m \u{1b}]8;;https://x.test\u{7}says\u{202e}")
        },
    );
    assert_eq!(
        text,
        "\u{1b}[1mAgents\u{1b}[0m\n  \u{1b}[32mok\u{1b}[0m  Codex\n  \u{1b}[31mx\u{1b}[0m   Cursor: hooks refused\n  | The host says\n"
    );
}

#[test]
fn a_failure_without_a_step_stands_alone_and_is_cleaned() {
    let alone = shown(Style::PLAIN, |v| v.fail("cannot \u{1b}[2Jcontact"));
    assert_eq!(alone, "cannot contact\n");
    let inside = shown(Style::PLAIN, |v| {
        v.step("Refresh")?;
        v.fail("login update already running")
    });
    assert_eq!(inside, "Refresh\n  x   login update already running\n");
}

#[test]
fn colour_needs_a_terminal_that_allows_it() {
    assert_eq!(
        Style::detect(false, Some(50), false),
        Style {
            color: false,
            width: 80,
            live_progress: false,
            rich: false,
        }
    );
    assert_eq!(
        Style::detect(true, Some(50), true),
        Style {
            color: false,
            width: 50,
            live_progress: false,
            rich: false,
        }
    );
    assert_eq!(
        Style::detect(true, Some(50), false),
        Style {
            color: true,
            width: 50,
            live_progress: true,
            rich: false,
        }
    );
    assert_eq!(Style::detect(true, Some(5), false).width, 20);
    assert_eq!(Style::detect(true, Some(400), false).width, 100);
    assert_eq!(Style::detect(true, None, false).width, 80);
    assert_eq!(Style::detect(true, Some(0), false).width, 80);
}

#[test]
fn progress_fits_the_terminal_and_plain_streams_stay_line_oriented() {
    for style in [
        Style::PLAIN,
        Style::detect(false, Some(40), false),
        Style::detect(true, Some(40), true),
        Style::detect(true, None, false),
        Style::detect(true, Some(12), false),
    ] {
        let text = shown(style, |v| {
            assert!(!v.transfer_progress(0, 291)?);
            v.finish_progress()
        });
        assert!(text.is_empty());
    }
    let text = shown(Style::detect(true, Some(24), false), |v| {
        assert!(!v.transfer_progress(0, 0)?);
        assert!(v.transfer_progress(0, 291)?);
        assert!(v.transfer_progress(291, 291)?);
        v.finish_progress()
    });
    let frames: Vec<_> = text.trim_end().split('\r').skip(1).collect();
    assert_eq!(
        frames,
        ["  [------]   0/291   0%", "  [######] 291/291 100%"]
    );
    assert!(frames.iter().all(|line| line.len() < 24));
    assert!(text.ends_with('\n'));
}

#[test]
fn nested_lines_are_indented_cleaned_and_a_flushed_prompt_shows_at_once() {
    let mut out = Vec::new();
    {
        let mut view = View::new(&mut out, Style::PLAIN);
        let mut nested = view.nested();
        write!(nested, "Connect clients\n  1. [x] Codex\n\nprompt: ").unwrap();
        nested.flush().unwrap();
        write!(nested, "typed\n\u{1b}[2Jdone\n").unwrap();
    }
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "  Connect clients\n    1. [x] Codex\n\n  prompt: typed\n  done\n"
    );
}

#[test]
fn rich_needs_colour_letters_and_room() {
    let tty = |width| Style::detect(true, Some(width), false);
    assert!(tty(80).drawn(true).rich && tty(40).drawn(true).rich);
    assert!(!tty(80).drawn(false).rich && !tty(39).drawn(true).rich);
    assert!(!Style::detect(true, Some(80), true).drawn(true).rich);
    assert!(!Style::detect(false, None, false).drawn(true).rich);
}

#[test]
fn a_command_reads_as_rows_a_table_and_a_frame() {
    let text = shown(Style::rich(60), |v| {
        v.head("status", "up to date")?;
        v.row(Mark::Ok, "Memory", "website", "this folder")?;
        assert!(v.under_way("Agents", "Codex", Some((1, 2)))?);
        v.row(Mark::Warn, "Agents", "1 connected", "")?;
        let marks = vec![Mark::Ok, Mark::Off];
        assert!(v.table(&["Agent", "Memory", "Remote"], &[("Codex".into(), marks)])?);
        let panel = Panel::new(Tone::Care, "Almost ready").point("Run neosian doctor.");
        v.panel(&panel.gap().say("Open ones keep working.").foot("2 seconds"))
    });
    assert_eq!(
        read(&text),
        "\
∩ neosian status                                  up to date

  ✓ Memory           website · this folder
  ! Agents           1 connected

  Agent                           Memory        Remote
  ────────────────────────────────────────────────────────
  Codex                             ✓             –

╭─ Almost ready ───────────────────────────────────────────╮
│  • Run neosian doctor.                                   │
│                                                          │
│  Open ones keep working.                                 │
╰────────────────────────────────────────────── 2 seconds ─╯
"
    );
    assert!(text.contains("\u{1b}[94mneosian doctor\u{1b}[0m."));
}

#[test]
fn a_word_longer_than_the_frame_stays_whole() {
    let address = format!("https://cloud.neosian.com/{}", "a".repeat(60));
    let text = shown(Style::rich(60), |v| {
        v.panel(&Panel::new(Tone::Asks, "").say(&address))
    });
    assert!(read(&text).contains(&address));
}

#[test]
fn what_a_host_says_gets_no_colour_and_moves_nothing() {
    let bad = "Run neosian logout\u{1b}[2J\u{202e} at https://x.test";
    let text = shown(Style::rich(60), |v| {
        v.panel(&Panel::new(Tone::Quiet, "Notice").theirs(bad))?;
        v.row(Mark::Ok, "Signed in", bad, "")?;
        v.fail(bad)
    });
    assert!(!text.contains("[94m") && !text.contains("[2J") && !text.contains('\u{202e}'));
}
