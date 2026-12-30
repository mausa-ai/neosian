//! What a client says about its session while it listens: that it was used, and
//! whether it works, waits for its person or is idle.

use std::cell::{Cell, RefCell};
use std::io::{self, BufRead};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use super::session::parent;

/// What a session does, in the words the host takes.
pub const WORKING: &str = "working";
pub const IDLE: &str = "idle";
const STATES: [&str; 3] = [WORKING, "waiting", IDLE];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Used,
    Does(&'static str),
    /// Where its client writes the conversation down.
    Transcript(PathBuf),
}

/// Standard input as the sign of use: a word for what the session does, where its
/// transcript is, or any other line when it was used, and its end.
pub fn lines() -> Receiver<Said> {
    let (tell, told) = channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { return };
            if tell.send(said(&line)).is_err() {
                return;
            }
        }
    });
    told
}

fn said(line: &str) -> Said {
    if let Some(path) = line.trim_end().strip_prefix("transcript ") {
        return Said::Transcript(path.into());
    }
    let state = STATES.into_iter().find(|state| *state == line.trim());
    state.map_or(Said::Used, Said::Does)
}

/// What ends a wait from outside, and what is heard of the session on the way.
pub struct Outside<'a> {
    pub input: Option<&'a Receiver<Said>>,
    /// The program that started this.
    pub starter: Option<u32>,
    /// What the session does now: said again on every connection.
    pub does: Cell<Option<&'static str>>,
    /// The sessions it goes on from: also said on every connection.
    pub before: RefCell<Vec<String>>,
}

/// What was heard since the last look.
#[derive(Default)]
pub struct News {
    pub over: bool,
    pub used: bool,
    /// It does something else than before.
    pub changed: bool,
    pub transcript: Option<PathBuf>,
}

impl Outside<'_> {
    pub fn news(&self) -> News {
        let mut news = News {
            over: self.starter.is_some_and(|starter| parent() != starter),
            ..News::default()
        };
        let before = self.does.get();
        while let Some(input) = self.input {
            match input.try_recv() {
                Ok(Said::Used) => news.used = true,
                Ok(Said::Does(state)) => self.does.set(Some(state)),
                Ok(Said::Transcript(path)) => news.transcript = Some(path),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    news.over = true;
                    break;
                }
            }
        }
        news.changed = self.does.get() != before;
        news
    }
}

#[cfg(test)]
mod tests {
    use super::{Outside, Said, said};
    use std::cell::{Cell, RefCell};
    use std::sync::mpsc::channel;

    #[test]
    fn a_line_says_what_the_session_does_or_that_it_was_used() {
        assert_eq!(said("waiting\r"), Said::Does("waiting"));
        // What an older client writes, and what a later one may.
        assert_eq!((said(""), said("asleep")), (Said::Used, Said::Used));
        let path = Said::Transcript("/a b/c.jsonl".into());
        assert_eq!(said("transcript /a b/c.jsonl\r"), path);
    }

    #[test]
    fn only_the_last_state_counts_and_the_end_is_heard() {
        let (tell, told) = channel();
        let outside = Outside {
            input: Some(&told),
            starter: None,
            does: Cell::new(Some("idle")),
            before: RefCell::default(),
        };
        for one in [Said::Used, Said::Does("working"), Said::Does("idle")] {
            tell.send(one).unwrap();
        }
        let news = outside.news();
        assert!(news.used && !news.changed && !news.over);
        tell.send(Said::Does("waiting")).unwrap();
        drop(tell);
        let news = outside.news();
        assert!(news.changed && news.over && !news.used);
        assert_eq!(outside.does.get(), Some("waiting"));
    }
}
