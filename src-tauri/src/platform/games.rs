//! Game libraries.
//!
//! "I uninstalled this six months ago, why is 8 GB still here?" is the
//! question Scuttle most wants to answer well. Answering it means reading the
//! launchers' own installation records rather than guessing from folder names.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::safety::paths;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryKind {
    Steam,
    Epic,
    Gog,
    Ubisoft,
}

impl LibraryKind {
    pub fn label(&self) -> &'static str {
        match self {
            LibraryKind::Steam => "Steam",
            LibraryKind::Epic => "Epic Games",
            LibraryKind::Gog => "GOG",
            LibraryKind::Ubisoft => "Ubisoft Connect",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct GameInstall {
    pub name: String,
    /// Steam appid or Epic catalog item id.
    pub id: String,
    pub install_dir: Option<PathBuf>,
    /// Being installed, updated or moved, or waiting to be.
    pub unfinished: bool,
}

/// One launcher's view of the machine: where its games live and which of them
/// are currently installed.
#[derive(Debug, Clone)]
pub struct GameLibrary {
    pub kind: LibraryKind,
    /// The launcher's own root.
    pub root: PathBuf,
    /// Directories the launcher installs games into.
    pub install_roots: Vec<PathBuf>,
    pub installed: Vec<GameInstall>,
    /// What could not be read, in words for a person. While there is anything
    /// here, a game missing from `installed` may be installed all the same.
    pub gaps: Vec<String>,
}

impl GameLibrary {
    /// What a launcher says is installed, for the ones that keep a plain list.
    pub fn from_records(kind: LibraryKind, root: PathBuf, installed: Vec<GameInstall>) -> Self {
        let mut library = GameLibrary {
            kind,
            root,
            install_roots: Vec::new(),
            installed,
            gaps: Vec::new(),
        };
        for game in &library.installed {
            let Some(dir) = &game.install_dir else {
                continue;
            };
            if let Some(parent) = dir.parent().filter(|p| p.parent().is_some()) {
                if !library.install_roots.iter().any(|r| r == parent) {
                    library.install_roots.push(parent.to_path_buf());
                }
            }
            if !dir.exists() {
                library.gaps.push(format!(
                    "{} says {} is installed, but its folder is not there right now",
                    kind.label(),
                    game.name
                ));
            }
        }
        library
    }

    /// The library where it really is. People move one to a bigger drive and
    /// leave a link behind: the launcher goes on using the old name, and it
    /// must not look as if the same game were in two places.
    pub fn settled(mut self, home: &Path) -> Self {
        let mut roots: Vec<PathBuf> = Vec::new();
        for root in &self.install_roots {
            let settled = match (self.kind, root.parent(), root.file_name()) {
                // `common` belongs together with what is next to it.
                (LibraryKind::Steam, Some(steamapps), Some(common)) => {
                    paths::elsewhere(steamapps, home).map(|place| place.join(common))
                }
                _ => paths::elsewhere(root, home),
            };
            let settled = settled.unwrap_or_else(|| root.clone());
            if !roots.iter().any(|known| paths::same(known, &settled)) {
                roots.push(settled);
            }
        }
        self.install_roots = roots;
        // An installed game is one by either name.
        let again: Vec<GameInstall> = self
            .installed
            .iter()
            .filter_map(|game| {
                let place = paths::elsewhere(game.install_dir.as_ref()?, home)?;
                Some(GameInstall {
                    install_dir: Some(place),
                    ..game.clone()
                })
            })
            .collect();
        self.installed.extend(again);
        self
    }

    /// The folders that are the launcher's own, with everything it keeps in
    /// them: for Steam `steamapps`, where `common` is only one of several.
    pub fn folders(&self) -> Vec<PathBuf> {
        self.install_roots
            .iter()
            .map(|root| match (self.kind, root.parent()) {
                (LibraryKind::Steam, Some(steamapps)) => steamapps.to_path_buf(),
                _ => root.clone(),
            })
            .collect()
    }

    /// Does an installed game live in, or around, this folder?
    pub fn owns(&self, folder: &Path) -> bool {
        self.installed.iter().any(|game| {
            game.install_dir
                .as_ref()
                .is_some_and(|dir| paths::is_within(dir, folder) || paths::is_within(folder, dir))
        }) || (self
            .install_roots
            .iter()
            .any(|root| folder.parent() == Some(root))
            && folder
                .file_name()
                .is_some_and(|name| self.has_install_dir(&name.to_string_lossy())))
    }

    /// Is the launcher in the middle of something with this game?
    pub fn is_unfinished(&self, id: &str) -> bool {
        self.installed.iter().any(|g| g.id == id && g.unfinished)
    }

    pub fn is_unfinished_at(&self, folder: &Path) -> bool {
        self.installed
            .iter()
            .any(|g| g.unfinished && g.install_dir.as_deref() == Some(folder))
    }

    /// Is a title with this folder name currently installed?
    pub fn has_install_dir(&self, folder_name: &str) -> bool {
        let needle = super::apps::normalize_name(folder_name);
        self.installed.iter().any(|g| {
            g.install_dir
                .as_ref()
                .and_then(|d| d.file_name())
                .map(|n| super::apps::normalize_name(&n.to_string_lossy()) == needle)
                .unwrap_or(false)
                || super::apps::normalize_name(&g.name) == needle
        })
    }

    pub fn has_app_id(&self, id: &str) -> bool {
        self.installed.iter().any(|g| g.id == id)
    }
}

// ---------------------------------------------------------------------------
// Steam
// ---------------------------------------------------------------------------

/// Read a Steam installation rooted at `steam_root`.
pub fn read_steam_library(steam_root: &Path) -> Option<GameLibrary> {
    let steamapps = steam_root.join("steamapps");
    if !steamapps.is_dir() {
        return None;
    }

    // Steam can spread games over several volumes; libraryfolders.vdf is the
    // index. If it is missing or unreadable we still know about the default,
    // and that we do not know about the rest.
    let mut library_paths = vec![steam_root.to_path_buf()];
    let mut gaps = Vec::new();
    match std::fs::read_to_string(steamapps.join("libraryfolders.vdf")) {
        Ok(text) => {
            let listed: Vec<PathBuf> = vdf::pairs(&text)
                .into_iter()
                .filter(|(key, _)| key == "path")
                .map(|(_, value)| PathBuf::from(value))
                .collect();
            if listed.is_empty() {
                gaps.push("Steam's list of its libraries makes no sense".to_string());
            }
            for path in listed {
                if !path.join("steamapps").is_dir() {
                    gaps.push(format!(
                        "The Steam library at {} is not there right now",
                        path.display()
                    ));
                } else if !library_paths.iter().any(|known| paths::same(known, &path)) {
                    library_paths.push(path);
                }
            }
        }
        Err(_) => gaps.push("Steam's list of its libraries could not be read".to_string()),
    }

    let mut installed: Vec<GameInstall> = Vec::new();
    let mut install_roots = Vec::new();

    for library in &library_paths {
        let apps_dir = library.join("steamapps");
        install_roots.push(apps_dir.join("common"));

        let Ok(entries) = std::fs::read_dir(&apps_dir) else {
            gaps.push(format!(
                "The Steam library at {} could not be read",
                library.display()
            ));
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
                continue;
            }
            let game = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| parse_app_manifest(&text, &apps_dir.join("common")));
            match game {
                // A game whose folder is missing may have had it renamed, and
                // then a folder nobody claims may be that game.
                Some(game) if game.install_dir.as_ref().is_some_and(|dir| !dir.exists()) => {
                    if !game.unfinished {
                        gaps.push(format!(
                            "Steam says {} is installed, but its folder is not there",
                            game.name
                        ));
                    }
                    installed.push(game);
                }
                Some(game) => installed.push(game),
                None => gaps.push(format!("Steam's record {name} could not be read")),
            }
        }
    }

    Some(GameLibrary {
        kind: LibraryKind::Steam,
        root: steam_root.to_path_buf(),
        install_roots,
        installed,
        gaps,
    })
}

/// Pull the fields Scuttle needs out of an `appmanifest_*.acf`.
pub fn parse_app_manifest(text: &str, common_dir: &Path) -> Option<GameInstall> {
    let fields: HashMap<String, String> = vdf::pairs(text)
        .into_iter()
        .map(|(k, v)| (k.to_lowercase(), v))
        .collect();

    let id = fields.get("appid")?.clone();
    let name = fields
        .get("name")
        .cloned()
        .or_else(|| fields.get("installdir").cloned())?;
    let install_dir = fields.get("installdir").map(|d| common_dir.join(d));
    // 4 is "fully installed" and nothing else; every other bit is something
    // Steam still means to do.
    let unfinished = fields.get("stateflags").is_some_and(|flags| flags != "4");

    Some(GameInstall {
        name,
        id,
        install_dir,
        unfinished,
    })
}

/// A forgiving reader for Valve's key-value format.
///
/// Scuttle only ever needs flat `"key" "value"` pairs, so this deliberately
/// ignores nesting rather than building a tree it would not use.
pub mod vdf {
    /// Every quoted key/value pair in the document, in order.
    pub fn pairs(text: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for line in text.lines() {
            let mut strings = Vec::new();
            let mut chars = line.chars().peekable();
            let mut current: Option<String> = None;
            while let Some(c) = chars.next() {
                match c {
                    '"' => match current.take() {
                        Some(s) => strings.push(s),
                        None => current = Some(String::new()),
                    },
                    '\\' => {
                        // Valve escapes backslashes in Windows paths.
                        if let Some(next) = chars.next() {
                            if let Some(buf) = current.as_mut() {
                                match next {
                                    'n' => buf.push('\n'),
                                    't' => buf.push('\t'),
                                    other => buf.push(other),
                                }
                            }
                        }
                    }
                    other => {
                        if let Some(buf) = current.as_mut() {
                            buf.push(other);
                        }
                    }
                }
            }
            if strings.len() >= 2 {
                out.push((strings[0].clone(), strings[1].clone()));
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Epic Games
// ---------------------------------------------------------------------------

/// Epic records one JSON `.item` manifest per installed title.
pub fn read_epic_library(manifest_dir: &Path, root: &Path) -> Option<GameLibrary> {
    if !manifest_dir.is_dir() {
        return None;
    }
    let mut installed = Vec::new();
    let mut unreadable = 0;
    for entry in std::fs::read_dir(manifest_dir).ok()?.flatten() {
        let path = entry.path();
        if path.extension().map(|e| e != "item").unwrap_or(true) {
            continue;
        }
        match std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| parse_epic_manifest(&text))
        {
            Some(game) => installed.push(game),
            None => unreadable += 1,
        }
    }
    let mut library = GameLibrary::from_records(LibraryKind::Epic, root.to_path_buf(), installed);
    if unreadable > 0 {
        library.gaps.push(format!(
            "{unreadable} of Epic's install records could not be read"
        ));
    }
    Some(library)
}

pub fn parse_epic_manifest(text: &str) -> Option<GameInstall> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let name = value
        .get("DisplayName")
        .and_then(|v| v.as_str())
        .or_else(|| value.get("AppName").and_then(|v| v.as_str()))?
        .to_string();
    let id = value
        .get("CatalogItemId")
        .or_else(|| value.get("AppName"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let install_dir = value
        .get("InstallLocation")
        .and_then(|v| v.as_str())
        .map(PathBuf::from);
    Some(GameInstall {
        name,
        id,
        install_dir,
        unfinished: value
            .get("bIsIncompleteInstall")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"
"AppState"
{
    "appid"        "1091500"
    "Universe"     "1"
    "name"         "Cyberpunk 2077"
    "StateFlags"   "4"
    "installdir"   "Cyberpunk 2077"
    "LastUpdated"  "1700000000"
    "SizeOnDisk"   "72000000000"
}
"#;

    #[test]
    fn an_app_manifest_yields_name_id_and_folder() {
        let game = parse_app_manifest(MANIFEST, Path::new("/steam/steamapps/common")).unwrap();
        assert_eq!(game.name, "Cyberpunk 2077");
        assert_eq!(game.id, "1091500");
        assert_eq!(
            game.install_dir.unwrap(),
            PathBuf::from("/steam/steamapps/common/Cyberpunk 2077")
        );
    }

    #[test]
    fn vdf_reads_escaped_windows_paths() {
        let text = r#"
"libraryfolders"
{
    "0"
    {
        "path"    "C:\\Program Files (x86)\\Steam"
    }
    "1"
    {
        "path"    "D:\\SteamLibrary"
    }
}
"#;
        let paths: Vec<String> = vdf::pairs(text)
            .into_iter()
            .filter(|(k, _)| k == "path")
            .map(|(_, v)| v)
            .collect();
        assert_eq!(
            paths,
            vec![r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]
        );
    }

    #[test]
    fn vdf_ignores_structure_it_does_not_need() {
        let pairs = vdf::pairs(MANIFEST);
        assert!(pairs
            .iter()
            .any(|(k, v)| k == "name" && v == "Cyberpunk 2077"));
        // Lines that only open a block produce nothing.
        assert!(!pairs.iter().any(|(k, _)| k == "AppState"));
    }

    #[test]
    fn a_truncated_manifest_is_skipped_rather_than_guessed_at() {
        assert!(
            parse_app_manifest("\"AppState\"\n{\n  \"appid\" \"1\"\n", Path::new("/x")).is_none()
        );
        assert!(parse_app_manifest("", Path::new("/x")).is_none());
    }

    #[test]
    fn an_epic_manifest_is_understood() {
        let text = r#"{
            "InstallLocation": "C:\\Program Files\\Epic Games\\Hades",
            "DisplayName": "Hades",
            "CatalogItemId": "abc123",
            "AppName": "Min"
        }"#;
        let game = parse_epic_manifest(text).unwrap();
        assert_eq!(game.name, "Hades");
        assert_eq!(game.id, "abc123");
        // The manifest records a Windows path; assert on what was stored
        // rather than on path semantics, which differ per host.
        assert_eq!(
            game.install_dir.unwrap().to_string_lossy(),
            r"C:\Program Files\Epic Games\Hades"
        );
    }

    #[test]
    fn malformed_epic_manifests_do_not_panic() {
        assert!(parse_epic_manifest("not json").is_none());
        assert!(parse_epic_manifest("{}").is_none());
    }

    #[test]
    fn a_library_recognises_its_own_installed_folders() {
        let library = GameLibrary {
            kind: LibraryKind::Steam,
            root: PathBuf::from("/steam"),
            install_roots: vec![],
            installed: vec![
                parse_app_manifest(MANIFEST, Path::new("/steam/steamapps/common")).unwrap(),
            ],
            gaps: vec![],
        };
        assert!(library.has_install_dir("Cyberpunk 2077"));
        assert!(library.has_install_dir("cyberpunk2077"));
        assert!(library.has_app_id("1091500"));
        assert!(!library.has_install_dir("Hades"));
    }

    #[test]
    fn a_steam_root_without_steamapps_is_not_a_library() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(read_steam_library(tmp.path()).is_none());
    }

    #[test]
    fn a_real_steam_tree_is_read_end_to_end() {
        let tmp = tempfile::tempdir().unwrap();
        let apps = tmp.path().join("steamapps");
        std::fs::create_dir_all(apps.join("common/Cyberpunk 2077")).unwrap();
        std::fs::write(apps.join("appmanifest_1091500.acf"), MANIFEST).unwrap();

        let library = read_steam_library(tmp.path()).unwrap();
        assert_eq!(library.installed.len(), 1);
        assert!(library.has_install_dir("Cyberpunk 2077"));
        assert!(
            !library.gaps.is_empty(),
            "there is no list of libraries here"
        );
    }

    #[test]
    fn whatever_cannot_be_read_is_admitted() {
        let tmp = tempfile::tempdir().unwrap();
        let apps = tmp.path().join("steamapps");
        std::fs::create_dir_all(apps.join("common/Cyberpunk 2077")).unwrap();
        std::fs::write(apps.join("appmanifest_1091500.acf"), MANIFEST).unwrap();
        let list = |paths: &[&Path]| {
            let lines: String = paths
                .iter()
                .map(|p| {
                    format!(
                        "\"path\" \"{}\"\n",
                        p.display().to_string().replace('\\', "\\\\")
                    )
                })
                .collect();
            std::fs::write(apps.join("libraryfolders.vdf"), lines).unwrap();
            read_steam_library(tmp.path()).unwrap()
        };
        assert_eq!(list(&[tmp.path()]).gaps, Vec::<String>::new());

        // A library on a drive that is not plugged in.
        let gaps = list(&[tmp.path(), &tmp.path().join("gone")]).gaps;
        assert!(gaps[0].contains("not there right now"), "{gaps:?}");

        // A manifest cut short by a crash.
        std::fs::write(apps.join("appmanifest_5.acf"), "\"AppState\"\n{\n").unwrap();
        let gaps = list(&[tmp.path()]).gaps;
        assert!(gaps[0].contains("appmanifest_5.acf"), "{gaps:?}");
        std::fs::remove_file(apps.join("appmanifest_5.acf")).unwrap();

        // A game whose folder somebody renamed.
        std::fs::rename(
            apps.join("common/Cyberpunk 2077"),
            apps.join("common/Cyberpunk old"),
        )
        .unwrap();
        let gaps = list(&[tmp.path()]).gaps;
        assert!(gaps[0].contains("Cyberpunk 2077"), "{gaps:?}");
    }

    #[test]
    fn a_game_steam_is_busy_with_is_unfinished() {
        let state = |flags: &str| {
            let text = MANIFEST.replace(
                "\"StateFlags\"   \"4\"",
                &format!("\"StateFlags\" \"{flags}\""),
            );
            parse_app_manifest(&text, Path::new("/x"))
                .unwrap()
                .unfinished
        };
        assert!(!state("4"));
        assert!(state("1026"), "an update that was started");
        assert!(state("6"), "installed, and due an update");
    }
}
