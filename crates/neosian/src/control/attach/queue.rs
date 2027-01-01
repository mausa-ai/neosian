//! What the person sent and the agent has not got. It waits here until the agent is
//! free, so the person can still send it into the work that runs, or take it back.

use std::io::{self, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use serde::Deserialize;
use serde_json::{Value, json};

use super::super::given;
use super::super::kept::PROMPT;
use super::super::signed::{Place, Verdict};
use super::super::words::command;
use super::page::Command;
use super::{Attached, put};

/// So many can wait. The page says it before.
const MANY: usize = 20;

#[derive(Deserialize)]
struct Prompt {
    text: String,
    #[serde(default)]
    files: Vec<given::File>,
}

/// Which one of those that wait the person means.
#[derive(Deserialize)]
struct Which {
    prompt: String,
}

/// What tells the page that one goes into the work.
fn goes(id: &str) -> String {
    json!({"kind": "now", "id": id}).to_string()
}

enum Files {
    Coming(Receiver<Option<Vec<given::Saved>>>),
    Here(Vec<given::Saved>),
}

/// A prompt that the agent gets once it is free, and after those before it.
pub(super) struct Waiting {
    id: String,
    text: String,
    files: Files,
    /// What the page shows of the files until they are here.
    named: Value,
    /// The person wants it in the work that runs.
    now: bool,
    /// The event that tells the page that it waits.
    shown: Option<u64>,
}

impl Waiting {
    fn is_here(&self) -> bool {
        matches!(self.files, Files::Here(_))
    }

    /// See whether its files have come. False when they never will.
    fn look(&mut self) -> bool {
        let Files::Coming(files) = &self.files else {
            return true;
        };
        match files.try_recv() {
            Ok(Some(saved)) => self.files = Files::Here(saved),
            Err(TryRecvError::Empty) => {}
            Ok(None) | Err(TryRecvError::Disconnected) => return false,
        }
        true
    }

    /// It goes nowhere. What is fetched for it goes as well, by whom still fetches it.
    fn let_go(self, home: &Path) -> String {
        let here = match self.files {
            Files::Here(saved) => !saved.is_empty(),
            Files::Coming(files) => files.try_recv().is_ok(),
        };
        if here {
            given::drop_of(home, &self.id);
        }
        self.id
    }
}

impl Attached<'_> {
    pub(super) fn refuse(&mut self, id: &str, why: &str) {
        let refused = json!({"kind": "refused", "id": id, "why": why});
        self.kept.take(&refused.to_string());
    }

    /// Nothing that waited counts any more. The page hears that as soon as this computer is
    /// on again: what is said before does not reach it.
    pub(super) fn let_go_of_waiting(&mut self) {
        let home = self.home;
        let waiting = std::mem::take(&mut self.waiting).into_iter();
        self.gone.extend(waiting.map(|one| one.let_go(home)));
        if self.switch.on {
            for id in std::mem::take(&mut self.gone) {
                self.refuse(&id, "over");
            }
        }
    }

    /// Whether something here still has to come or to go.
    pub(super) fn has_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The prompt that the agent gets now: one that is to go into its work, or the first
    /// once it is free.
    fn next(&self) -> Option<usize> {
        let now = self.waiting.iter().position(|one| one.now && one.is_here());
        let first = || self.waiting.front().is_some_and(Waiting::is_here);
        now.or_else(|| (!self.kept.is_busy() && first()).then_some(0))
    }

    /// Give the agent what it can take, and let the page know what waits.
    pub(super) fn hand_on(&mut self, out: &mut impl Write) -> io::Result<()> {
        let mut lost = vec![];
        self.waiting.retain_mut(|one| {
            let stays = one.look();
            if !stays {
                lost.push(one.id.clone());
            }
            stays
        });
        for id in lost {
            self.refuse(&id, "files");
        }
        while let Some(place) = self.next() {
            // It may have been turned off here since the person sent it.
            self.look();
            let Some(one) = self.waiting.remove(place) else {
                break;
            };
            self.give_agent(one, out)?;
        }
        if self.kept.is_busy() {
            // Long work pushes out what was said first. Then all of them are told anew, so
            // that a page which comes later has them, and in their order.
            let gone = |one: &Waiting| one.shown.is_some_and(|event| !self.kept.has(event));
            let anew = self.waiting.iter().any(gone);
            let all = self.waiting.iter_mut();
            for one in all.filter(|one| anew || one.shown.is_none()) {
                one.shown = Some(self.kept.waits(&one.id, &one.text, &one.named));
                if one.now {
                    self.kept.take(&goes(&one.id));
                }
            }
        }
        self.kept.hold(!self.waiting.is_empty());
        Ok(())
    }

    fn give_agent(&mut self, one: Waiting, out: &mut impl Write) -> io::Result<()> {
        let Waiting { id, text, now, .. } = one;
        let mut told = json!({"do": "prompt", "id": id, "text": text});
        if now && self.kept.is_busy() {
            told["now"] = json!(true);
        } else {
            self.kept.handed(&id);
        }
        if let Files::Here(saved) = one.files
            && !saved.is_empty()
        {
            told["text"] = json!(given::prompt(&text, &saved));
            let paths = |which: &dyn Fn(&given::Saved) -> bool| {
                let all = saved.iter().filter(|one| which(one));
                json!(all.map(|one| &one.path).collect::<Vec<_>>())
            };
            told["files"] = paths(&|_| true);
            told["pictures"] = paths(&given::Saved::is_picture);
            self.kept.gives(id, text, saved);
        }
        put(out, &told)
    }

    /// The person sends a prompt.
    pub(super) fn hear_prompt(
        &mut self,
        place: &Place,
        sent: &Command,
        out: &mut impl Write,
    ) -> io::Result<()> {
        let verdict = self.is_theirs(place, "prompt", sent);
        if verdict == Verdict::Refused {
            return Ok(());
        }
        let Some(body) = self.opened(place, "prompt", sent) else {
            return Ok(());
        };
        let Ok(Prompt { text, files }) = serde_json::from_str(&body) else {
            return Ok(());
        };
        if text.trim().is_empty() && files.is_empty() {
            return Ok(());
        }
        let why = match verdict {
            Verdict::Clock => Some("clock"),
            _ if text.chars().count() > PROMPT => Some("long"),
            _ if !given::fits(&files) => Some("files"),
            _ if self.waiting.len() >= MANY => Some("many"),
            _ => None,
        };
        if let Some(why) = why {
            self.refuse(&sent.id, why);
            return Ok(());
        }
        let named = files.iter().map(given::File::named).collect();
        let files = if files.is_empty() {
            Files::Here(vec![])
        } else {
            let (tell, told) = channel();
            let (home, id) = (self.home.to_path_buf(), sent.id.clone());
            // The page and the session go on meanwhile.
            std::thread::spawn(move || given::bring(&home, &id, &files, &tell));
            Files::Coming(told)
        };
        self.waiting.push_back(Waiting {
            id: sent.id.clone(),
            text,
            files,
            named,
            now: false,
            shown: None,
        });
        self.hand_on(out)
    }

    /// Where the prompt stands that the person means. One that the agent has is not here.
    fn place_of(&mut self, place: &Place, what: &str, sent: &Command) -> Option<usize> {
        if self.is_theirs(place, what, sent) != Verdict::Holds {
            return None;
        }
        let body = self.opened(place, what, sent)?;
        let Which { prompt } = serde_json::from_str(&body).ok()?;
        self.waiting.iter().position(|one| one.id == prompt)
    }

    /// The person wants one that waits in the work that runs, or not at all.
    pub(super) fn hear_of_waiting(
        &mut self,
        place: &Place,
        now: bool,
        sent: &Command,
        out: &mut impl Write,
    ) -> io::Result<()> {
        let Some(place) = self.place_of(place, if now { "now" } else { "back" }, sent) else {
            return Ok(());
        };
        if !now {
            if let Some(one) = self.waiting.remove(place) {
                let id = one.let_go(self.home);
                self.refuse(&id, "taken");
            }
            return self.hand_on(out);
        }
        let one = &mut self.waiting[place];
        // A command runs by itself and not in the work of another prompt.
        if one.now || command(&one.text).is_some() || !self.kept.takes_now() {
            return Ok(());
        }
        one.now = true;
        let goes = goes(&one.id);
        self.kept.take(&goes);
        self.hand_on(out)
    }
}
