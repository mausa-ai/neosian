//! A terminal that neosian holds. Outside is the person's window, inside their own program.
//! Every byte passes unchanged both ways. The same bytes are drawn in memory, so that
//! neosian knows what stands on the screen before it types anything.

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rustix::fs::OFlags;
use rustix::io::{FdFlags, fcntl_setfd};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{self, OptionalActions, Termios, Winsize};

use super::paper::Paper;
use super::screen::Picture;
use super::side::Glass;

/// What the program wrote last may still be on its way when it ends.
const LAST: Duration = Duration::from_secs(1);
const STILL: Duration = Duration::from_millis(150);
const LOOK: Duration = Duration::from_millis(20);
/// The size of a window that does not say its own.
const SIZE: (u16, u16) = (24, 80);

fn locked<T>(one: &Mutex<T>) -> MutexGuard<'_, T> {
    one.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The person's window without its own treatment of keys, until this is dropped.
struct Raw(Termios);

impl Raw {
    fn new() -> io::Result<Self> {
        let before = termios::tcgetattr(io::stdin())?;
        let mut raw = before.clone();
        raw.make_raw();
        termios::tcsetattr(io::stdin(), OptionalActions::Now, &raw)?;
        Ok(Self(before))
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let _ = termios::tcsetattr(io::stdin(), OptionalActions::Drain, &self.0);
    }
}

struct Drawn {
    paper: Paper,
    /// When the program wrote last, and whether it has ended.
    wrote: Instant,
    over: bool,
}

struct Typed {
    /// When the person pressed a key last.
    key: Option<Instant>,
    /// What they typed while neosian types, until it is done.
    held: Option<Vec<u8>>,
}

/// The inside of the terminal, for whoever looks at it and types into it.
#[derive(Clone)]
pub struct Inside {
    way: Arc<File>,
    drawn: Arc<Mutex<Drawn>>,
    typed: Arc<Mutex<Typed>>,
}

/// Whether the person pressed it: a window also answers questions of the program, and says
/// where the mouse is and whether it is in front.
fn by_hand(bytes: &[u8]) -> bool {
    let Some(rest) = bytes.strip_prefix(b"\x1b") else {
        return !bytes.is_empty();
    };
    match rest {
        [b'[', b'I' | b'O' | b'<' | b'M' | b'?', ..] | [b']' | b'P' | b'_', ..] => false,
        // Where the cursor is.
        [b'[', numbers @ .., b'R'] => numbers.iter().any(|one| !matches!(one, b'0'..=b'9' | b';')),
        _ => true,
    }
}

impl Glass for Inside {
    fn picture(&self) -> Picture {
        let drawn = locked(&self.drawn);
        let screen = drawn.paper.screen();
        let (_, width) = screen.size();
        Picture {
            rows: screen.rows(0, width.get()).collect(),
            pastes: screen.bracketed_paste(),
        }
    }

    fn quiet(&self) -> Option<Duration> {
        locked(&self.typed).key.map(|key| key.elapsed())
    }

    fn hold(&self) {
        locked(&self.typed).held.get_or_insert_default();
    }

    fn let_go(&self) {
        let mut typed = locked(&self.typed);
        let held = typed.held.take().unwrap_or_default();
        let _ = (&*self.way).write_all(&held);
    }

    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        (&*self.way).write_all(bytes)
    }
}

impl Inside {
    fn press(&self, bytes: &[u8]) -> io::Result<()> {
        let mut typed = locked(&self.typed);
        if by_hand(bytes) {
            typed.key = Some(Instant::now());
        }
        match &mut typed.held {
            Some(held) => held.extend_from_slice(bytes),
            None => (&*self.way).write_all(bytes)?,
        }
        Ok(())
    }

    fn resize(&self, size: Winsize) {
        let rows = size.ws_row.try_into().ok();
        let columns = size.ws_col.try_into().ok();
        if let (Some(rows), Some(columns)) = (rows, columns) {
            let _ = termios::tcsetwinsize(&*self.way, size);
            let mut drawn = locked(&self.drawn);
            drawn.paper.0.screen_mut().set_size(rows, columns);
        }
    }

    /// The window has another size.
    pub fn resized(&self) {
        self.resize(window());
    }

    /// Pass on what the program writes until it is over. Without a window it is read all
    /// the same: a program cannot end while nobody takes its last words.
    fn show(&self, out: impl Write) {
        let mut window = Some(out);
        let mut piece = vec![0; 64 * 1024];
        loop {
            match (&*self.way).read(&mut piece) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Ok(0) | Err(_) => break,
                Ok(length) => {
                    let mut drawn = locked(&self.drawn);
                    drawn.paper.draw(&piece[..length]);
                    drawn.wrote = Instant::now();
                    drop(drawn);
                    window.take_if(|out| {
                        let wrote = out.write_all(&piece[..length]);
                        wrote.and_then(|()| out.flush()).is_err()
                    });
                }
            }
        }
        locked(&self.drawn).over = true;
    }

    /// Wait for the program's last words. Something that it left running may keep the
    /// terminal open, so this ends by itself.
    pub fn last(&self) {
        let until = Instant::now() + LAST;
        while Instant::now() < until {
            let drawn = locked(&self.drawn);
            if drawn.over || drawn.wrote.elapsed() > STILL {
                return;
            }
            drop(drawn);
            std::thread::sleep(LOOK);
        }
    }
}

fn window() -> Winsize {
    let size = termios::tcgetwinsize(io::stdout()).or_else(|_| termios::tcgetwinsize(io::stdin()));
    let size = size.ok().filter(|size| size.ws_row > 0 && size.ws_col > 0);
    size.unwrap_or(Winsize {
        ws_row: SIZE.0,
        ws_col: SIZE.1,
        ws_xpixel: 0,
        ws_ypixel: 0,
    })
}

/// The person's window while a program of theirs runs inside.
pub struct Window {
    pub inside: Inside,
    _raw: Raw,
}

/// A new terminal: neosian's end, and the program's.
fn pair() -> io::Result<(Inside, OwnedFd)> {
    let way = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
    // The program inside has its own end and not this one.
    fcntl_setfd(&way, FdFlags::CLOEXEC)?;
    grantpt(&way)?;
    unlockpt(&way)?;
    let name = ptsname(&way, vec![])?;
    let mut options = OpenOptions::new();
    let flags = i32::try_from(OFlags::NOCTTY.bits()).map_err(io::Error::other)?;
    options.read(true).write(true).custom_flags(flags);
    let end = options.open(Path::new(OsStr::from_bytes(name.to_bytes())))?;
    let inside = Inside {
        way: Arc::new(File::from(way)),
        drawn: Arc::new(Mutex::new(Drawn {
            paper: Paper::default(),
            wrote: Instant::now(),
            over: false,
        })),
        typed: Arc::new(Mutex::new(Typed {
            key: None,
            held: None,
        })),
    };
    Ok((inside, end.into()))
}

/// Give `command` a terminal of its own, and pass everything between it and the window.
pub fn open(command: &mut Command) -> io::Result<Window> {
    let (inside, end) = pair()?;
    inside.resized();
    command
        .stdin(Stdio::from(end.try_clone()?))
        .stdout(Stdio::from(end.try_clone()?))
        .stderr(Stdio::from(end));
    let raw = Raw::new()?;
    // Neither thread is waited for: one sits in a read that only a key ends.
    // Both use the window itself: this command holds the lock on its own output.
    let (shows, types) = (inside.clone(), inside.clone());
    let out = File::from(io::stdout().as_fd().try_clone_to_owned()?);
    let mut window = File::from(io::stdin().as_fd().try_clone_to_owned()?);
    std::thread::spawn(move || shows.show(out));
    std::thread::spawn(move || {
        let mut piece = vec![0; 16 * 1024];
        while let Ok(length @ 1..) = window.read(&mut piece) {
            if types.press(&piece[..length]).is_err() {
                break;
            }
        }
    });
    Ok(Window { inside, _raw: raw })
}

/// The command that takes its terminal as its own and then becomes `program`.
pub fn within(program: &Path) -> io::Result<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    command.args(["remote", "within"]).arg(program);
    Ok(command)
}

/// What `within` runs. It returns only when `program` could not be started.
pub fn become_program(program: &Path, args: &[std::ffi::OsString]) -> io::Error {
    let own = || -> rustix::io::Result<()> {
        rustix::process::setsid()?;
        rustix::process::ioctl_tiocsctty(io::stdin().as_fd())
    };
    match own() {
        Ok(()) => Command::new(program).args(args).exec(),
        Err(error) => error.into(),
    }
}
