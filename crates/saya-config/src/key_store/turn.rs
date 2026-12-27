//! One holder of a key store at a time, for what takes several entries.
//!
//! A store changes one entry in one step and no more. Whoever changes or reads
//! several that belong together takes a turn first: in this process, and
//! through a lock file among the processes that share the OS store. The file is
//! empty and stays; the lock ends with its holder, however that ends.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::KeyStoreError;

const POLL: Duration = Duration::from_millis(20);
const BUSY: KeyStoreError = KeyStoreError::Failed("another SAYA is using the key store; try again");

/// Whether someone in this process has the turn, and who is told of its end.
#[derive(Default)]
struct Here {
    taken: Mutex<bool>,
    given_back: Condvar,
}

impl Here {
    fn taken(&self) -> MutexGuard<'_, bool> {
        self.taken.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// The turns of one key store.
#[derive(Default)]
pub(super) struct Turns {
    here: Arc<Here>,
    file: Option<PathBuf>,
}

/// One turn at a key store, given back when dropped.
pub struct Turn {
    here: Arc<Here>,
    file: Option<File>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(file) = self.file.take() {
            // Said, not left to the close: a program started meanwhile may
            // still hold a copy of the handle.
            let _ = file.unlock();
        }
        *self.here.taken() = false;
        self.here.given_back.notify_one();
    }
}

impl Turns {
    pub(super) fn among(file: Option<PathBuf>) -> Self {
        Self {
            here: Arc::default(),
            file,
        }
    }

    /// Waits at most `wait` for a turn. Not to be asked for by a thread that
    /// has one.
    pub(super) fn take(&self, wait: Duration) -> Result<Turn, KeyStoreError> {
        let deadline = Instant::now() + wait;
        let taken = self.here.taken();
        let (mut taken, _) = self
            .here
            .given_back
            .wait_timeout_while(taken, wait, |taken| *taken)
            .unwrap_or_else(|p| p.into_inner());
        if *taken {
            return Err(BUSY);
        }
        *taken = true;
        drop(taken);
        let mut turn = Turn {
            here: Arc::clone(&self.here),
            file: None,
        };
        // Where there can be no file, a home that takes no writes, the turn
        // holds for this process.
        if let Some(file) = self.file.as_deref().and_then(opened) {
            turn.file = locked(file, deadline)?;
        }
        Ok(turn)
    }
}

fn opened(path: &Path) -> Option<File> {
    std::fs::create_dir_all(path.parent()?).ok()?;
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).ok()
}

/// `None` where the file system has no locks.
fn locked(file: File, deadline: Instant) -> Result<Option<File>, KeyStoreError> {
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::Error(_)) => return Ok(None),
            Err(TryLockError::WouldBlock) if Instant::now() >= deadline => return Err(BUSY),
            Err(TryLockError::WouldBlock) => std::thread::sleep(POLL),
        }
    }
}

/// The lock file of the OS store. That store is the user's whatever folders
/// SAYA is told to use, so this follows the user's home alone.
pub(super) fn os_file() -> Option<PathBuf> {
    let from = |name: &str, below: &str| {
        let home = PathBuf::from(std::env::var_os(name)?);
        home.is_absolute().then(|| home.join(below))
    };
    let place = if cfg!(windows) {
        from("LOCALAPPDATA", "saya")
    } else if cfg!(target_os = "macos") {
        from("HOME", "Library/Application Support/saya")
    } else {
        from("HOME", ".local/share/saya")
    };
    place.map(|place| place.join("key-store.lock"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(60);

    #[test]
    fn a_turn_is_waited_for_and_given_back() {
        let turns = Turns::default();
        let turn = turns.take(SHORT).expect("free");
        assert_eq!(turns.take(SHORT).err(), Some(BUSY));
        std::thread::scope(|scope| {
            let waits = scope.spawn(|| turns.take(Duration::from_secs(20)).map(drop));
            std::thread::sleep(SHORT);
            drop(turn);
            assert_eq!(waits.join().expect("joins"), Ok(()));
        });
    }

    #[test]
    fn stores_that_share_a_file_take_turns() {
        let folder = std::env::temp_dir().join(format!("saya-turns-{}", std::process::id()));
        let file = folder.join("deeper/key-store.lock");
        let [one, other] = [(); 2].map(|()| Turns::among(Some(file.clone())));
        let turn = one.take(SHORT).expect("free");
        assert_eq!(other.take(SHORT).err(), Some(BUSY));
        drop(turn);
        // The one that was refused does not keep its own turn.
        drop(other.take(SHORT).expect("given back"));
        drop(one.take(SHORT).expect("given back"));
        assert_eq!(std::fs::read(&file).expect("the file").len(), 0);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_home_that_takes_no_file_still_has_turns() {
        let file = std::env::temp_dir().join(format!("saya-turns-file-{}", std::process::id()));
        std::fs::write(&file, "").expect("a file, not a folder");
        let turns = Turns::among(Some(file.join("key-store.lock")));
        let turn = turns.take(SHORT).expect("without a file");
        assert_eq!(turns.take(SHORT).err(), Some(BUSY));
        drop(turn);
        let _ = std::fs::remove_file(file);
    }
}
