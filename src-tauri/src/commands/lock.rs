//! One Scuttle at a time, between processes.
//!
//! The operation gate keeps the window from doing two things at once. A
//! command in a terminal is another process with a gate of its own, so both
//! also take this lock: a file in the data folder that only one of them can
//! have locked. The system lets go of it when a process ends, however it ends,
//! so nothing can be left behind that keeps Scuttle from working.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

pub const FILE: &str = "operations.lock";

pub struct ProcessLock(Option<File>);

impl ProcessLock {
    /// Where the file cannot be made or locked, as on some network drives,
    /// there is only this process's own gate, as there always was.
    pub fn in_folder(folder: &Path) -> ProcessLock {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(folder.join(FILE));
        if let Err(error) = &file {
            tracing::warn!(%error, "could not make the lock other processes look at");
        }
        ProcessLock(file.ok())
    }

    /// Whether nobody else has it. The caller holds it from then on.
    pub fn claim(&self) -> bool {
        let Some(file) = &self.0 else {
            return true;
        };
        match file.try_lock() {
            Ok(()) => true,
            Err(TryLockError::WouldBlock) => false,
            Err(TryLockError::Error(error)) => {
                tracing::warn!(%error, "this drive does not do locks");
                true
            }
        }
    }

    pub fn release(&self) {
        if let Some(file) = &self.0 {
            let _ = file.unlock();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_has_it_until_it_lets_go() {
        let tmp = tempfile::tempdir().unwrap();
        let (one, other) = (
            ProcessLock::in_folder(tmp.path()),
            ProcessLock::in_folder(tmp.path()),
        );
        assert!(one.claim());
        assert!(!other.claim());
        one.release();
        assert!(other.claim());
        drop(other);
        assert!(one.claim());
    }

    #[test]
    fn without_a_file_there_is_nothing_to_wait_for() {
        let lock = ProcessLock::in_folder(Path::new("/nowhere/at/all"));
        assert!(lock.claim());
        lock.release();
    }
}
