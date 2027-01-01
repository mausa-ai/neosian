//! What the side reads on the screen, and the keys it presses. Here alone something is
//! typed, and each time only into what was there a moment before.

use std::time::{Duration, Instant};

use super::calls::about;
use super::{Asked, CLEAR, ENTER, ESCAPE, Glass, Held, PRESSES, Sent, Side};
use crate::chat::crypto::random;
use crate::control::kept::hex;
use crate::control::typed::looks::{Foot, Kind};
use crate::control::typed::screen::Dialog;

impl<Window: Glass> Side<Window> {
    pub(super) fn answer(&mut self, id: &str, allow: bool) {
        if let Some(asked) = self.asked.as_mut().filter(|asked| asked.id == id) {
            asked.wanted = Some(allow);
        }
    }

    /// Whether the person has not touched a key just now. What they answer themselves
    /// needs a moment to be seen.
    fn is_apart(&self) -> bool {
        let quiet = self.window.quiet();
        quiet.is_none_or(|since| since >= self.times.apart)
    }

    /// Press the key of an answer, if the very dialog that the page showed is still there.
    fn answers_it(&mut self) {
        let apart = self.is_apart();
        let Some(asked) = &mut self.asked else { return };
        if !apart || asked.since.elapsed() < self.times.stands {
            return;
        }
        let Some(allow) = asked.wanted.take() else {
            return;
        };
        let held = Held::new(&self.window);
        let key = if allow {
            // By now there may be another call that looks like it.
            let (ask, about, call) = about(&self.calls, self.kind, &asked.dialog);
            let yes = self.kind.yes(&asked.dialog, &about, &ask.why);
            yes.filter(|_| !ask.part && call == asked.call)
        } else {
            self.kind.no(&asked.dialog)
        };
        let same = held.foot(self.kind, self.times) == Foot::Asks(asked.dialog.clone());
        let pressed = key.filter(|_| same).is_some_and(|key| held.press(key));
        asked.given = pressed.then_some(allow);
        let soon = if pressed {
            self.times.draws
        } else {
            Duration::ZERO
        };
        asked.anew = Some(Instant::now() + soon);
    }

    pub(super) fn look(&mut self) {
        let foot = self.kind.foot(&self.window.picture());
        let steady = foot == self.seen;
        self.seen = foot.clone();
        if steady {
            match &foot {
                Foot::Asks(dialog) => self.asks(dialog),
                Foot::Field { .. } => self.asks_no_more(),
                // Another view of the program, and the dialog may be back after it.
                Foot::Unknown => {}
            }
        }
        self.stops(&foot);
        self.rests(&foot);
        self.tidies(&foot);
        let free = self.is_free(&foot);
        if let Some(next) = self.next.take() {
            if free {
                self.types(next);
            } else if next.at.elapsed() > self.times.begins {
                // Somebody began to write there just now.
                self.session.refuse(&next.id, "field");
            } else {
                self.next = Some(next);
            }
        }
        if let Some(sent) = self
            .sent
            .take_if(|sent| sent.at.elapsed() > self.times.begins)
        {
            self.session.refuse(&sent.id, "unsure");
        }
        let free = free && self.next.is_none() && self.sent.is_none();
        self.session.free(free);
    }

    /// Whether a prompt can be typed now.
    fn is_free(&self, foot: &Foot) -> bool {
        let quiet = self
            .window
            .quiet()
            .is_none_or(|since| since >= self.times.quiet);
        let empty = matches!(foot, Foot::Field { text, works: false, .. } if text.is_empty());
        empty && quiet && !self.working && self.asked.is_none()
    }

    fn asks(&mut self, dialog: &Dialog) {
        if let Some(asked) = &mut self.asked
            && asked.dialog == *dialog
            // One that stands on is another one with the same words.
            && asked.over.is_none_or(|at| at.elapsed() < self.times.draws)
        {
            if asked.anew.take_if(|at| *at < Instant::now()).is_some() {
                asked.given = None;
                let id = format!("ask {}", hex(&random::<8>()));
                let old = std::mem::replace(&mut asked.id, id);
                let ask = about(&self.calls, self.kind, dialog).0;
                self.session.again(&old, &asked.id, &ask);
            }
            self.answers_it();
            return;
        }
        self.asks_no_more();
        let (ask, _, call) = about(&self.calls, self.kind, dialog);
        let id = format!("ask {}", hex(&random::<8>()));
        self.session.ask(&id, &ask);
        self.asked = Some(Asked {
            id,
            dialog: dialog.clone(),
            call,
            since: Instant::now(),
            wanted: None,
            given: None,
            anew: None,
            over: None,
        });
    }

    /// The dialog is gone: answered from the page, or in the window.
    fn asks_no_more(&mut self) {
        let Some(asked) = self.asked.take() else {
            return;
        };
        let given = asked.given.map(|allow| (allow, None));
        self.session.answered(&asked.id, given);
        // The next one like it is another call.
        self.calls
            .retain(|call| Some(&call.id) != asked.call.as_ref());
    }

    /// The person wants it to stop. Escape does that only while the program says so.
    fn stops(&mut self, foot: &Foot) {
        let apart = self.is_apart();
        let Some(stop) = &mut self.stop else { return };
        let soon = stop
            .pressed
            .is_some_and(|at| at.elapsed() < self.times.again);
        if soon || !apart || stop.presses >= PRESSES {
            return;
        }
        // A question comes first: no is the only answer that goes with a stop.
        let key = match foot {
            Foot::Asks(dialog) => self.kind.no(dialog),
            Foot::Field { stops: true, .. } => Some(ESCAPE),
            _ => None,
        };
        let Some(key) = key else { return };
        let held = Held::new(&self.window);
        if held.foot(self.kind, self.times) == *foot && held.press(key) {
            stop.pressed = Some(Instant::now());
            stop.presses += 1;
            if let (Foot::Asks(_), Some(asked)) = (foot, &mut self.asked) {
                asked.given = Some(false);
                asked.anew = Some(Instant::now() + self.times.draws);
            }
        }
    }

    /// No hook says that a turn was stopped. The screen does.
    fn rests(&mut self, foot: &Foot) {
        // With a draft in its field agy says less about what it does.
        let rests = self.working
            && matches!(foot, Foot::Field { text, works: false, .. }
                if text.is_empty() || self.kind == Kind::Vibe);
        if !rests {
            self.still = None;
        } else if self.still.get_or_insert_with(Instant::now).elapsed() > self.times.still {
            let asked = self.stop.as_ref().is_some_and(|stop| stop.presses > 0);
            self.ends(true, None);
            // Stopped before it began, Vibe puts the prompt back into its field. The person
            // is at the page and has it there, and here it would be in the way of the next.
            if asked {
                self.clears(&self.prompt);
            }
        }
    }

    /// A prompt that the program drew only after neosian had given it up is still there.
    fn tidies(&mut self, foot: &Foot) {
        if let Foot::Field { text, .. } = foot
            && !text.is_empty()
            && let Some(late) = self.late.take()
        {
            self.clears(&late);
        }
    }

    /// Take away `prompt` from the field, and nothing else that stands there.
    fn clears(&self, prompt: &str) {
        let held = Held::new(&self.window);
        let mut presses = 2 * prompt.lines().count() + 2;
        let mut whole = true;
        while let Foot::Field {
            text, works: false, ..
        } = held.foot(self.kind, self.times)
        {
            // The keys are neosian's from before the first look, so what is less than the
            // whole prompt later is what is left of it.
            let ours = !whole || self.kind.holds(&text, prompt);
            if text.is_empty() || !ours || presses == 0 || !held.press(CLEAR) {
                break;
            }
            whole = false;
            presses -= 1;
        }
    }

    /// Type a prompt: into the empty field, and Enter only when it stands there.
    fn types(&mut self, next: Sent) {
        let held = Held::new(&self.window);
        let foot = held.foot(self.kind, self.times);
        if !self.window.picture().pastes || !self.is_free(&foot) {
            drop(held);
            self.next = Some(next);
            return;
        }
        let paste = format!("\x1b[200~{}\x1b[201~", next.text);
        let mut there = false;
        if self.window.write(paste.as_bytes()).is_ok() {
            let until = Instant::now() + self.times.draws;
            while !there && Instant::now() < until {
                std::thread::sleep(self.times.look);
                let foot = self.kind.foot(&self.window.picture());
                there = matches!(&foot, Foot::Field { text, .. }
                    if self.kind.holds(text, &next.text));
            }
        }
        let typed = there && held.press(ENTER);
        drop(held);
        self.late = None;
        if typed {
            self.sent = Some(Sent {
                at: Instant::now(),
                ..next
            });
        } else {
            self.session.refuse(&next.id, "field");
            self.late = Some(next.text);
        }
    }
}
