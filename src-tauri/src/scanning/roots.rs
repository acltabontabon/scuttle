//! Which folders Scuttle looks at: one policy for scans, previews and the
//! move gate.
//!
//! A folder that cannot be looked at is left out, and the scan says so. It
//! never stops the others from being looked at.
use std::path::{Path, PathBuf};

use super::ScanOptions;
use crate::platform::{util, KnownLocation, PlatformService};
use crate::safety::{paths, ProtectedPaths};
use crate::storage::Settings;
use crate::workshop::Place;
use crate::{Result, ScuttleError};

pub fn default_stale_days() -> u32 {
    14
}

/// Names people and tools give the folder their projects live in. Looked into
/// however deep the projects are.
const WORKSPACES: [&str; 13] = [
    "Code",
    "Projects",
    "Workspace",
    "Workspaces",
    "Developer",
    "Development",
    "dev",
    "src",
    "repos",
    "git",
    "GitHub",
    "source/repos",
    "go/src",
];

/// Folders of a home, or of a drive, that hold other things. Everything in
/// them that is worth a look is looked at for its own sake.
const NOT_WORKSPACES: [&str; 32] = [
    "applications",
    "appdata",
    "library",
    "desktop",
    "documents",
    "downloads",
    "movies",
    "music",
    "pictures",
    "public",
    "videos",
    "contacts",
    "favorites",
    "links",
    "saved games",
    "searches",
    "3d objects",
    "dropbox",
    "google drive",
    "icloud drive",
    "nextcloud",
    "onedrive",
    "sync",
    "pcloud drive",
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "users",
    "recovery",
    "perflogs",
    "system volume information",
];

/// How many folders finding workspaces may open. It is a glance, not a scan.
const GLANCES: usize = 4000;

/// Where this person keeps projects, going by the usual names and by where
/// projects are: in their home, in their documents, and on every other drive
/// built into the computer. Drives that come and go are only looked at when
/// somebody adds a folder on one, or left a link to it.
fn common(platform: &dyn PlatformService) -> Vec<PathBuf> {
    let home = platform.home_dir();
    let mut found: Vec<PathBuf> = Vec::new();
    let mut glances = GLANCES;
    let documents = util::personal(&home, dirs::document_dir, "Documents");
    for base in [home, documents].into_iter().chain(platform.other_drives()) {
        found.extend(
            WORKSPACES
                .iter()
                .map(|name| base.join(name))
                .filter(|folder| util::is_folder_or_away(folder)),
        );
        let Some(place) = Place::read(&base) else {
            continue;
        };
        for name in place.dirs() {
            let folder = base.join(name);
            let lower = name.to_lowercase();
            if name.starts_with(['.', '$'])
                || NOT_WORKSPACES.contains(&lower.as_str())
                || lower.starts_with("onedrive")
                || found.iter().any(|known| paths::is_within(&folder, known))
            {
                continue;
            }
            if holds_projects(&folder, &mut glances) {
                found.push(folder);
            }
        }
    }
    deduplicate(found)
}

/// Is there a project here, or up to two levels down?
fn holds_projects(folder: &Path, glances: &mut usize) -> bool {
    let mut level = vec![folder.to_path_buf()];
    for _ in 0..3 {
        let mut below = Vec::new();
        for dir in level {
            if *glances == 0 {
                return false;
            }
            *glances -= 1;
            let Some(place) = Place::read(&dir) else {
                continue;
            };
            if place.is_project() {
                return true;
            }
            below.extend(
                place
                    .dirs()
                    .filter(|name| !name.starts_with('.'))
                    .map(|name| dir.join(name)),
            );
        }
        level = below;
    }
    false
}

pub fn deduplicate(mut roots: Vec<PathBuf>) -> Vec<PathBuf> {
    roots = roots.into_iter().map(|p| paths::normalize(&p)).collect();
    roots.sort_by_key(|p| p.components().count());
    let mut out: Vec<PathBuf> = Vec::new();
    for root in roots {
        if !out.iter().any(|p| paths::is_within(&root, p)) {
            out.push(root);
        }
    }
    out
}

/// Refuse a folder that must never become the area Scuttle may act in: a
/// filesystem or drive root, a folder directly beneath the system's
/// (`/Users`, `C:\Windows`), anything protected, or Scuttle's own storage. The
/// home folder itself is allowed: looking is harmless, and everything
/// structural inside it is still refused at the gate. So is `D:\Projects`:
/// on a second drive that is an ordinary place to keep work.
pub fn check(folder: &Path, protected: &ProtectedPaths) -> Result<()> {
    let normalized = paths::normalize(folder);
    let named = normalized
        .components()
        .filter(|c| matches!(c, std::path::Component::Normal(_)))
        .count();
    let too_close = named == 0 || (named == 1 && !is_on_second_drive(&normalized));
    if !normalized.is_absolute() || too_close {
        return Err(ScuttleError::Refused(format!(
            "{} is too close to the root of the disk for Scuttle to look after. Choose a \
             folder inside it.",
            folder.display()
        )));
    }
    let base = paths::link_check_base(&normalized, Some(protected.home()));
    if paths::elsewhere(&normalized, protected.home()).is_some()
        || paths::first_link_below(&normalized, &base).is_some()
    {
        return Err(ScuttleError::Refused(
            "Choose a real folder, not a link to another location.".into(),
        ));
    }
    // `/etc` is `/private/etc` too, and the rules know only one of the names.
    let real = paths::resolved(&normalized);
    for name in [Some(normalized), real].into_iter().flatten() {
        let mut chosen = protected.clone();
        chosen.approve(&name);
        if let Some(rule) = chosen.rule_for(&name) {
            return Err(ScuttleError::Refused(format!(
                "{} is protected ({}). Scuttle does not look there.",
                folder.display(),
                rule.name
            )));
        }
    }
    Ok(())
}

/// Check the folders somebody has just chosen, and save them by the name of
/// where they really are.
///
/// A folder to look in is also, after a scan, the boundary of what may be
/// moved. One that was fine when it was chosen and no longer is must not keep
/// the other settings from being saved: the next scan leaves it out and says
/// why.
pub fn settle_added(
    settings: &mut Settings,
    previous: &Settings,
    protected: &ProtectedPaths,
) -> Result<()> {
    let known: Vec<&PathBuf> = previous.folders().collect();
    for folder in settings.folders_mut() {
        if known.contains(&&*folder) {
            continue;
        }
        if let Some(place) = paths::elsewhere(folder, protected.home()) {
            *folder = place;
        }
        check(folder, protected)?;
    }
    Ok(())
}

/// A Windows drive letter other than the one the system started from.
fn is_on_second_drive(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let letter = match prefix.kind() {
        Prefix::Disk(letter) => letter.to_ascii_uppercase(),
        _ => return false,
    };
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    !system.to_ascii_uppercase().starts_with(char::from(letter))
}

/// Tells folders that can be looked at from those that cannot.
struct Sorter {
    protected: ProtectedPaths,
    /// What applications keep for themselves. A rule about one of these goes
    /// by where it belongs, so a link away from there is not followed.
    managed: Vec<PathBuf>,
    left_out: Vec<String>,
}

impl Sorter {
    fn new(platform: &dyn PlatformService, settings: &Settings) -> Sorter {
        let mut protected = ProtectedPaths::for_home(platform.home_dir());
        crate::platform::protect_own_files(&mut protected, platform);
        crate::dependency_cache::protect_managed(
            &mut protected,
            &settings.dependency_caches.locations,
        );
        Sorter {
            protected,
            managed: platform.application_managed_roots(),
            left_out: Vec::new(),
        }
    }

    /// The folder as it can be looked at. People move `Downloads` or `Code` to
    /// a bigger drive and leave a link behind: that is followed once, here,
    /// and from then on everything works with the place it leads to.
    fn admit(&mut self, folder: &Path, chosen: bool) -> Option<PathBuf> {
        let shown = folder.display();
        let leads_to = paths::elsewhere(folder, self.protected.home());
        let place = leads_to.clone().unwrap_or_else(|| paths::normalize(folder));
        let linked = paths::link_on_the_way(folder, self.protected.home()).is_some();
        let why = if linked && paths::resolved(folder).is_none() {
            format!("{shown} leads to a folder that is not there right now")
        } else {
            let refused = match &leads_to {
                Some(_) if self.managed.iter().any(|m| paths::is_within(folder, m)) => {
                    "Scuttle does not follow links in what applications keep".to_string()
                }
                _ => match check(&place, &self.protected) {
                    Ok(()) => return Some(place),
                    Err(why) => why.to_string().trim_end_matches('.').to_string(),
                },
            };
            match &leads_to {
                Some(place) => format!("{shown} leads to {}. {refused}", place.display()),
                // Nobody asked for the usual places. That Scuttle keeps out of
                // a cloud folder is no gap in what it was meant to look at.
                None if !chosen => return None,
                // It goes through what a launcher keeps in a way of its own.
                None if self.managed.iter().any(|m| paths::same(m, folder)) => return None,
                None => refused,
            }
        };
        if !self.left_out.contains(&why) {
            self.left_out.push(why);
        }
        None
    }

    fn usual(&mut self, platform: &dyn PlatformService) -> Vec<KnownLocation> {
        platform
            .default_scan_roots()
            .into_iter()
            .filter_map(|known| {
                Some(KnownLocation {
                    path: self.admit(&known.path, false)?,
                    ..known
                })
            })
            .collect()
    }

    fn projects(&mut self, platform: &dyn PlatformService, settings: &Settings) -> Vec<PathBuf> {
        let (folders, chosen) = match settings.developer_roots.as_slice() {
            [] => (common(platform), false),
            folders => (folders.to_vec(), true),
        };
        let admitted = folders.iter().filter_map(|f| self.admit(f, chosen));
        deduplicate(admitted.collect())
    }
}

/// Where Scuttle looks when nobody said otherwise, as Settings shows it.
pub fn usual(platform: &dyn PlatformService, settings: &Settings) -> Vec<KnownLocation> {
    Sorter::new(platform, settings).usual(platform)
}

/// Where projects are looked for.
pub fn projects(platform: &dyn PlatformService, settings: &Settings) -> Vec<PathBuf> {
    Sorter::new(platform, settings).projects(platform, settings)
}

/// Where to look, as Settings has it. Every scan asks this: a rummage, a
/// background check and a dry run must not differ in where they look.
pub fn resolve(platform: &dyn PlatformService, settings: &Settings) -> ScanOptions {
    let mut sorter = Sorter::new(platform, settings);
    let enabled = settings.look_in_projects;
    let developer_roots = if enabled {
        sorter.projects(platform, settings)
    } else {
        Vec::new()
    };
    let usual = settings.scan_roots.is_empty();
    let mut roots: Vec<PathBuf> = if usual {
        let places = sorter.usual(platform).into_iter();
        places.map(|known| known.path).collect()
    } else {
        let folders = settings.scan_roots.iter();
        folders.filter_map(|f| sorter.admit(f, true)).collect()
    };
    let organization_roots = platform
        .organization_roots()
        .into_iter()
        .filter(|folder| {
            let place = paths::elsewhere(folder, sorter.protected.home());
            let place = place.as_deref().unwrap_or(folder);
            usual || roots.iter().any(|root| paths::is_within(place, root))
        })
        .collect();
    let added = settings.added_roots.iter();
    roots.extend(added.filter_map(|f| sorter.admit(f, true)));
    ScanOptions {
        organization_roots,
        roots: deduplicate(roots),
        developer_roots,
        left_out: sorter.left_out,
        include_developer_debris: enabled,
        developer_stale_days: match settings.developer_stale_days {
            14 | 30 | 60 => settings.developer_stale_days,
            _ => 14,
        },
        dependency_cache_locations: settings.dependency_caches.locations.clone(),
        heavy_threshold: settings.heavy_threshold,
        everywhere: true,
        ..Default::default()
    }
}

impl ScanOptions {
    /// Why there is not a single folder to look at.
    pub fn nowhere_to_look(&self) -> ScuttleError {
        let mut why = self.left_out.clone();
        why.push("There is nowhere to look. Choose a folder in Settings.".into());
        ScuttleError::Refused(why.join(". "))
    }

    pub fn all_roots(&self) -> Vec<PathBuf> {
        deduplicate(
            self.roots
                .iter()
                .chain(
                    self.developer_roots
                        .iter()
                        .filter(|_| self.include_developer_debris),
                )
                .cloned()
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::games::read_steam_library;
    use crate::platform::testing::FixedPlatform;

    fn touch(path: PathBuf) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    #[test]
    fn projects_are_found_by_the_folders_they_are_in_and_not_by_a_list_of_names() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let drive = temp.path().join("D");
        for project in [
            "Workspace/deep/down/below/app/Cargo.toml",
            "clients/acme/site/package.json",
            "lonely-app/pyproject.toml",
            "Documents/Unreal Projects/Racer/Racer.uproject",
        ] {
            touch(home.join(project));
        }
        touch(drive.join("games-i-make/platformer/project.godot"));
        // Not somebody's workspace, whatever is in it.
        touch(home.join("Library/Something/package.json"));
        touch(home.join(".cache/thing/package.json"));
        touch(home.join("Recipes/soup/tomato.txt"));
        touch(drive.join("Windows/System32/package.json"));
        let mut platform = FixedPlatform::new(&home);
        platform.drives = vec![drive.clone()];
        let mut found = common(&platform);
        found.sort();
        let mut expected = vec![
            drive.join("games-i-make"),
            home.join("Documents/Unreal Projects"),
            home.join("Workspace"),
            home.join("clients"),
            home.join("lonely-app"),
        ];
        expected.sort();
        assert_eq!(found, expected);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_has_to_be_somewhere_scuttle_can_look_after() {
        let protected = ProtectedPaths::for_home("/home/tester");
        let fits = |folder: &str| check(Path::new(folder), &protected).is_ok();
        assert!(!fits("/"));
        assert!(!fits("/home"));
        assert!(!fits("relative/path"));
        assert!(!fits("/home/tester/.ssh"));
        assert!(fits("/home/tester"));
        assert!(fits("/home/tester/Downloads"));
        // A second name for `/private/etc`.
        #[cfg(target_os = "macos")]
        assert!(!fits("/etc/ssh"));
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_has_to_be_somewhere_scuttle_can_look_after_on_windows() {
        let protected = ProtectedPaths::for_home(r"C:\Users\tester");
        let fits = |folder: &str| check(Path::new(folder), &protected).is_ok();
        assert!(!fits(r"C:\"));
        assert!(!fits(r"C:\Users"));
        assert!(!fits(r"D:\"));
        assert!(fits(r"D:\Projects"));
        assert!(!fits(r"D:\$Recycle.Bin"));
        assert!(!fits(r"Users\tester"));
        assert!(!fits(r"C:\Users\tester\.ssh"));
        assert!(!fits(r"\\?\C:\Users\tester\.ssh"));
        assert!(fits(r"C:\Users\tester"));
        assert!(fits(r"C:\Users\tester\Downloads"));
    }

    fn link(at: PathBuf, to: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, at).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(to, at).unwrap();
    }

    /// A home folder with the usual places, and a drive of its own.
    struct Home {
        _temp: tempfile::TempDir,
        home: PathBuf,
        drive: PathBuf,
    }

    impl Home {
        fn new() -> Home {
            let temp = tempfile::tempdir().unwrap();
            let base = paths::resolved(temp.path()).unwrap();
            let (home, drive) = (base.join("home"), base.join("drive"));
            for folder in ["Desktop", "Library/Application Support"] {
                std::fs::create_dir_all(home.join(folder)).unwrap();
            }
            std::fs::create_dir_all(&drive).unwrap();
            Home {
                _temp: temp,
                home,
                drive,
            }
        }

        fn looks_at(&self, settings: &Settings) -> ScanOptions {
            let mut platform = FixedPlatform::new(&self.home);
            platform.usual_places = ["Downloads", "Desktop", "Library/Application Support"]
                .into_iter()
                .map(|rel| KnownLocation::new(rel, self.home.join(rel)))
                .collect();
            resolve(&platform, settings)
        }
    }

    #[test]
    fn folders_that_moved_to_another_drive_are_looked_at_where_they_are_now() {
        let h = Home::new();
        std::fs::create_dir_all(h.drive.join("Downloads")).unwrap();
        touch(h.drive.join("Work/app/Cargo.toml"));
        link(h.home.join("Downloads"), &h.drive.join("Downloads"));
        link(h.home.join("Code"), &h.drive.join("Work"));
        let options = h.looks_at(&Settings::default());
        assert!(options.roots.contains(&h.drive.join("Downloads")));
        assert!(!options.roots.contains(&h.home.join("Downloads")));
        assert_eq!(options.developer_roots, [h.drive.join("Work")]);
        assert_eq!(options.left_out, [""; 0]);
        // The same goes for a folder that was chosen before it moved.
        let options = h.looks_at(&Settings {
            scan_roots: vec![h.home.join("Downloads")],
            developer_roots: vec![h.home.join("Code/app")],
            ..Default::default()
        });
        assert_eq!(options.roots, [h.drive.join("Downloads")]);
        assert_eq!(options.developer_roots, [h.drive.join("Work/app")]);
    }

    #[test]
    fn what_cannot_be_looked_at_is_named_and_stops_nothing_else() {
        let h = Home::new();
        std::fs::create_dir_all(h.home.join(".ssh")).unwrap();
        std::fs::create_dir_all(h.home.join("Dropbox/Code")).unwrap();
        std::fs::create_dir_all(h.drive.join("Support")).unwrap();
        link(h.home.join("Downloads"), &h.drive.join("unplugged"));
        link(h.home.join("Code"), &h.home.join("Dropbox/Code"));
        let support = h.home.join("Library/Application Support");
        std::fs::remove_dir(&support).unwrap();
        link(support, &h.drive.join("Support"));
        let options = h.looks_at(&Settings {
            added_roots: vec![h.home.join(".ssh")],
            ..Default::default()
        });
        assert_eq!(options.roots, [h.home.join("Desktop")]);
        assert!(options.developer_roots.is_empty());
        let said = options.left_out.join("\n");
        assert_eq!(options.left_out.len(), 4, "{said}");
        for words in [
            "leads to a folder that is not there right now",
            "is protected (Cloud sync folder)",
            "does not follow links in what applications keep",
            "is protected (SSH keys)",
        ] {
            assert!(said.contains(words), "{words} is missing from {said}");
        }
    }

    #[test]
    fn a_folder_that_is_not_there_is_left_to_the_scan_to_report() {
        let h = Home::new();
        let away = h.drive.join("unplugged/Archive");
        let options = h.looks_at(&Settings {
            added_roots: vec![away.clone()],
            ..Default::default()
        });
        assert!(options.roots.contains(&away));
        assert_eq!(options.left_out, [""; 0]);
    }

    #[test]
    fn keeping_out_of_a_cloud_folder_is_no_gap_unless_somebody_asked_for_it() {
        let h = Home::new();
        let desktop = h.home.join("OneDrive/Desktop");
        std::fs::create_dir_all(&desktop).unwrap();
        let mut platform = FixedPlatform::new(&h.home);
        platform.usual_places = vec![
            KnownLocation::new("Desktop", desktop.clone()),
            KnownLocation::new("Downloads", h.home.join("Desktop")),
        ];
        let options = resolve(&platform, &Settings::default());
        assert_eq!(options.roots, [h.home.join("Desktop")]);
        assert_eq!(options.left_out, [""; 0]);
        let shown = usual(&platform, &Settings::default());
        assert_eq!(shown.len(), 1, "Settings offers what can be looked at");
        let options = resolve(
            &platform,
            &Settings {
                scan_roots: vec![desktop],
                ..Default::default()
            },
        );
        assert!(options.roots.is_empty());
        assert_eq!(options.left_out.len(), 1);
        let why = options.nowhere_to_look().to_string();
        assert!(why.contains("Cloud sync folder"), "{why}");
    }

    #[test]
    fn a_folder_is_checked_when_it_is_chosen_and_not_every_time_something_is_saved() {
        let h = Home::new();
        for folder in ["Work", "Private"] {
            std::fs::create_dir_all(h.drive.join(folder)).unwrap();
        }
        std::fs::create_dir_all(h.home.join(".ssh")).unwrap();
        link(h.home.join("Work"), &h.drive.join("Work"));
        let protected = ProtectedPaths::for_home(&h.home);
        let adding = |folder: PathBuf, previous: &Settings| {
            let mut settings = previous.clone();
            settings.added_roots.push(folder);
            settle_added(&mut settings, previous, &protected).map(|()| settings.added_roots)
        };
        // Chosen through its link, saved as what it is.
        let nothing = Settings::default();
        assert_eq!(
            adding(h.home.join("Work"), &nothing).unwrap(),
            [h.drive.join("Work")]
        );
        assert!(adding(h.home.join(".ssh"), &nothing).is_err());
        assert!(adding(h.home.parent().unwrap().join("nowhere"), &nothing).is_ok());
        // This one was chosen before anybody knew better.
        let before = Settings {
            developer_roots: vec![h.home.join(".ssh")],
            ..Default::default()
        };
        assert!(adding(h.drive.join("Private"), &before).is_ok());
    }

    #[test]
    fn a_library_somebody_chose_is_not_reported_as_left_out() {
        let h = Home::new();
        let steamapps = h.home.join("Applications/Steam/steamapps");
        std::fs::create_dir_all(steamapps.join("common")).unwrap();
        let mut platform = FixedPlatform::new(&h.home);
        platform.libraries = read_steam_library(&h.home.join("Applications/Steam"))
            .into_iter()
            .collect();
        let settings = Settings {
            scan_roots: vec![
                h.home.join("Desktop"),
                steamapps,
                h.home.join("Library/Keychains"),
            ],
            ..Default::default()
        };
        let options = resolve(&platform, &settings);
        assert!(options.roots.contains(&h.home.join("Desktop")));
        let others = options.left_out.join("\n");
        assert!(!others.contains("steamapps"), "{others}");
        #[cfg(target_os = "macos")]
        assert!(others.contains("Keychains"), "{others}");
    }

    #[test]
    fn added_folders_come_on_top_of_the_usual_ones() {
        let h = Home::new();
        std::fs::create_dir_all(h.drive.join("Archive")).unwrap();
        let settings = Settings {
            added_roots: vec![h.drive.join("Archive")],
            ..Default::default()
        };
        let options = h.looks_at(&settings);
        assert!(options.roots.contains(&h.home.join("Desktop")));
        assert!(options.roots.contains(&h.drive.join("Archive")));
        // Sorting loose files is still about the usual places, all of them.
        assert_eq!(options.organization_roots.len(), 3);
    }

    #[test]
    fn projects_can_be_left_out() {
        let temp = tempfile::tempdir().unwrap();
        for rel in ["Code", "Workspace", "source/repos"] {
            std::fs::create_dir_all(temp.path().join(rel)).unwrap();
        }
        let platform = FixedPlatform::new(temp.path());
        let mut settings = Settings {
            look_in_projects: false,
            ..Default::default()
        };
        assert!(resolve(&platform, &settings).developer_roots.is_empty());
        settings.look_in_projects = true;
        let options = resolve(&platform, &settings);
        assert_eq!(options.developer_roots.len(), 3);
        assert_eq!(options.developer_stale_days, 14);
        assert!(options.everywhere);
    }

    #[test]
    fn custom_locations_replace_common_defaults_and_overlap_is_deduplicated() {
        let platform = FixedPlatform::new("/fixture/home");
        // A path on Windows is only complete with a drive.
        let custom = PathBuf::from(if cfg!(windows) {
            r"C:\fixture\custom"
        } else {
            "/fixture/custom"
        });
        let settings = Settings {
            developer_stale_days: 60,
            developer_roots: vec![custom.clone(), custom.join("nested")],
            ..Default::default()
        };
        let options = resolve(&platform, &settings);
        assert_eq!(options.developer_roots, vec![custom]);
        assert_eq!(options.developer_stale_days, 60);
    }

    #[test]
    fn settings_from_before_projects_were_looked_at_get_the_new_default() {
        // It used to be something to switch on, so every older copy says it is
        // off whether or not anybody ever decided that.
        let settings: Settings =
            serde_json::from_str(r#"{"appearance":"dark","include_developer_debris":false}"#)
                .unwrap();
        assert!(settings.look_in_projects);
        assert_eq!(settings.developer_stale_days, 14);
        assert!(settings.developer_roots.is_empty());
    }
}
