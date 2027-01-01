//! What a page sends to an open session, and what it is given of it. Each thing was
//! signed by a browser that the person let in, or it goes nowhere.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

use serde::Deserialize;
use serde_json::json;

use super::super::given;
use super::super::kept::{Given, PROMPT, Size};
use super::super::signed::{Place, Signed, Verdict};
use super::super::words::say;
use super::{Asked, Attached, Frame, PATIENCE, put};
use crate::chat::socket::Socket;

#[derive(Deserialize)]
pub(super) struct Command {
    id: String,
    #[serde(default)]
    body: String,
    #[serde(flatten)]
    signed: Signed,
}

/// As many as wait at a time; a page asks again for what it did not get.
const WAITING: usize = 400;

#[derive(Deserialize)]
pub(super) struct See {
    watch: String,
    run: String,
    picture: String,
    size: Size,
    #[serde(flatten)]
    signed: Signed,
}

#[derive(Deserialize)]
struct Prompt {
    text: String,
    #[serde(default)]
    files: Vec<given::File>,
}

/// A prompt that the agent gets once its files are here, and after those before it.
pub(super) struct Waiting {
    id: String,
    text: String,
    files: Option<Receiver<Option<Vec<given::Saved>>>>,
}

impl Waiting {
    /// It goes nowhere. What is fetched for it goes as well, by whom still fetches it.
    fn let_go(self, home: &Path) -> String {
        if self.files.is_some_and(|files| files.try_recv().is_ok()) {
            given::drop_of(home, &self.id);
        }
        self.id
    }
}

#[derive(Deserialize)]
struct Answer {
    ask: String,
    /// Which question the page showed: the hash of all it was given of it.
    of: String,
    allow: bool,
    #[serde(default)]
    answers: Option<BTreeMap<String, String>>,
}

impl Attached<'_> {
    /// Whether the person sent this, from a browser they let in, for this session as it is
    /// now, and for the first time.
    fn is_theirs(&mut self, place: &Place, what: &str, sent: &Command) -> Verdict {
        // It may have been turned off here since the last look.
        self.look();
        if !self.ready {
            return Verdict::Refused;
        }
        let parts = [&*self.name, &self.kept.run, &sent.id, &sent.body];
        let verdict = place.commands(&self.switch.signer, &sent.signed, what, &parts);
        if verdict != Verdict::Refused && !self.kept.is_new(&sent.id) {
            return Verdict::Refused;
        }
        verdict
    }

    fn refuse(&mut self, id: &str, why: &str) {
        let refused = json!({"kind": "refused", "id": id, "why": why});
        self.kept.take(&refused.to_string());
    }

    /// What waited for its files does not count any more. The page hears that as soon as
    /// this computer is on again: what is said before does not reach it.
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

    /// The agent gets the prompts in the order in which they were sent, each with its
    /// files.
    pub(super) fn hand_on(&mut self, out: &mut impl Write) -> io::Result<()> {
        while let Some(first) = self.waiting.front() {
            let came = first.files.as_ref().map(Receiver::try_recv);
            if came.is_some() && !matches!(came, Some(Err(TryRecvError::Empty))) {
                // It may have been turned off here while they came.
                let id = first.id.clone();
                self.look();
                if self.waiting.is_empty() {
                    given::drop_of(self.home, &id);
                    break;
                }
            }
            let saved = match came {
                None => vec![],
                Some(Ok(Some(saved))) => saved,
                Some(Err(TryRecvError::Empty)) => break,
                Some(Ok(None) | Err(TryRecvError::Disconnected)) => {
                    if let Some(first) = self.waiting.pop_front() {
                        self.refuse(&first.id, "files");
                    }
                    continue;
                }
            };
            let Some(Waiting { id, text, .. }) = self.waiting.pop_front() else {
                break;
            };
            let mut told = json!({"do": "prompt", "id": id, "text": text});
            if !saved.is_empty() {
                told["text"] = json!(given::prompt(&text, &saved));
                let paths = |which: &dyn Fn(&given::Saved) -> bool| {
                    let all = saved.iter().filter(|one| which(one));
                    json!(all.map(|one| &one.path).collect::<Vec<_>>())
                };
                told["files"] = paths(&|_| true);
                told["pictures"] = paths(&given::Saved::is_picture);
                self.kept.gives(id, text, saved);
            }
            put(out, &told)?;
        }
        Ok(())
    }

    /// What a page sent: it goes to the session's plugin, or nowhere.
    pub(super) fn hear_page(
        &mut self,
        place: &Place,
        frame: Frame,
        out: &mut impl Write,
    ) -> io::Result<()> {
        match frame {
            Frame::Ready | Frame::Beat | Frame::On(_) | Frame::Off => Ok(()),
            Frame::Read {
                watch,
                run,
                after,
                signed,
            } => {
                let signer = &self.switch.signer;
                match place.follows(signer, &signed, &self.name, &watch) {
                    Verdict::Holds => {}
                    Verdict::Refused => return Ok(()),
                    // Nothing else would tell the person why the page stays empty.
                    Verdict::Clock => {
                        let status = say("status_clock");
                        return put(out, &json!({"event": "clock", "status": status}));
                    }
                }
                let asked = Asked {
                    run,
                    after,
                    at: Instant::now(),
                    answered: false,
                };
                self.pages.insert(watch, asked);
                Ok(())
            }
            // It reads, as following does, so that visit's signature is enough.
            Frame::See(see) => {
                let signer = &self.switch.signer;
                let verdict = place.follows(signer, &see.signed, &self.name, &see.watch);
                if verdict == Verdict::Holds && self.wanted.len() < WAITING {
                    self.wanted.push_back(see);
                }
                Ok(())
            }
            Frame::Prompt(sent) => {
                let verdict = self.is_theirs(place, "prompt", &sent);
                let Ok(Prompt { text, files }) = serde_json::from_str(&sent.body) else {
                    return Ok(());
                };
                let empty = text.trim().is_empty() && files.is_empty();
                if verdict == Verdict::Refused || empty {
                    return Ok(());
                }
                let why = match verdict {
                    Verdict::Clock => Some("clock"),
                    _ if text.chars().count() > PROMPT => Some("long"),
                    _ if !given::fits(&files) => Some("files"),
                    _ => None,
                };
                if let Some(why) = why {
                    self.refuse(&sent.id, why);
                    return Ok(());
                }
                let files = (!files.is_empty()).then(|| {
                    let (tell, told) = channel();
                    let (home, id) = (self.home.to_path_buf(), sent.id.clone());
                    // The page and the session go on meanwhile.
                    std::thread::spawn(move || given::bring(&home, &id, &files, &tell));
                    told
                });
                self.waiting.push_back(Waiting {
                    id: sent.id,
                    text,
                    files,
                });
                self.hand_on(out)
            }
            Frame::Stop(sent) => match self.is_theirs(place, "stop", &sent) {
                Verdict::Holds => put(out, &json!({"do": "stop"})),
                _ => Ok(()),
            },
            Frame::Answer(sent) => {
                if self.is_theirs(place, "answer", &sent) != Verdict::Holds {
                    return Ok(());
                }
                let Ok(given) = serde_json::from_str::<Answer>(&sent.body) else {
                    return Ok(());
                };
                let answered = self.kept.answer(&given.ask, &given.of, given.allow);
                let Some(question) = answered else {
                    return Ok(());
                };
                let message = say(if question { "unanswered" } else { "refused" });
                put(
                    out,
                    &json!({"do": "answer", "id": given.ask, "allow": given.allow,
                        "answers": given.answers, "message": message}),
                )
            }
        }
    }

    /// Send one part of a picture that a page waits for. What the session does goes
    /// first each time, however large the picture is.
    pub(super) fn show(&mut self, socket: &mut Socket) {
        if self.parts.is_empty() {
            let Some(see) = self.wanted.pop_front() else {
                return;
            };
            let size = match see.size {
                Size::Small => "small",
                Size::Large => "large",
            };
            let here = see.run == self.kept.run;
            let parts = here.then(|| self.kept.looked.parts(&see.picture, see.size));
            let parts = parts.unwrap_or_default();
            let whole = json!({"type": "seen", "watch": see.watch, "run": see.run,
                "picture": see.picture, "size": size, "part": 0, "parts": parts.len(),
                "data": ""});
            // One that is gone is told with no part.
            self.parts = (0..parts.len().max(1)).map(|_| whole.clone()).collect();
            for (at, data) in parts.into_iter().enumerate() {
                self.parts[at]["part"] = json!(at);
                self.parts[at]["data"] = json!(data);
            }
        }
        if let Some(part) = self.parts.pop_front() {
            // A connection that cannot take it is found dead at the next look.
            let _ = socket.say(&part);
        }
    }

    /// Give every page that waits what is new for it, or tell it that nothing is.
    pub(super) fn give(&mut self, socket: &mut Socket) {
        for (watch, asked) in &mut self.pages {
            if asked.answered {
                continue;
            }
            let new = self.kept.after(asked.run.as_deref(), asked.after);
            let late = || (asked.at.elapsed() > PATIENCE).then(|| self.kept.nothing());
            let Some(Given {
                first,
                after,
                events,
            }) = new.or_else(late)
            else {
                continue;
            };
            asked.answered = true;
            asked.at = Instant::now();
            // A connection that cannot take it is found dead at the next look.
            let _ = socket.say(
                &json!({"type": "events", "watch": watch, "run": self.kept.run,
                "first": first, "after": after, "events": events}),
            );
        }
    }
}
