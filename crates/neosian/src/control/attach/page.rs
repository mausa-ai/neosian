//! What a page sends to an open session, and what it is given of it. Each thing was
//! signed by a browser that the person let in, or it goes nowhere.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::time::Instant;

use serde::Deserialize;
use serde_json::json;

use super::super::kept::{Given, PROMPT};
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

#[derive(Deserialize)]
struct Prompt {
    text: String,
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
            Frame::Prompt(sent) => {
                let verdict = self.is_theirs(place, "prompt", &sent);
                let said = serde_json::from_str::<Prompt>(&sent.body).ok();
                let text = said.map(|said| said.text).unwrap_or_default();
                if verdict == Verdict::Refused || text.trim().is_empty() {
                    return Ok(());
                }
                let why = match verdict {
                    Verdict::Clock => "clock",
                    _ if text.chars().count() > PROMPT => "long",
                    _ => return put(out, &json!({"do": "prompt", "id": sent.id, "text": text})),
                };
                let refused = json!({"kind": "refused", "id": sent.id, "why": why});
                self.kept.take(&refused.to_string());
                Ok(())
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
