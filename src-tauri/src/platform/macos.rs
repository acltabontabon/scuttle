//! macOS.

use std::path::{Path, PathBuf};

use super::apps::{AppSource, InstalledApp};
use super::caches::{self, CacheRule};
use super::games::{self, GameLibrary};
use super::util;
use super::{InstallAreas, KnownLocation, PlatformService, Surroundings};
use crate::{Result, ScuttleError};

pub struct MacPlatformService {
    home: PathBuf,
}

impl MacPlatformService {
    pub fn new() -> Self {
        Self { home: util::home() }
    }

    /// Read `CFBundleIdentifier` and the display name out of an app bundle.
    fn read_bundle(path: &Path) -> Option<InstalledApp> {
        let info = path.join("Contents/Info.plist");
        let name_from_path = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();

        let (bundle_id, display_name) = match plist::Value::from_file(&info) {
            Ok(plist::Value::Dictionary(dict)) => {
                let get = |key: &str| {
                    dict.get(key)
                        .and_then(|v| v.as_string())
                        .map(str::to_string)
                };
                (
                    get("CFBundleIdentifier"),
                    get("CFBundleDisplayName").or_else(|| get("CFBundleName")),
                )
            }
            // A bundle without a readable Info.plist is still an installed
            // application; we just know less about it.
            _ => (None, None),
        };

        Some(InstalledApp {
            name: display_name.unwrap_or(name_from_path),
            bundle_id,
            publisher: None,
            install_location: Some(path.to_path_buf()),
            source: AppSource::Bundle,
        })
    }

    fn collect_bundles(root: &Path, depth: usize, out: &mut Vec<InstalledApp>) {
        let Ok(entries) = std::fs::read_dir(root) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() || !file_type.is_dir() {
                continue;
            }
            if path.extension().is_some_and(|e| e == "app") {
                if let Some(app) = Self::read_bundle(&path) {
                    out.push(app);
                }
            } else if depth > 0 {
                // Applications are often one folder deep (`/Applications/Utilities`).
                Self::collect_bundles(&path, depth - 1, out);
            }
        }
    }

    fn steam_root(&self) -> PathBuf {
        self.home.join("Library/Application Support/Steam")
    }
}

impl PlatformService for MacPlatformService {
    fn name(&self) -> &'static str {
        "macos"
    }

    fn surroundings(&self) -> Surroundings {
        Surroundings::of_current_user(self.home.clone(), self.game_libraries())
    }

    fn other_drives(&self) -> Vec<PathBuf> {
        util::other_drives(&self.home)
    }

    fn default_scan_roots(&self) -> Vec<KnownLocation> {
        [
            ("Downloads", "Downloads"),
            ("Desktop", "Desktop"),
            ("Application Support", "Library/Application Support"),
            ("Caches", "Library/Caches"),
            ("Logs", "Library/Logs"),
            ("Developer", "Library/Developer"),
            ("Screenshots", "Pictures/Screenshots"),
        ]
        .into_iter()
        .map(|(label, rel)| KnownLocation::new(label, self.home.join(rel)))
        .filter(|known| util::is_folder_or_away(&known.path))
        .collect()
    }

    fn screenshot_locations(&self) -> Vec<PathBuf> {
        let mut locations = vec![
            self.home.join("Desktop"),
            self.home.join("Pictures"),
            self.home.join("Pictures/Screenshots"),
            self.home.join("Downloads"),
        ];
        // The user may have moved the screenshot destination.
        let configured =
            util::capture("defaults", &["read", "com.apple.screencapture", "location"]);
        let configured = configured.trim();
        if !configured.is_empty() {
            let expanded = if let Some(rest) = configured.strip_prefix("~/") {
                self.home.join(rest)
            } else {
                PathBuf::from(configured)
            };
            locations.insert(0, expanded);
        }
        locations.retain(|p| p.is_dir());
        locations.dedup();
        locations
    }

    fn application_data_roots(&self) -> Vec<PathBuf> {
        [
            "Library/Application Support",
            "Library/Caches",
            "Library/Logs",
            "Library/Preferences",
            "Library/Saved Application State",
        ]
        .iter()
        .map(|rel| self.home.join(rel))
        .filter(|p| p.is_dir())
        .collect()
    }

    fn application_managed_roots(&self) -> Vec<PathBuf> {
        let mut roots = self.application_data_roots();
        // Xcode owns all of this, including the simulators' stock photo
        // libraries — which are otherwise a fine source of "duplicates"
        // nobody can do anything about.
        roots.push(self.home.join("Library/Developer"));
        // Two copies of an asset inside two installed games are the games'
        // business, not the user's.
        for library in self.game_libraries() {
            roots.extend(library.folders());
        }
        roots.retain(|path| path.is_dir());
        roots
    }

    fn installed_apps(&self) -> Vec<InstalledApp> {
        let mut apps = Vec::new();
        for root in [
            PathBuf::from("/Applications"),
            self.home.join("Applications"),
            PathBuf::from("/System/Applications"),
        ] {
            Self::collect_bundles(&root, 1, &mut apps);
        }
        for library in self.game_libraries() {
            for game in library.installed {
                apps.push(InstalledApp {
                    name: game.name,
                    bundle_id: None,
                    publisher: Some(library.kind.label().to_string()),
                    install_location: game.install_dir,
                    source: AppSource::GameLibrary,
                });
            }
        }
        apps
    }

    fn cache_rules(&self) -> Vec<CacheRule> {
        caches::rules_for_home(&self.home)
    }

    fn game_libraries(&self) -> Vec<GameLibrary> {
        let mut libraries = Vec::new();
        if let Some(steam) = games::read_steam_library(&self.steam_root()) {
            libraries.push(steam);
        }
        let epic_root = self
            .home
            .join("Library/Application Support/Epic/EpicGamesLauncher");
        if let Some(epic) = games::read_epic_library(&epic_root.join("Data/Manifests"), &epic_root)
        {
            libraries.push(epic);
        }
        let settled = libraries.into_iter().map(|l| l.settled(&self.home));
        settled.collect()
    }

    fn reveal(&self, path: &Path) -> Result<()> {
        let status = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .status()
            .map_err(ScuttleError::Io)?;
        if status.success() {
            Ok(())
        } else {
            Err(ScuttleError::Internal(
                "Finder would not open that location.".into(),
            ))
        }
    }

    fn open_page(&self, address: &'static str) -> Result<()> {
        let status = std::process::Command::new("open").arg(address).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(ScuttleError::Refused(
                "macOS could not open a browser for this page.".into(),
            ))
        }
    }

    fn open_folder(&self, path: &Path) -> Result<()> {
        let status = std::process::Command::new("open").arg(path).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(ScuttleError::Refused(
                "Finder could not open this folder.".into(),
            ))
        }
    }

    fn quarantine_root(&self) -> PathBuf {
        self.data_dir().join("Quarantine")
    }

    fn data_dir(&self) -> PathBuf {
        self.home.join("Library/Application Support/Scuttle")
    }

    fn installer_extensions(&self) -> &'static [&'static str] {
        &["dmg", "pkg", "mpkg", "iso"]
    }

    fn install_areas(&self) -> InstallAreas {
        let containers = [
            PathBuf::from("/Applications"),
            PathBuf::from("/System/Applications"),
            self.home.join("Applications"),
        ]
        .into_iter()
        .filter(|p| p.is_dir())
        .collect();
        InstallAreas {
            containers,
            explicit: Vec::new(),
            libraries: self
                .game_libraries()
                .iter()
                .flat_map(GameLibrary::folders)
                .collect(),
        }
        .settled(&self.home)
    }

    fn own_data_dirs(&self) -> Vec<PathBuf> {
        vec![
            self.data_dir(),
            self.quarantine_root(),
            // The webview's own storage, keyed by the application identifier.
            self.home.join("Library/WebKit/app.scuttle.desktop"),
            self.home.join("Library/Caches/app.scuttle.desktop"),
            self.home
                .join("Library/Application Support/app.scuttle.desktop"),
        ]
    }
}

/// From here on, opening a file whose contents are only in the cloud fails
/// instead of fetching it.
pub fn leave_the_cloud_alone() {
    use std::ffi::c_int;
    extern "C" {
        fn setiopolicy_np(kind: c_int, scope: c_int, policy: c_int) -> c_int;
    }
    const FETCH_ON_OPEN: c_int = 3;
    const WHOLE_PROCESS: c_int = 0;
    const OFF: c_int = 1;
    // SAFETY: three integers in, one out.
    if unsafe { setiopolicy_np(FETCH_ON_OPEN, WHOLE_PROCESS, OFF) } != 0 {
        tracing::warn!("macOS would not agree to leave files in the cloud where they are");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_agrees_to_leave_the_cloud_alone() {
        use std::ffi::c_int;
        extern "C" {
            fn getiopolicy_np(kind: c_int, scope: c_int) -> c_int;
        }
        leave_the_cloud_alone();
        // SAFETY: two integers in, one out.
        assert_eq!(unsafe { getiopolicy_np(3, 0) }, 1);
        // Files that are really here are read as ever.
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("here"), "yes").unwrap();
        assert_eq!(std::fs::read(tmp.path().join("here")).unwrap(), b"yes");
    }

    #[test]
    fn a_bundle_with_a_plist_is_read() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = tmp.path().join("Thing.app");
        std::fs::create_dir_all(bundle.join("Contents")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>com.example.thing</string>
  <key>CFBundleName</key><string>Thing</string>
</dict></plist>"#,
        )
        .unwrap();

        let app = MacPlatformService::read_bundle(&bundle).unwrap();
        assert_eq!(app.name, "Thing");
        assert_eq!(app.bundle_id.as_deref(), Some("com.example.thing"));
    }

    #[test]
    fn a_bundle_without_a_plist_still_counts_as_installed() {
        // Getting this wrong would mean treating a real app's data as a ghost.
        let tmp = tempfile::tempdir().unwrap();
        let bundle = tmp.path().join("Mystery.app");
        std::fs::create_dir_all(&bundle).unwrap();
        let app = MacPlatformService::read_bundle(&bundle).unwrap();
        assert_eq!(app.name, "Mystery");
        assert_eq!(app.bundle_id, None);
    }

    #[test]
    fn bundles_are_found_one_folder_deep() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("Utilities/Deep.app/Contents")).unwrap();
        std::fs::create_dir_all(tmp.path().join("Shallow.app/Contents")).unwrap();
        let mut out = Vec::new();
        MacPlatformService::collect_bundles(tmp.path(), 1, &mut out);
        let names: Vec<_> = out.iter().map(|a| a.name.as_str()).collect();
        assert!(names.contains(&"Deep"));
        assert!(names.contains(&"Shallow"));
    }

    #[test]
    fn the_real_machine_reports_some_applications() {
        // A smoke test against the host: if this returns nothing, ghost
        // detection would treat every leftover as orphaned.
        let service = MacPlatformService::new();
        assert!(
            !service.installed_apps().is_empty(),
            "no applications discovered on a real macOS machine"
        );
    }

    #[test]
    fn scan_roots_are_absolute_and_have_a_name() {
        for root in MacPlatformService::new().default_scan_roots() {
            assert!(root.path.is_absolute());
            assert!(!root.label.is_empty());
        }
    }
}
