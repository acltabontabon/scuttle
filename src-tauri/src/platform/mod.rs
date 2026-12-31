//! The platform layer.
//!
//! `cfg(target_os)` appears in this module and essentially nowhere else.
//! Detectors ask a [`PlatformService`] what is installed, where screenshots
//! land and which caches have known owners; they never ask which OS they are
//! running on.

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub mod apps;
pub mod caches;
pub mod games;
pub mod installations;
pub mod processes;
pub mod testing;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

pub use apps::{AppIndex, AppSource, InstalledApp};
pub use caches::{CacheRule, CacheSafety};
pub use games::{GameInstall, GameLibrary, LibraryKind};
pub use installations::{InstallAreas, InstallIndex, InstallKind, InstallRoot};
pub use processes::{Process, Processes};

/// Looking at a folder must never make a cloud drive download what it has put
/// away. Windows says which files those are, and they are stepped over; macOS
/// can also be told that this process does not want them.
pub fn leave_the_cloud_alone() {
    #[cfg(target_os = "macos")]
    macos::leave_the_cloud_alone();
}

/// A directory Scuttle knows something about before it looks inside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownLocation {
    /// What a person would call this place.
    pub label: String,
    pub path: PathBuf,
}

impl KnownLocation {
    pub fn new(label: &str, path: PathBuf) -> KnownLocation {
        KnownLocation {
            label: label.into(),
            path,
        }
    }
}

/// Where tools keep what belongs to no single project.
#[derive(Debug, Clone, Default)]
pub struct Surroundings {
    pub home: PathBuf,
    /// `~/Library/Caches`, `%LOCALAPPDATA%`, `~/.cache`.
    pub caches: PathBuf,
    /// `~/Library/Application Support`, `%LOCALAPPDATA%`, `~/.local/share`.
    pub data: PathBuf,
    /// `~/Library/Logs`, where a system has one place for everybody's.
    pub logs: Option<PathBuf>,
    /// This user's own folder for temporary files.
    pub temporary: Option<PathBuf>,
    /// Where Claude Code keeps the working folders of its sessions.
    pub sessions: Option<PathBuf>,
    pub games: Vec<GameLibrary>,
}

impl Surroundings {
    /// What can be said about a home folder without asking anybody.
    pub fn of(home: PathBuf) -> Surroundings {
        let at = |rel: &str| home.join(rel);
        #[cfg(target_os = "macos")]
        let (caches, data, logs) = (
            at("Library/Caches"),
            at("Library/Application Support"),
            Some(at("Library/Logs")),
        );
        #[cfg(target_os = "windows")]
        let (caches, data, logs) = (at("AppData/Local"), at("AppData/Local"), None);
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let (caches, data, logs) = (at(".cache"), at(".local/share"), None);
        Surroundings {
            home,
            caches,
            data,
            logs,
            ..Default::default()
        }
    }

    /// Where the folder with this address really is. Tool folders get moved to
    /// bigger drives, or into a repository of dotfiles, and a link stays behind
    /// for the tool.
    pub fn place(&self, address: PathBuf) -> PathBuf {
        crate::safety::paths::elsewhere(&address, &self.home).unwrap_or(address)
    }

    /// The same for the person running Scuttle, whose temporary files are
    /// wherever the system put them.
    pub fn of_current_user(home: PathBuf, games: Vec<GameLibrary>) -> Surroundings {
        // Compared with paths other programs recorded, so links are resolved.
        let temporary = util::resolved(&std::env::temp_dir());
        // `CLAUDE_CODE_TMPDIR` and what stands in for it are documented, and so
        // is the name of the folder in there.
        let sessions = match std::env::var_os("CLAUDE_CODE_TMPDIR") {
            Some(chosen) => util::resolved(std::path::Path::new(&chosen)),
            None if cfg!(target_os = "macos") => Some(PathBuf::from("/private/tmp")),
            None => temporary.clone(),
        };
        #[cfg(unix)]
        // SAFETY: always succeeds and touches nothing.
        let name = format!("claude-{}", unsafe { libc::getuid() });
        #[cfg(not(unix))]
        let name = "claude";
        // Anybody can put a link into a shared folder, so it has to be a real one.
        let sessions = sessions
            .map(|shared| shared.join(name))
            .filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()));

        let reachable = |path: &PathBuf| !util::is_stand_in(&home) || util::is_below(path, &home);
        Surroundings {
            temporary: temporary.filter(reachable),
            sessions: sessions.filter(reachable),
            games,
            ..Surroundings::of(home.clone())
        }
    }
}

/// Everything platform-specific the rest of Scuttle is allowed to know.
pub trait PlatformService: Send + Sync {
    fn name(&self) -> &'static str;

    /// The home whose storage is being described. Test platforms override
    /// this so measuring space never accidentally traverses the real home.
    fn home_dir(&self) -> PathBuf {
        util::home()
    }

    /// Where tools and launchers keep what belongs to no single project.
    fn surroundings(&self) -> Surroundings {
        Surroundings::of(self.home_dir())
    }

    /// Where Scuttle looks when the user has not said otherwise. Chosen to be
    /// useful without being invasive: no blanket scan of the home directory.
    fn default_scan_roots(&self) -> Vec<KnownLocation>;

    /// Drives built into this computer, besides the one the home folder is on.
    fn other_drives(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    /// Loose personal files only; organization never recursively walks these.
    fn organization_roots(&self) -> Vec<PathBuf> {
        let home = self.home_dir();
        vec![
            util::personal(&home, dirs::desktop_dir, "Desktop"),
            util::personal(&home, dirs::download_dir, "Downloads"),
            util::personal(&home, dirs::document_dir, "Documents"),
        ]
    }

    fn organization_pictures(&self) -> PathBuf {
        util::personal(&self.home_dir(), dirs::picture_dir, "Pictures")
    }

    fn organization_downloads(&self) -> PathBuf {
        util::personal(&self.home_dir(), dirs::download_dir, "Downloads")
    }

    /// Places the OS or its screenshot tool writes captures to.
    fn screenshot_locations(&self) -> Vec<PathBuf>;

    /// Directories where applications keep their own data.
    ///
    /// Each *immediate child* is expected to belong to one application, which
    /// is what makes them candidates for ghost detection.
    fn application_data_roots(&self) -> Vec<PathBuf>;

    /// Directories whose contents an application maintains for itself.
    ///
    /// A superset of [`PlatformService::application_data_roots`]. Some places
    /// are wholly owned by tooling without giving each application a folder of
    /// its own — `~/Library/Developer` is Xcode's, top to bottom — so they
    /// belong here but not above: their children are not ghost candidates,
    /// and nothing inside them is a duplicate the user can act on.
    fn application_managed_roots(&self) -> Vec<PathBuf> {
        self.application_data_roots()
    }

    /// Applications this machine actually has.
    fn installed_apps(&self) -> Vec<InstalledApp>;

    /// Caches Scuttle has a specific, owner-attributed rule for.
    fn cache_rules(&self) -> Vec<CacheRule>;

    /// Game libraries and the titles currently installed in them.
    fn game_libraries(&self) -> Vec<GameLibrary>;

    /// What is running right now, and where. An empty list means "could not
    /// tell", which detectors must treat as "possibly yes".
    fn running_processes(&self) -> Processes {
        processes::list()
    }

    /// Show the file to the user in their file manager.
    fn reveal(&self, path: &Path) -> crate::Result<()>;

    /// Open a known directory, rather than selecting it in its parent.
    fn open_folder(&self, path: &Path) -> crate::Result<()> {
        self.reveal(path)
    }

    /// Open one of Scuttle's own pages in the browser. The address is always
    /// a constant of the program, which is what the lifetime says.
    fn open_page(&self, _address: &'static str) -> crate::Result<()> {
        Err(crate::ScuttleError::Refused(
            "Scuttle cannot open a browser on this system.".into(),
        ))
    }

    /// Where quarantined items are held. Must be on the same volume as the
    /// user's home directory so that quarantining is usually a rename.
    fn quarantine_root(&self) -> PathBuf;

    /// Where Scuttle's own database lives.
    fn data_dir(&self) -> PathBuf;

    /// Installer file extensions that mean something on this platform.
    fn installer_extensions(&self) -> &'static [&'static str];

    /// Everything that belongs to Scuttle itself: its database, its drawer and
    /// the folders the app's own runtime keeps. None of it may ever be offered
    /// as something to clean up, however close to a scanned cache it sits.
    fn own_data_dirs(&self) -> Vec<PathBuf> {
        vec![self.data_dir(), self.quarantine_root()]
    }

    /// Where applications are installed: folders whose every child is an
    /// application (Program Files, `%LOCALAPPDATA%\Programs`, /Applications),
    /// plus install folders the OS recorded for individual applications.
    ///
    /// Anything inside these is part of an application and is never offered
    /// as cleanup, whatever else is true of it.
    fn install_areas(&self) -> InstallAreas {
        InstallAreas::default()
    }
}

/// What Scuttle's own program consists of. Moving it would remove the thing
/// doing the moving, so it is protected like Scuttle's data.
///
/// That is the `.app` bundle or the folder it was installed into. Started from
/// a folder of somebody's own, such as Downloads, it is only the program: the
/// rest of that folder is not Scuttle's, and would otherwise never be looked at.
fn own_program(exe: &Path) -> &Path {
    let bundle = exe
        .ancestors()
        .find(|a| a.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")));
    let installed = exe.parent().filter(|folder| {
        folder
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("scuttle"))
    });
    bundle.or(installed).unwrap_or(exe)
}

/// Mark Scuttle's own files as off limits in a protected-path table.
pub fn protect_own_files(
    protected: &mut crate::safety::ProtectedPaths,
    platform: &dyn PlatformService,
) {
    for dir in platform.own_data_dirs() {
        protected.also_protect("Scuttle's own files", dir);
    }
    // Not under test: a test binary lives in the build tree, which fixtures
    // never scan, and protecting it would say nothing about Scuttle.
    if !cfg!(test) {
        if let Ok(exe) = std::env::current_exe() {
            let exe = util::resolved(&exe).unwrap_or(exe);
            protected.also_protect("Scuttle itself", own_program(&exe));
        }
    }
}

/// Build the service for whatever this is running on.
pub fn current() -> Arc<dyn PlatformService> {
    #[cfg(target_os = "macos")]
    {
        Arc::new(macos::MacPlatformService::new())
    }
    #[cfg(target_os = "windows")]
    {
        Arc::new(windows::WindowsPlatformService::new())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Arc::new(unsupported::UnsupportedPlatformService::new())
    }
}

/// Shared helpers the concrete services use. Keeping them here stops the two
/// implementations from drifting apart.
pub(crate) mod util {
    use std::path::{Path, PathBuf};

    pub fn home() -> PathBuf {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
    }

    pub use crate::safety::paths::resolved;

    /// One of a person's own folders, wherever they moved it to: on Windows
    /// that is a setting of the folder.
    pub fn personal(home: &Path, known: fn() -> Option<PathBuf>, name: &str) -> PathBuf {
        let own = dirs::home_dir().as_deref() == Some(home);
        own.then(known).flatten().unwrap_or_else(|| home.join(name))
    }

    /// Is there a folder here, or would there be with its drive connected?
    pub fn is_folder_or_away(path: &Path) -> bool {
        path.is_dir()
            || (std::fs::symlink_metadata(path).is_ok() && resolved(path).is_none())
            || path.ancestors().last().is_some_and(|top| !top.exists())
    }

    pub fn is_below(path: &Path, folder: &Path) -> bool {
        resolved(folder).is_some_and(|folder| crate::safety::paths::is_within(path, &folder))
    }

    /// Whether `home` is a stand-in: `HOME` was pointed at some other folder
    /// than the one this account has. That is how Scuttle is tried on invented
    /// files and how its demo is filmed, and then nothing outside may turn up.
    pub fn is_stand_in(home: &Path) -> bool {
        account_home().is_some_and(|own| resolved(&own) != resolved(home))
    }

    /// The home folder the system has on record, whatever `HOME` says.
    #[cfg(unix)]
    fn account_home() -> Option<PathBuf> {
        use std::os::unix::ffi::OsStrExt;
        let mut text = vec![0; 16 * 1024];
        let mut entry = std::mem::MaybeUninit::<libc::passwd>::uninit();
        let mut found = std::ptr::null_mut();
        // SAFETY: the pointers and the length describe buffers that outlive the
        // call. `found` is null, or points at `entry`, whose strings are in
        // `text`; both are still there when the folder is copied out.
        unsafe {
            let failed = libc::getpwuid_r(
                libc::getuid(),
                entry.as_mut_ptr(),
                text.as_mut_ptr(),
                text.len(),
                &mut found,
            ) != 0;
            if failed || found.is_null() || (*found).pw_dir.is_null() {
                return None;
            }
            let folder = std::ffi::CStr::from_ptr((*found).pw_dir).to_bytes();
            Some(PathBuf::from(std::ffi::OsStr::from_bytes(folder)))
        }
    }

    /// Windows has one answer, and no variable changes it.
    #[cfg(not(unix))]
    fn account_home() -> Option<PathBuf> {
        None
    }

    /// Run a command purely to read its stdout. Returns an empty string on any
    /// failure — callers treat "could not tell" as "no information", never as
    /// "definitely nothing".
    #[cfg(target_os = "macos")]
    pub fn capture(program: &str, args: &[&str]) -> String {
        match std::process::Command::new(program).args(args).output() {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
            _ => String::new(),
        }
    }

    /// Mounted drives that belong to the computer, apart from the one `home`
    /// is on. Network drives never count, and neither does anything that can
    /// be unplugged: looking at one of those on its own accord would make
    /// macOS ask for permission nobody was expecting to give.
    pub fn other_drives(home: &Path) -> Vec<PathBuf> {
        if is_stand_in(home) {
            return Vec::new();
        }
        let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
            return Vec::new();
        };
        let mounts: Vec<(PathBuf, bool)> = disks
            .iter()
            .map(|d| (d.mount_point().to_path_buf(), d.is_removable()))
            .collect();
        apart_from_home(home, &mounts)
    }

    fn apart_from_home(home: &Path, mounts: &[(PathBuf, bool)]) -> Vec<PathBuf> {
        let at_home = mounts
            .iter()
            .map(|(mount, _)| mount)
            .filter(|mount| home.starts_with(mount))
            .max_by_key(|mount| mount.components().count());
        let mut others: Vec<PathBuf> = mounts
            .iter()
            .filter(|(mount, removable)| !removable && Some(mount) != at_home)
            // The system's own volumes are nobody's workspace.
            .filter(|(mount, _)| mount.parent().is_none() || mount.starts_with("/Volumes"))
            .filter(|(mount, _)| mount != Path::new("/"))
            .map(|(mount, _)| mount.clone())
            .collect();
        others.sort();
        others.dedup();
        others
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// `HOME` pointed at invented files has to be all it takes to keep real
        /// ones out of a trial or a recording.
        #[cfg(unix)]
        #[test]
        fn a_stand_in_home_leads_nowhere_else() {
            use crate::platform::Surroundings;
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path().join("home");
            std::fs::create_dir(&home).unwrap();
            assert!(is_stand_in(&home));
            assert!(other_drives(&home).is_empty());
            let around = Surroundings::of_current_user(home, Vec::new());
            assert_eq!((around.temporary, around.sessions), (None, None));

            // The account's own is not one, by whichever way it is reached.
            let own = account_home().unwrap();
            assert!(!is_stand_in(&own));
            let link = dir.path().join("me");
            std::os::unix::fs::symlink(&own, &link).unwrap();
            assert!(!is_stand_in(&link));
            let around = Surroundings::of_current_user(own, Vec::new());
            assert_eq!(around.temporary, resolved(&std::env::temp_dir()));
        }

        #[cfg(unix)]
        #[test]
        fn only_drives_that_stay_in_the_computer_are_looked_at_unasked() {
            let mounts = [
                ("/", false),
                ("/System/Volumes/Data", false),
                ("/Volumes/Work", false),
                ("/Volumes/Backup stick", true),
            ]
            .map(|(p, removable)| (PathBuf::from(p), removable));
            assert_eq!(
                apart_from_home(Path::new("/Users/me"), &mounts),
                [PathBuf::from("/Volumes/Work")]
            );
            // Somebody whose home was moved to the second drive.
            assert!(apart_from_home(std::path::Path::new("/Volumes/Work/me"), &mounts).is_empty());
        }

        #[cfg(windows)]
        #[test]
        fn only_drives_that_stay_in_the_computer_are_looked_at_unasked() {
            let mounts = [("C:\\", false), ("D:\\", false), ("E:\\", true)]
                .map(|(p, removable)| (PathBuf::from(p), removable));
            assert_eq!(
                apart_from_home(std::path::Path::new("C:\\Users\\me"), &mounts),
                [PathBuf::from("D:\\")]
            );
        }
    }
}

#[cfg(test)]
mod own_program_tests {
    use super::*;

    #[test]
    fn scuttle_protects_its_own_folder_but_not_the_one_it_was_started_from() {
        for (exe, protected) in [
            (
                "/Applications/Scuttle.app/Contents/MacOS/scuttle",
                "/Applications/Scuttle.app",
            ),
            (
                "/Users/me/AppData/Local/Scuttle/scuttle.exe",
                "/Users/me/AppData/Local/Scuttle",
            ),
            // Everything else in there is somebody's own.
            (
                "/Users/me/Downloads/scuttle.exe",
                "/Users/me/Downloads/scuttle.exe",
            ),
        ] {
            assert_eq!(own_program(Path::new(exe)), Path::new(protected));
        }
    }
}

/// A stub so the crate still compiles (and its tests still run) on platforms
/// Scuttle does not ship for yet. It reports no knowledge of anything, which
/// makes every detector conservative rather than wrong.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod unsupported {
    use super::*;

    pub struct UnsupportedPlatformService {
        home: PathBuf,
    }

    impl UnsupportedPlatformService {
        pub fn new() -> Self {
            Self { home: util::home() }
        }
    }

    impl PlatformService for UnsupportedPlatformService {
        fn name(&self) -> &'static str {
            "unsupported"
        }
        fn default_scan_roots(&self) -> Vec<KnownLocation> {
            vec![KnownLocation::new("Downloads", self.home.join("Downloads"))]
        }
        fn screenshot_locations(&self) -> Vec<PathBuf> {
            vec![self.home.join("Pictures")]
        }
        fn application_data_roots(&self) -> Vec<PathBuf> {
            vec![self.home.join(".local/share"), self.home.join(".cache")]
        }
        fn installed_apps(&self) -> Vec<InstalledApp> {
            Vec::new()
        }
        fn cache_rules(&self) -> Vec<CacheRule> {
            Vec::new()
        }
        fn game_libraries(&self) -> Vec<GameLibrary> {
            Vec::new()
        }
        fn reveal(&self, _path: &Path) -> crate::Result<()> {
            Err(crate::ScuttleError::Refused(
                "Revealing files is not supported on this platform yet.".into(),
            ))
        }
        fn quarantine_root(&self) -> PathBuf {
            self.home.join(".local/share/scuttle/quarantine")
        }
        fn data_dir(&self) -> PathBuf {
            self.home.join(".local/share/scuttle")
        }
        fn installer_extensions(&self) -> &'static [&'static str] {
            &["appimage", "deb", "rpm"]
        }
    }
}
