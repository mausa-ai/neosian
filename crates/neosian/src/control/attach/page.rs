//! What a page sends to an open session, and what it is given of it. Each thing was
//! signed by a browser that the person let in, or it goes nowhere.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::time::Instant;

use serde::Deserialize;
use serde_json::json;

use super::super::kept::{Given, Size};
use super::super::signed::{Place, Signed, Verdict};
use super::super::words::say;
use super::{Asked, Attached, Frame, PATIENCE, put};
use crate::chat::socket::Socket;

#[derive(Deserialize)]
pub(super) struct Command {
    pub(super) id: String,
    #[serde(default)]
    pub(super) body: String,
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
    pub(super) fn is_theirs(&mut self, place: &Place, what: &str, sent: &Command) -> Verdict {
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
            Frame::Look(signed) => {
                if place.lists(&self.switch.signer, &signed) {
                    self.listed = Some(Instant::now());
                }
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
            Frame::Prompt(sent) => self.hear_prompt(place, &sent, out),
            Frame::Now(sent) => self.hear_of_waiting(place, true, &sent, out),
            Frame::Back(sent) => self.hear_of_waiting(place, false, &sent, out),
            Frame::Stop(sent) => match self.is_theirs(place, "stop", &sent) {
                Verdict::Holds => put(out, &json!({"do": "stop"})),
                _ => Ok(()),
            },
            Frame::Answer(sent) => {
                if self.is_theirs(place, "answer", &sent) != Verdict::Holds {
                    return Ok(());
                }
                let body = self.opened(place, "answer", &sent);
                let given = body.and_then(|body| serde_json::from_str::<Answer>(&body).ok());
                let Some(given) = given else {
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
    pub(super) fn show(&mut self, place: &Place, socket: &mut Socket) {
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
            let Some(seal) = self.seal(place) else {
                return;
            };
            let all = parts.len().to_string();
            for (at, data) in parts.into_iter().enumerate() {
                let names = [&*see.picture, size, &at.to_string(), &all];
                self.parts[at]["part"] = json!(at);
                self.parts[at]["data"] = json!(seal.close("picture", &names, &data));
            }
        }
        if let Some(part) = self.parts.pop_front() {
            // A connection that cannot take it is found dead at the next look.
            let _ = socket.say(&part);
        }
    }

    /// Give every page that waits what is new for it, or tell it that nothing is.
    pub(super) fn give(&mut self, place: &Place, socket: &mut Socket) {
        if self.pages.values().all(|one| one.answered) {
            return;
        }
        let Some(seal) = self.seal(place) else {
            return;
        };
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
            let sealed = |(number, event): (u64, String)| {
                seal.close("event", &[&number.to_string()], event.as_bytes())
            };
            let events: Vec<_> = (after + 1..).zip(events).map(sealed).collect();
            // A connection that cannot take it is found dead at the next look.
            let _ = socket.say(
                &json!({"type": "events", "watch": watch, "run": self.kept.run,
                "first": first, "after": after, "events": events}),
            );
        }
    }
}
