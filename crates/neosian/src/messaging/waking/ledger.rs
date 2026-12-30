//! The turns that reminders started on this machine. Its sessions share the
//! file, so that one turn runs at a time, a mistake cannot start them without
//! end, and one whose session was closed is still followed.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::messaging::standing::millis;
use crate::messaging::types::{InboxMessage, RESERVATION_SECONDS};
use crate::messaging::waking::LONGEST;
use crate::store::fileio::{atomic_write, private, private_mkdir};

const HOURLY: usize = 10;
/// How many turns one reminder may start in a day, put off or not.
pub const DAILY: usize = 3;
const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;
/// Between two looks at a turn that runs.
const LOOKED: u64 = 60_000;
/// One that nobody ended counts no more. The listeners look once more before,
/// so that the person hears of it.
const LOST: u64 = LONGEST + 5 * LOOKED;
/// How long another process may hold the file.
const PATIENCE: Duration = Duration::from_secs(1);

#[derive(Clone, Deserialize, Serialize)]
pub struct Turn {
    pub id: String,
    pub occurrence: i64,
    pub scope: String,
    /// When it was reserved, and then when it began.
    pub at: u64,
    pub confirmed: bool,
    /// When a listener last looked whether it is done.
    pub checked: u64,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Woken {
    pub now: Option<Turn>,
    past: Vec<(u64, String)>,
}

fn at(home: &Path, name: &str) -> PathBuf {
    home.join("reminders").join(name)
}

impl Woken {
    pub fn of(home: &Path) -> Self {
        let text = std::fs::read_to_string(at(home, "woken.json")).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    /// Change what is kept, alone. None when that is not possible: then no turn
    /// is started, since nothing would count it.
    fn change<T>(home: &Path, act: impl FnOnce(&mut Self) -> T) -> Option<T> {
        private_mkdir(&home.join("reminders")).ok()?;
        let mut options = private();
        let options = options.read(true).write(true).create(true).truncate(false);
        let lock = options.open(at(home, "woken.lock")).ok()?;
        let until = Instant::now() + PATIENCE;
        while lock.try_lock().is_err() {
            if Instant::now() >= until {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut woken = Self::of(home);
        let done = act(&mut woken);
        let text = serde_json::to_string(&woken).expect("plain data");
        atomic_write(&at(home, "woken.json"), &text, true).ok()?;
        Some(done)
    }

    /// Whether a turn runs, or is about to.
    fn runs(&self, now: u64) -> bool {
        self.now.as_ref().is_some_and(|turn| {
            let most = match turn.confirmed {
                true => LOST,
                false => RESERVATION_SECONDS as u64 * 1000,
            };
            turn.at + most > now
        })
    }

    /// Whether this machine may start another one at all.
    pub fn admits(&self, now: u64) -> bool {
        let recent = self.past.iter().filter(|(at, _)| at + HOUR > now);
        !self.runs(now) && recent.count() < HOURLY
    }

    pub fn tries(&self, id: &str, now: u64) -> usize {
        let of = |(at, one): &&(u64, String)| at + DAY > now && one == id;
        self.past.iter().filter(of).count()
    }

    pub fn begin(home: &Path, item: &InboxMessage) -> bool {
        let now = millis();
        let begun = Self::change(home, |woken| {
            let fits = woken.admits(now) && woken.tries(&item.id, now) < DAILY;
            if fits {
                woken.now = Some(Turn {
                    id: item.id.clone(),
                    occurrence: item.occurrence,
                    scope: item.scope.clone(),
                    at: now,
                    confirmed: false,
                    checked: now,
                });
            }
            fits
        });
        begun == Some(true)
    }

    /// Its client begins the turn: now it counts. False when it is not the one
    /// that was reserved here, or when it cannot be counted.
    pub fn confirm(home: &Path, id: &str) -> bool {
        let now = millis();
        let counted = Self::change(home, |woken| {
            let reserved = |turn: &&mut Turn| turn.id == id && !turn.confirmed;
            let Some(turn) = woken.now.as_mut().filter(reserved) else {
                return false;
            };
            (turn.confirmed, turn.at, turn.checked) = (true, now, now);
            woken.past.retain(|(at, _)| at + DAY > now);
            woken.past.push((now, id.to_owned()));
            true
        });
        counted == Some(true)
    }

    /// The turn did not begin after all, `counted` or not yet.
    pub fn refuse(home: &Path, id: &str, counted: bool) {
        Self::change(home, |woken| {
            let this = |turn: &mut Turn| turn.id == id && turn.confirmed == counted;
            if woken.now.take_if(this).is_some() && counted {
                woken.past.pop();
            }
        });
    }

    pub fn end(home: &Path, id: &str) {
        Self::change(home, |woken| {
            woken.now.take_if(|turn| turn.id == id);
        });
    }

    /// Whether a turn began here that nobody has seen the end of.
    pub fn begun(home: &Path) -> bool {
        Self::of(home).now.is_some_and(|turn| turn.confirmed)
    }

    /// The running turn, for one listener and once a minute.
    pub fn check(home: &Path) -> Option<Turn> {
        let now = millis();
        let due = |turn: &Turn| turn.confirmed && turn.checked + LOOKED <= now;
        Self::of(home).now.filter(due)?;
        Self::change(home, |woken| {
            let turn = woken.now.as_mut().filter(|turn| due(turn))?;
            turn.checked = now;
            Some(turn.clone())
        })?
    }

    #[cfg(test)]
    pub fn backdate(home: &Path, by: u64) {
        Self::change(home, |woken| {
            for (at, _) in &mut woken.past {
                *at -= by;
            }
            if let Some(turn) = &mut woken.now {
                (turn.at, turn.checked) = (turn.at - by, turn.checked - by);
            }
        });
    }
}

/// Whether a turn that a reminder started runs on this machine: what a caller
/// that does not name its session is held to.
pub fn running(home: &Path) -> bool {
    Woken::of(home).runs(millis())
}
