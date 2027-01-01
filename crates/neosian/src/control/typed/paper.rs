//! The screen in memory. `vt100` draws it; what it does not know of what these programs
//! write is turned into something it knows. Without that the picture is not the person's.

use vt100::{Parser, Screen};

const ESCAPE: u8 = 0x1b;
/// Nobody sets other tabs.
const TAB: u16 = 8;
/// A count is never longer.
const DIGITS: usize = 5;

/// The screen, and the beginning of a sequence that has not come whole.
#[derive(Default)]
pub struct Paper(pub Parser, Vec<u8>);

/// What stands at the beginning of some bytes.
enum Start {
    /// So many tabs on, or back, and how many bytes say so.
    Tabs(u16, bool, usize),
    /// It can still become one.
    Open,
    Other,
}

fn start(bytes: &[u8]) -> Start {
    let Some(rest) = bytes.strip_prefix(b"\x1b") else {
        return Start::Other;
    };
    let rest = match rest {
        [] => return Start::Open,
        [b'[', rest @ ..] => rest,
        _ => return Start::Other,
    };
    let digits = rest.iter().take_while(|one| one.is_ascii_digit()).count();
    if digits > DIGITS {
        return Start::Other;
    }
    // None at all is one.
    let count = match std::str::from_utf8(&rest[..digits]).map(str::parse::<u32>) {
        Ok(Ok(count)) => u16::try_from(count).unwrap_or(u16::MAX),
        _ => 1,
    };
    match rest.get(digits) {
        None => Start::Open,
        Some(b'Z') => Start::Tabs(count, false, digits + 3),
        Some(b'I') => Start::Tabs(count, true, digits + 3),
        Some(_) => Start::Other,
    }
}

impl Paper {
    pub fn screen(&self) -> &Screen {
        self.0.screen()
    }

    pub fn draw(&mut self, bytes: &[u8]) {
        let mut bytes = [&std::mem::take(&mut self.1), bytes].concat();
        let mut from = 0;
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at] != ESCAPE {
                at += 1;
                continue;
            }
            match start(&bytes[at..]) {
                Start::Tabs(count, on, length) => {
                    self.0.process(&bytes[from..at]);
                    self.tabs(count.max(1), on);
                    at += length;
                    from = at;
                }
                Start::Open => break,
                Start::Other => at += 1,
            }
        }
        self.0.process(&bytes[from..at]);
        self.1 = bytes.split_off(at);
    }

    fn tabs(&mut self, count: u16, on: bool) {
        let (_, width) = self.screen().size();
        let (_, now) = self.screen().cursor_position();
        let stop = if on {
            (now / TAB).saturating_add(count).saturating_mul(TAB)
        } else {
            now.div_ceil(TAB).saturating_sub(count) * TAB
        };
        // Columns are counted from one there.
        let column = stop.min(width.get() - 1) + 1;
        self.0.process(format!("\x1b[{column}G").as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(paper: &Paper, row: usize) -> String {
        let all = paper.screen().rows(0, 80).nth(row);
        all.unwrap_or_default().trim_end().to_owned()
    }

    /// What agy 1.6.7 wrote when `half a` was typed and taken back, in any pieces.
    #[test]
    fn a_field_is_empty_after_its_text_is_taken_back() {
        let typed =
            b"\x1b[?25lhalf a\x1b[K\n\n\x1b[67C\x1b[1K \x1b[32ma\x1b[m\x1b[2A\x1b[9Z\x1b[?25h";
        let back = b"\x1b[?25l\x1b[6D\x1b[K\x1b[?25h\x1b[?25l\r\n\n? for shortcuts\x1b[2A\x1b[13D";
        for size in [1, 2, 3, 7, 1_000] {
            let mut paper = Paper::default();
            paper.draw(b"> ");
            for piece in typed.chunks(size) {
                paper.draw(piece);
            }
            assert_eq!(first(&paper, 0), "> half a");
            assert_eq!(paper.screen().cursor_position(), (0, 8));
            for piece in back.chunks(size) {
                paper.draw(piece);
            }
            assert_eq!(first(&paper, 0), ">");
            assert!(first(&paper, 2).starts_with("? for shortcuts "));
        }
    }

    #[test]
    fn tabs_go_on_and_back_and_end_at_the_edge() {
        let mut paper = Paper::default();
        for (bytes, column) in [
            (&b"\x1b[2I"[..], 16),
            (b"abc\x1b[Z", 16),
            (b"\x1b[Z", 8),
            (b"\x1b[0Z", 0),
            (b"\x1b[3Z", 0),
            (b"\x1b[99I", 79),
            (b"\x1b[99999Z", 0),
        ] {
            paper.draw(bytes);
            assert_eq!(paper.screen().cursor_position(), (0, column));
        }
        // What only looks like one is left to the screen.
        paper.draw(b"\x1b[999999999Zx\x1b]0;a title\x07y\x1b");
        assert_eq!(first(&paper, 0), "xy              abc");
    }
}
