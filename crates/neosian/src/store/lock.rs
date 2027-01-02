//! The advisory lock cooperating local processes share (`shared/
//! filelock.py`, DESIGN §39.3): a private file beside what it guards, one
//! NUL byte in it, an exclusive non-blocking lock retried every 10 ms. It
//! is never unlinked, because a waiter must keep competing on the same
//! inode; the lock ends when the returned file closes, a process's death
//! included.

use std::fs::{File, TryLockError};
use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use super::fileio::{private, private_mkdir};

const RETRY: Duration = Duration::from_millis(10);
/// After this long without the lock, whoever waits for it has had it.
pub const TURN: Duration = Duration::from_millis(30);

/// Wait for the lock at `path`; holding the file is holding the lock.
pub fn acquire(path: &Path) -> io::Result<File> {
    Ok(acquire_until(path, None)?.expect("waits without an end"))
}

/// The same until `end`. None if another process has it still.
pub fn acquire_until(path: &Path, end: Option<Instant>) -> io::Result<Option<File>> {
    if let Some(parent) = path.parent() {
        private_mkdir(parent)?;
    }
    let mut file = private().read(true).write(true).create(true).open(path)?;
    loop {
        match file.try_lock() {
            Ok(()) => {
                // Only with the lock: Windows lets nobody else write into the file.
                if file.metadata()?.len() == 0 {
                    file.write_all(b"\0")?;
                }
                return Ok(Some(file));
            }
            Err(TryLockError::WouldBlock) if end.is_some_and(|end| Instant::now() >= end) => {
                return Ok(None);
            }
            Err(TryLockError::WouldBlock) => thread::sleep(RETRY),
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{acquire, acquire_until};
    use std::fs::{self, File};
    use std::time::Instant;

    /// Two programs made it at the same time, and the other one was faster.
    #[test]
    fn a_new_lock_that_somebody_else_holds_is_waited_for() {
        let scratch = crate::testing::Scratch::new("lock-new");
        let path = scratch.path().join("new.lock");
        let other = File::create(&path).unwrap();
        other.try_lock().unwrap();
        let now = Some(Instant::now());
        assert!(acquire_until(&path, now).unwrap().is_none());
        drop(other);
        drop(acquire(&path).unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"\0");
    }
}
