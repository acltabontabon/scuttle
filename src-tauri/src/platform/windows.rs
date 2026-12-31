//! Windows.

use std::path::{Path, PathBuf};

use winreg::enums::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
};
use winreg::RegKey;

use super::apps::{AppSource, InstalledApp};
use super::caches::{self, CacheRule};
use super::games::{self, GameInstall, GameLibrary, LibraryKind};
use super::util;
use super::{InstallAreas, KnownLocation, PlatformService, Surroundings};
use crate::{Result, ScuttleError};

const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

pub struct WindowsPlatformService {
    home: PathBuf,
}

impl WindowsPlatformService {
    pub fn new() -> Self {
        Self { home: util::home() }
    }

    /// Walk one uninstall registry hive into installed applications.
    ///
    /// Both the 32- and 64-bit views are read: an application registered only
    /// in the WOW6432Node view would otherwise look uninstalled, and Scuttle
    /// would call its data a ghost.
    fn read_uninstall_hive(root: RegKey, flags: u32, out: &mut Vec<InstalledApp>) {
        let Ok(uninstall) = root.open_subkey_with_flags(UNINSTALL_KEY, KEY_READ | flags) else {
            return;
        };
        for name in uninstall.enum_keys().flatten() {
            let Ok(entry) = uninstall.open_subkey_with_flags(&name, KEY_READ | flags) else {
                continue;
            };
            // Update patches and system components are not applications.
            let system_component: u32 = entry.get_value("SystemComponent").unwrap_or(0);
            if system_component == 1 {
                continue;
            }
            let Ok(display_name) = entry.get_value::<String, _>("DisplayName") else {
                continue;
            };
            if display_name.trim().is_empty() {
                continue;
            }
            out.push(InstalledApp {
                name: display_name,
                bundle_id: None,
                publisher: entry.get_value::<String, _>("Publisher").ok(),
                install_location: entry
                    .get_value::<String, _>("InstallLocation")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .map(PathBuf::from),
                source: AppSource::Registry,
            });
        }
    }

    /// GOG and Ubisoft Connect list what they installed in the registry, one
    /// key per game. Their own installers are 32-bit, and so is the view.
    fn registered_games(
        kind: LibraryKind,
        key: &str,
        folder: &str,
        title: &str,
    ) -> Option<GameLibrary> {
        let list = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(key, KEY_READ | KEY_WOW64_32KEY)
            .ok()?;
        let mut unreadable = false;
        let mut installed = Vec::new();
        for id in list.enum_keys() {
            let game = id.ok().and_then(|id| {
                let entry = list
                    .open_subkey_with_flags(&id, KEY_READ | KEY_WOW64_32KEY)
                    .ok()?;
                let dir: String = entry.get_value(folder).ok()?;
                let dir =
                    PathBuf::from(dir.trim().trim_end_matches(['/', '\\']).replace('/', "\\"));
                let name = entry
                    .get_value::<String, _>(title)
                    .ok()
                    .filter(|name| !title.is_empty() && !name.trim().is_empty())
                    .or_else(|| Some(dir.file_name()?.to_string_lossy().into_owned()))?;
                Some(GameInstall {
                    name,
                    id,
                    install_dir: Some(dir),
                    unfinished: false,
                })
            });
            match game {
                Some(game) => installed.push(game),
                None => unreadable = true,
            }
        }
        let mut library = GameLibrary::from_records(kind, PathBuf::from(key), installed);
        if unreadable {
            library.gaps.push(format!(
                "Some of {}'s records could not be read",
                kind.label()
            ));
        }
        Some(library)
    }

    fn steam_root(&self) -> Option<PathBuf> {
        // Steam records its own location; fall back to the usual spot.
        let from_registry = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Valve\Steam")
            .ok()
            .and_then(|k| k.get_value::<String, _>("SteamPath").ok())
            .map(PathBuf::from);

        from_registry
            .into_iter()
            .chain([
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"C:\Program Files\Steam"),
            ])
            .find(|p| p.join("steamapps").is_dir())
            // Steam writes `c:/program files (x86)/steam`.
            .map(|p| crate::safety::paths::resolved(&p).unwrap_or(p))
    }

    fn local_app_data(&self) -> PathBuf {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.home.join("AppData\\Local"))
    }

    fn roaming_app_data(&self) -> PathBuf {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.home.join("AppData\\Roaming"))
    }
}

impl PlatformService for WindowsPlatformService {
    fn name(&self) -> &'static str {
        "windows"
    }

    fn surroundings(&self) -> Surroundings {
        Surroundings::of_current_user(self.home.clone(), self.game_libraries())
    }

    fn other_drives(&self) -> Vec<PathBuf> {
        util::other_drives(&self.home)
    }

    fn default_scan_roots(&self) -> Vec<KnownLocation> {
        let home = &self.home;
        let pictures = util::personal(home, dirs::picture_dir, "Pictures");
        let videos = util::personal(home, dirs::video_dir, "Videos");
        [
            (
                "Downloads",
                util::personal(home, dirs::download_dir, "Downloads"),
            ),
            (
                "Desktop",
                util::personal(home, dirs::desktop_dir, "Desktop"),
            ),
            ("Local app data", self.local_app_data()),
            ("Roaming app data", self.roaming_app_data()),
            ("LocalLow app data", home.join("AppData\\LocalLow")),
            ("Screenshots", pictures.join("Screenshots")),
            ("Captures", videos.join("Captures")),
        ]
        .into_iter()
        .map(|(label, path)| KnownLocation::new(label, path))
        .filter(|known| util::is_folder_or_away(&known.path))
        .collect()
    }

    fn screenshot_locations(&self) -> Vec<PathBuf> {
        let home = &self.home;
        let pictures = util::personal(home, dirs::picture_dir, "Pictures");
        let videos = util::personal(home, dirs::video_dir, "Videos");
        let mut locations = vec![
            pictures.join("Screenshots"),
            pictures,
            videos.join("Captures"),
            util::personal(home, dirs::desktop_dir, "Desktop"),
        ];
        locations.retain(|p| p.is_dir());
        locations
    }

    fn application_data_roots(&self) -> Vec<PathBuf> {
        [
            self.local_app_data(),
            self.roaming_app_data(),
            self.home.join("AppData\\LocalLow"),
        ]
        .into_iter()
        .filter(|p| p.is_dir())
        .collect()
    }

    fn application_managed_roots(&self) -> Vec<PathBuf> {
        let mut roots = self.application_data_roots();
        for library in self.game_libraries() {
            roots.extend(library.folders());
        }
        roots.retain(|path| path.is_dir());
        roots
    }

    fn install_areas(&self) -> InstallAreas {
        let mut containers = vec![self.local_app_data().join("Programs")];
        for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Some(dir) = std::env::var_os(var) {
                containers.push(PathBuf::from(dir));
            }
        }
        containers.retain(|p| p.is_dir());
        containers.dedup();

        // Install folders recorded by uninstallers. A record pointing at a
        // whole data root (some do: "InstallLocation = %LOCALAPPDATA%") would
        // swallow every application's data, so only specific folders count.
        let data_roots = self.application_data_roots();
        let explicit = self
            .installed_apps()
            .into_iter()
            .filter_map(|app| app.install_location)
            .map(|p| crate::safety::paths::normalize(&p))
            .filter(|p| {
                p.is_absolute()
                    && p.components().count() >= 4
                    && !data_roots
                        .iter()
                        .any(|root| crate::safety::paths::is_within(root, p))
            })
            .collect();
        InstallAreas {
            containers,
            explicit,
            libraries: self
                .game_libraries()
                .iter()
                .flat_map(GameLibrary::folders)
                .collect(),
        }
        .settled(&self.home)
    }

    fn installed_apps(&self) -> Vec<InstalledApp> {
        let mut apps = Vec::new();
        Self::read_uninstall_hive(
            RegKey::predef(HKEY_LOCAL_MACHINE),
            KEY_WOW64_64KEY,
            &mut apps,
        );
        Self::read_uninstall_hive(
            RegKey::predef(HKEY_LOCAL_MACHINE),
            KEY_WOW64_32KEY,
            &mut apps,
        );
        Self::read_uninstall_hive(RegKey::predef(HKEY_CURRENT_USER), 0, &mut apps);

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
        libraries.extend(Self::registered_games(
            LibraryKind::Gog,
            r"SOFTWARE\GOG.com\Games",
            "path",
            "gameName",
        ));
        libraries.extend(Self::registered_games(
            LibraryKind::Ubisoft,
            r"SOFTWARE\Ubisoft\Launcher\Installs",
            "InstallDir",
            "",
        ));
        if let Some(root) = self.steam_root() {
            if let Some(steam) = games::read_steam_library(&root) {
                libraries.push(steam);
            }
        }
        let epic_root = PathBuf::from(r"C:\ProgramData\Epic\EpicGamesLauncher");
        if let Some(epic) = games::read_epic_library(&epic_root.join("Data\\Manifests"), &epic_root)
        {
            libraries.push(epic);
        }
        let settled = libraries.into_iter().map(|l| l.settled(&self.home));
        settled.collect()
    }

    fn reveal(&self, path: &Path) -> Result<()> {
        use std::os::windows::process::CommandExt;

        // explorer.exe returns a non-zero exit code even on success, so the
        // status is deliberately not checked.
        //
        // `raw_arg` rather than `arg`, because Rust would quote any path
        // containing a space and explorer reads the quoted form as one
        // opaque token — it then opens Documents, or the user's profile,
        // rather than the folder that was asked for. Handing the string over
        // untouched is the only form explorer parses correctly, and a Windows
        // path cannot contain a quote character, so there is nothing to
        // escape.
        std::process::Command::new("explorer")
            .raw_arg(select_argument(path))
            .spawn()
            .map_err(ScuttleError::Io)?;
        Ok(())
    }

    fn open_page(&self, address: &'static str) -> Result<()> {
        std::process::Command::new("explorer")
            .arg(address)
            .spawn()?;
        Ok(())
    }

    fn open_folder(&self, path: &Path) -> Result<()> {
        std::process::Command::new("explorer").arg(path).spawn()?;
        Ok(())
    }

    fn quarantine_root(&self) -> PathBuf {
        self.data_dir().join("Quarantine")
    }

    fn data_dir(&self) -> PathBuf {
        self.local_app_data().join("Scuttle")
    }

    fn installer_extensions(&self) -> &'static [&'static str] {
        &["exe", "msi", "msix", "appx", "msp", "iso"]
    }

    fn own_data_dirs(&self) -> Vec<PathBuf> {
        vec![
            self.data_dir(),
            self.quarantine_root(),
            // The webview's own profile: the application identifier under
            // local app data. Scuttle is running out of it.
            self.local_app_data().join("app.scuttle.desktop"),
        ]
    }
}

/// The single argument explorer.exe expects in order to open a folder with
/// one item already selected.
///
/// Built from the path's own `OsStr` rather than `Display`, so a name that is
/// not valid Unicode still points at the file it came from instead of at a
/// row of replacement characters.
fn select_argument(path: &Path) -> std::ffi::OsString {
    let mut argument = std::ffi::OsString::from("/select,");
    argument.push(path.as_os_str());
    argument
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_spaces_reaches_explorer_whole() {
        // The bug this guards against is silent: explorer opens *a* window,
        // just not the right one, so nothing errors and the user is told the
        // file was revealed.
        let argument = select_argument(Path::new("C:\\Users\\Sam\\My Things\\note (1).txt"));
        assert_eq!(
            argument.to_string_lossy(),
            "/select,C:\\Users\\Sam\\My Things\\note (1).txt",
            "the argument must carry the path verbatim, with no quoting"
        );
    }

    #[test]
    fn the_registry_reports_some_installed_applications() {
        let mut apps = Vec::new();
        WindowsPlatformService::read_uninstall_hive(
            RegKey::predef(HKEY_LOCAL_MACHINE),
            KEY_WOW64_64KEY,
            &mut apps,
        );
        assert!(
            !apps.is_empty(),
            "no applications found in the uninstall hive"
        );
        assert!(apps.iter().all(|a| !a.name.trim().is_empty()));
    }

    #[test]
    fn scan_roots_are_absolute_and_have_a_name() {
        for root in WindowsPlatformService::new().default_scan_roots() {
            assert!(root.path.is_absolute());
            assert!(!root.label.is_empty());
        }
    }

    #[test]
    fn app_data_roots_are_discovered() {
        let service = WindowsPlatformService::new();
        assert!(!service.application_data_roots().is_empty());
    }
}
