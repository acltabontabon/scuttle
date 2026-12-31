//! A platform that knows exactly what you tell it to know.
//!
//! This is part of the public API on purpose: writing a detector means writing
//! tests for it, and those tests must not depend on which machine the suite
//! runs on or what happens to be installed there. See
//! `docs/writing-a-detector.md`.
//!
//! ```no_run
//! use scuttle_core::platform::testing::FixedPlatform;
//!
//! let platform = FixedPlatform::new("/tmp/fake-home")
//!     .with_app("Figma", Some("com.figma.Desktop"))
//!     .with_process("slack");
//! ```

use std::path::{Path, PathBuf};

use super::apps::{AppSource, InstalledApp};
use super::caches::CacheRule;
use super::games::GameLibrary;
use super::{InstallAreas, KnownLocation, PlatformService, Process, Processes, Surroundings};

#[derive(Clone)]
pub struct FixedPlatform {
    pub home: PathBuf,
    pub apps: Vec<InstalledApp>,
    pub caches: Vec<CacheRule>,
    pub libraries: Vec<GameLibrary>,
    pub processes: Vec<Process>,
    pub installer_extensions: &'static [&'static str],
    /// More application data roots, beyond the two every fixture home has.
    /// `AppData/Local` for a Windows-shaped fixture, for instance.
    pub extra_data_roots: Vec<PathBuf>,
    /// Folders whose every child is an installed application.
    pub install_containers: Vec<PathBuf>,
    /// Other built-in drives.
    pub drives: Vec<PathBuf>,
    /// Where a scan looks unless Settings says otherwise.
    pub usual_places: Vec<KnownLocation>,
}

impl FixedPlatform {
    pub fn new(home: impl Into<PathBuf>) -> FixedPlatform {
        let home = home.into();
        FixedPlatform {
            usual_places: vec![KnownLocation::new("Home", home.clone())],
            home,
            apps: Vec::new(),
            caches: Vec::new(),
            libraries: Vec::new(),
            processes: Vec::new(),
            // Both platforms' formats, so detector tests behave the same way
            // wherever the suite runs.
            installer_extensions: &["dmg", "pkg", "exe", "msi", "msix", "iso"],
            extra_data_roots: Vec::new(),
            install_containers: Vec::new(),
            drives: Vec::new(),
        }
    }

    pub fn with_app(mut self, name: &str, bundle_id: Option<&str>) -> Self {
        self.apps.push(InstalledApp {
            name: name.to_string(),
            bundle_id: bundle_id.map(str::to_string),
            publisher: None,
            install_location: None,
            source: AppSource::Bundle,
        });
        self
    }

    /// Treat `rel` (below home) as an application data root, the way
    /// `%LOCALAPPDATA%` is on Windows.
    pub fn with_data_root(mut self, rel: &str) -> Self {
        self.extra_data_roots.push(self.home.join(rel));
        self
    }

    /// Treat `rel` (below home) as a place applications are installed, the
    /// way `%LOCALAPPDATA%\Programs` or /Applications is.
    pub fn with_install_container(mut self, rel: &str) -> Self {
        self.install_containers.push(self.home.join(rel));
        self
    }

    pub fn with_library(mut self, library: GameLibrary) -> Self {
        self.libraries.push(library);
        self
    }

    pub fn with_cache_rule(mut self, rule: CacheRule) -> Self {
        self.caches.push(rule);
        self
    }

    /// Add a running process. Note that leaving the process list empty means
    /// "could not tell", not "nothing is running" — detectors are required to
    /// treat those differently.
    pub fn with_process(mut self, name: &str) -> Self {
        self.processes.push(Process::named(name));
        self
    }

    /// Add a running process that was started in `rel` (below home).
    pub fn with_process_in(mut self, name: &str, rel: &str) -> Self {
        self.processes.push(Process {
            cwd: Some(self.home.join(rel)),
            ..Process::named(name)
        });
        self
    }
}

impl PlatformService for FixedPlatform {
    fn home_dir(&self) -> PathBuf {
        self.home.clone()
    }

    fn name(&self) -> &'static str {
        "fixed"
    }

    /// Everything a real computer has, laid out below the fixture's home.
    fn surroundings(&self) -> Surroundings {
        Surroundings {
            logs: Some(self.home.join("Library/Logs")),
            temporary: Some(self.home.join("tmp")),
            sessions: Some(self.home.join("tmp/claude-501")),
            games: self.game_libraries(),
            ..Surroundings::of(self.home.clone())
        }
    }

    fn other_drives(&self) -> Vec<PathBuf> {
        self.drives.clone()
    }

    fn default_scan_roots(&self) -> Vec<KnownLocation> {
        self.usual_places.clone()
    }

    fn screenshot_locations(&self) -> Vec<PathBuf> {
        vec![
            self.home.join("Desktop"),
            self.home.join("Pictures"),
            self.home.join("Pictures/Screenshots"),
        ]
    }

    fn application_data_roots(&self) -> Vec<PathBuf> {
        [
            self.home.join("AppData"),
            self.home.join("Library/Application Support"),
        ]
        .into_iter()
        .chain(self.extra_data_roots.iter().cloned())
        .filter(|p| p.is_dir())
        .collect()
    }

    fn application_managed_roots(&self) -> Vec<PathBuf> {
        let mut roots = self.application_data_roots();
        roots.extend(self.game_libraries().iter().flat_map(GameLibrary::folders));
        roots
    }

    fn install_areas(&self) -> InstallAreas {
        InstallAreas {
            containers: self.install_containers.clone(),
            explicit: self
                .apps
                .iter()
                .filter_map(|a| a.install_location.clone())
                .collect(),
            libraries: self
                .game_libraries()
                .iter()
                .flat_map(GameLibrary::folders)
                .collect(),
        }
        .settled(&self.home)
    }

    fn installed_apps(&self) -> Vec<InstalledApp> {
        self.apps.clone()
    }

    fn cache_rules(&self) -> Vec<CacheRule> {
        self.caches.clone()
    }

    fn game_libraries(&self) -> Vec<GameLibrary> {
        let libraries = self.libraries.iter().cloned();
        libraries.map(|l| l.settled(&self.home)).collect()
    }

    fn running_processes(&self) -> Processes {
        Processes::new(self.processes.clone())
    }

    fn reveal(&self, _path: &Path) -> crate::Result<()> {
        Ok(())
    }

    fn quarantine_root(&self) -> PathBuf {
        self.home.join(".scuttle/quarantine")
    }

    fn data_dir(&self) -> PathBuf {
        self.home.join(".scuttle")
    }

    fn installer_extensions(&self) -> &'static [&'static str] {
        self.installer_extensions
    }
}
