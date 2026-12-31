//! One Drawer for each drive.
//!
//! Moving something to another drive means copying it. It takes minutes, and
//! for as long as it is held the computer is *fuller* than before anybody
//! cleaned up. So everything is held on the drive it came from, where moving
//! is renaming: it takes no time and no space.
//!
//! On the drive the home folder is on, that is Scuttle's own folder. On any
//! other it is a hidden folder as close to the top of the drive as Scuttle may
//! write, with a note in it saying whose it is.

use std::path::{Path, PathBuf};

use super::fsx::EntryKind;
use super::{volume, Quarantine};
use crate::error::ScuttleError;
use crate::safety::paths;
use crate::Result;

/// What the folder is called. The protected-path table knows this name, so no
/// scan ever looks inside one.
pub const FOLDER: &str = ".scuttle-drawer";

const NOTE_NAME: &str = "About this folder.txt";
const NOTE: &str = "Scuttle keeps items here that you moved to quarantine from this drive.\n\
    Open Scuttle to restore them, or to remove them permanently.\n\
    Deleting this folder deletes them.\n";

impl Quarantine {
    /// Every Drawer there is, starting with the one at home.
    pub(crate) fn drawers(&self) -> Vec<PathBuf> {
        let mut all = vec![self.root.clone()];
        match self.store.drawers() {
            Ok(others) => all.extend(others),
            Err(error) => {
                tracing::warn!(%error, "could not read which other quarantine folders there are")
            }
        }
        all
    }

    /// The Drawer a stored path lies in. A record that points anywhere else is
    /// not something to act on.
    pub(crate) fn drawer_of(&self, stored: &Path) -> Result<PathBuf> {
        self.drawers()
            .into_iter()
            .find(|drawer| paths::is_strictly_within(stored, drawer))
            .ok_or_else(|| {
                ScuttleError::Refused(
                    "That quarantine record does not point into the quarantine folder.".into(),
                )
            })
    }

    /// Is the drive with this Drawer here? Without it nothing can be said
    /// about what it holds, least of all that it is gone.
    pub(crate) fn is_connected(&self, drawer: &Path) -> bool {
        drawer == self.root
            || super::fsx::identity_of(drawer).is_ok()
            // The drive is here and the Drawer on it is not: somebody deleted
            // it. A leftover mount point is on the main drive.
            || drawer
                .parent()
                .is_some_and(|top| top.is_dir() && !volume::same_volume_hint(top, &self.root))
    }

    pub(crate) fn connected_drawer_of(&self, stored: &Path) -> Result<PathBuf> {
        let drawer = self.drawer_of(stored)?;
        if self.is_connected(&drawer) {
            Ok(drawer)
        } else {
            Err(ScuttleError::Refused(
                "The drive this is on is not connected. Connect it and try again.".into(),
            ))
        }
    }

    /// Where something that is at `path` now would be held, without making
    /// anything. Always on the same drive.
    pub(crate) fn planned_drawer(&self, path: &Path) -> Result<PathBuf> {
        self.choose_drawer(path, |drawer| match super::fsx::identity_of(drawer) {
            Ok(found) => found.kind == EntryKind::Dir && may_write(drawer),
            Err(_) => drawer.parent().is_some_and(may_write),
        })
    }

    /// Where to hold something that is at `path` now, made if need be.
    pub(crate) fn drawer_for(&self, path: &Path) -> Result<PathBuf> {
        let drawer = self.choose_drawer(path, usable)?;
        if drawer != self.root {
            self.store
                .remember_drawer(&drawer, crate::clock::now_unix())?;
        }
        Ok(drawer)
    }

    fn choose_drawer(&self, path: &Path, will_do: impl Fn(&Path) -> bool) -> Result<PathBuf> {
        if volume::same_volume_hint(path, &self.root) {
            return Ok(self.root.clone());
        }
        // Not knowing the drive is not a reason to refuse: the rename will
        // tell, and a folder is never copied across.
        let Some(top) = volume::top_of(path) else {
            return Ok(self.root.clone());
        };
        let path = paths::normalize(path);
        let mut places: Vec<&Path> = path
            .ancestors()
            .skip(1)
            .take_while(|place| paths::is_within(place, &top))
            .collect();
        places.reverse();
        places
            .into_iter()
            .map(|place| place.join(FOLDER))
            .find(|drawer| will_do(drawer))
            .ok_or_else(|| {
                ScuttleError::Refused(
                    "Scuttle may not write to the drive this is on, so it cannot hold anything \
                     there. It will not fill your main drive with a copy instead."
                        .into(),
                )
            })
    }
}

/// A guess, good enough to say what would happen.
fn may_write(folder: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::CString::new(folder.as_os_str().as_bytes()).is_ok_and(|path| {
            // SAFETY: a NUL-terminated string that lives through the call.
            unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
        })
    }
    #[cfg(not(unix))]
    {
        folder.is_dir()
    }
}

/// A real folder of ours that can be written to, made just now if it was not
/// there.
fn usable(drawer: &Path) -> bool {
    match super::fsx::identity_of(drawer) {
        Ok(found) => {
            if found.kind != EntryKind::Dir {
                return false;
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if make(drawer).is_err() {
                return false;
            }
        }
        Err(_) => return false,
    }
    // Permissions are only certain once something was written.
    let probe = drawer.join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir(&probe).is_ok() && std::fs::remove_dir(&probe).is_ok()
}

fn make(drawer: &Path) -> std::io::Result<()> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        // What somebody put away is nobody else's to read.
        builder.mode(0o700);
    }
    builder.create(drawer)?;
    super::fsx::hide(drawer);
    let _ = std::fs::write(drawer.join(NOTE_NAME), NOTE);
    // Where only a project's own folder could be written to, it must not turn
    // up among that project's changes.
    let _ = std::fs::write(drawer.join(".gitignore"), "*\n");
    Ok(())
}
