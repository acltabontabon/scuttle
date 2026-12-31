//! What game launchers leave behind, and what games leave behind in them.
//!
//! Whether a game is installed is a question for the launcher that installed
//! it, and only as long as all of its records can be read. One library on a
//! drive that is not plugged in, one manifest that makes no sense, and the
//! honest answer is "unknown": then nothing here is called a leftover.
//!
//! A folder that outlived its game is where the things worth keeping are:
//! launchers remove what they installed, and leave the saves, the mods and the
//! screenshots. So a folder is only ever offered whole when nothing in it looks
//! like that. Otherwise the pieces are named that a game writes for itself.

use std::path::{Path, PathBuf};

use super::known::{quiet_entries, Known};
use super::{git, some_of, Look, Place, Unit};
use crate::evidence::EvidenceKind;
use crate::model::{Category, Cleanup, Origin, OriginKind};
use crate::platform::games::{GameLibrary, LibraryKind};
use crate::platform::Surroundings;
use crate::safety::paths;

pub const ID: &str = "launchers";
/// Somebody might come back to a game after a few weeks.
const GONE_DAYS: u32 = 45;

pub fn places(around: &Surroundings) -> Vec<Known> {
    around
        .games
        .iter()
        .flat_map(|library| {
            library
                .folders()
                .into_iter()
                .map(|root| Known::tool(library.kind.label(), root))
        })
        .collect()
}

pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut units = Vec::new();
    for library in &look.around.games {
        if !library.folders().contains(&place.root) {
            continue;
        }
        if library.kind == LibraryKind::Steam {
            units.extend(shaders(place, library, look));
            units.extend(downloads(place, library, look));
        }
        units.extend(leftovers(place, library, look));
        if library.kind == LibraryKind::Epic {
            units.extend(staging(place, library, look));
        }
    }
    units
        .into_iter()
        .map(|unit| unit.category(Category::Games))
        .collect()
}

fn is_number(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit())
}

fn runs(kind: LibraryKind) -> &'static [&'static str] {
    match kind {
        LibraryKind::Steam => &["steam", "steam_osx", "steamwebhelper"],
        LibraryKind::Epic => &["epicgameslauncher", "epicwebhelper"],
        LibraryKind::Gog => &["galaxyclient"],
        LibraryKind::Ubisoft => &["upc", "ubisoftconnect"],
    }
}

/// Shader caches are filed under a game's number, so it is certain whose they
/// are and whether that game is still here.
fn shaders(place: &Place, library: &GameLibrary, look: &Look<'_>) -> Vec<Unit> {
    let Some(base) = place.dir("shadercache").map(|d| place.root.join(d)) else {
        return Vec::new();
    };
    let Some(all) = Place::read(&base) else {
        return Vec::new();
    };
    let (kept, gone): (Vec<&str>, Vec<&str>) = all
        .dirs()
        .filter(|name| is_number(name))
        .partition(|id| library.has_app_id(id));
    let mut units = Vec::new();
    let cache = |id: &str, label: &str, parts: Vec<&str>| {
        Unit::new(ID, id, label, base.clone(), look)
            .only(parts.into_iter().map(str::to_string).collect())
            .independent()
            .because(EvidenceKind::GeneratedBy {
                tool: "Steam".into(),
                proof: "it files a shader cache here under each game's number".into(),
            })
            .because(EvidenceKind::RegeneratedOnDemand {
                owner: "Steam".into(),
            })
    };
    if !gone.is_empty() && library.gaps.is_empty() {
        units.push(
            cache("shaders:gone", "Shader caches of removed games", gone)
                .because(EvidenceKind::OriginGone {
                    what: "The installation each was made for".into(),
                })
                .costs(
                    Cleanup::Obsolete,
                    "Nothing uses them. A game you install again gets a new one.",
                ),
        );
    }
    if !kept.is_empty() {
        let mut unit = cache("shaders", "Shader caches", kept)
            .used_anywhere_by(runs(LibraryKind::Steam))
            .because(EvidenceKind::ExpensiveToRemake {
                what: "Games can stutter at first while these are made again".into(),
            })
            .costs(
                Cleanup::Cache,
                "Steam or the game makes them again the next time you play.",
            );
        unit.threshold *= 50;
        units.push(unit);
    }
    units
}

/// Downloads nothing is waiting for: of a game that is not installed, or that
/// Steam says is complete.
fn downloads(place: &Place, library: &GameLibrary, look: &Look<'_>) -> Option<Unit> {
    let mut parts = Vec::new();
    for folder in ["downloading", "temp"] {
        let Some(name) = place.dir(folder) else {
            continue;
        };
        parts.extend(
            quiet_entries(
                &place.root.join(name),
                look.stale_days,
                look,
                |entry, is_dir| {
                    let id = entry.split('_').next().unwrap_or_default();
                    is_dir && is_number(id) && !library.is_unfinished(id)
                },
            )
            .into_iter()
            .map(|entry| format!("{name}/{entry}")),
        );
    }
    (!parts.is_empty() && library.gaps.is_empty()).then(|| {
        Unit::new(
            ID,
            "downloads",
            "Abandoned downloads",
            place.root.clone(),
            look,
        )
        .only(parts)
        .scattered()
        .independent()
        .used_anywhere_by(runs(LibraryKind::Steam))
        .because(EvidenceKind::GeneratedBy {
            tool: "Steam".into(),
            proof: "it collects a download here before installing it".into(),
        })
        .because(EvidenceKind::Interrupted {
            what: "Steam is not downloading or updating any of these games".into(),
        })
        .costs(
            Cleanup::Obsolete,
            "Installed games are not affected. A download you start again begins at the \
                 beginning.",
        )
    })
}

/// Epic collects updates inside the game's own folder.
fn staging(place: &Place, library: &GameLibrary, look: &Look<'_>) -> Option<Unit> {
    let parts: Vec<String> = place
        .dirs()
        .filter(|game| !library.is_unfinished_at(&place.root.join(game)))
        .map(|game| format!("{game}/.egstore/bps"))
        .filter(|rel| {
            let folder = place.root.join(rel);
            git::real_dir(&folder)
                && look
                    .tree(&folder)
                    .total()
                    .idle_days(look.now_unix)
                    .is_some_and(|idle| idle >= i64::from(look.stale_days))
        })
        .collect();
    (!parts.is_empty()).then(|| {
        Unit::new(
            ID,
            "staging",
            "Leftover update files",
            place.root.clone(),
            look,
        )
        .only(parts)
        .scattered()
        .independent()
        .used_anywhere_by(runs(LibraryKind::Epic))
        .because(EvidenceKind::GeneratedBy {
            tool: "Epic Games".into(),
            proof: "it unpacks updates in this folder of each game".into(),
        })
        .because(EvidenceKind::Interrupted {
            what: "the launcher clears this when an update finishes".into(),
        })
        .costs(
            Cleanup::Obsolete,
            "The games stay installed. An update that never finished starts over.",
        )
    })
}

/// The launcher's own mark on a folder it installed a game into.
fn mark_of(kind: LibraryKind, folder: &Place) -> Option<String> {
    match kind {
        // Everything in `common` was put there by Steam.
        LibraryKind::Steam => Some("it installs games into this folder".into()),
        LibraryKind::Epic => folder
            .dir(".egstore")
            .map(|_| "its install records are still inside".into()),
        LibraryKind::Gog => folder
            .files()
            .find(|name| {
                let lower = name.to_lowercase();
                lower.starts_with("goggame-") && lower.ends_with(".info")
            })
            .map(|name| format!("`{name}` is still inside")),
        LibraryKind::Ubisoft => folder
            .first_file(&["uplay_install.manifest", "uplay_install.state"])
            .map(|name| format!("`{name}` is still inside")),
    }
}

fn leftovers(place: &Place, library: &GameLibrary, look: &Look<'_>) -> Vec<Unit> {
    if !library.gaps.is_empty() {
        return Vec::new();
    }
    let everybody = &look.around.games;
    let games = match library.kind {
        LibraryKind::Steam => place.dir("common").map(|d| place.root.join(d)),
        _ => Some(place.root.clone()),
    };
    let Some(games) = games.and_then(|root| Place::read(&root)) else {
        return Vec::new();
    };
    let mut units = Vec::new();
    for name in games.dirs() {
        let folder = games.root.join(name);
        // Launchers share games: a Ubisoft game bought on Steam is both's.
        if everybody.iter().any(|l| l.owns(&folder)) {
            continue;
        }
        let Some(inside) = Place::read(&folder) else {
            continue;
        };
        let Some(mark) = mark_of(library.kind, &inside) else {
            continue;
        };
        let elsewhere = everybody
            .iter()
            .flat_map(|l| &l.installed)
            .filter_map(|game| game.install_dir.as_ref())
            .find(|dir| {
                dir.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            });
        units.extend(leftover(
            library.kind,
            &folder,
            name,
            mark,
            elsewhere,
            everybody.iter().all(|l| l.gaps.is_empty()),
            look,
        ));
    }
    units
}

fn leftover(
    kind: LibraryKind,
    folder: &Path,
    name: &str,
    mark: String,
    elsewhere: Option<&PathBuf>,
    everything_known: bool,
    look: &Look<'_>,
) -> Option<Unit> {
    let keep = keepsakes(folder, look);
    let mut unit = Unit::new(
        ID,
        format!("leftover:{name}"),
        "Left behind after uninstalling",
        folder.to_path_buf(),
        look,
    )
    .quiet_for(GONE_DAYS)
    .because(EvidenceKind::GameNotInLibrary {
        app: name.to_string(),
        library: kind.label().to_string(),
    })
    .because(EvidenceKind::GeneratedBy {
        tool: kind.label().into(),
        proof: mark,
    });
    unit.origin = Some(Origin {
        kind: OriginKind::Game,
        name: name.to_string(),
        path: Some(folder.to_path_buf()),
        detail: Some(format!("{} game, not installed", kind.label())),
        active: None,
        last_active_unix: None,
    });
    if !everything_known {
        unit = unit.because(EvidenceKind::Unclassified {
            reason: "another game library could not be read, so it may still be installed there"
                .into(),
        });
    }
    if !keep.is_empty() {
        let written = written_by_the_game(folder, look);
        if written.is_empty() {
            return None;
        }
        unit.label = "Caches and logs of a removed game".into();
        return Some(
            unit.only(written)
                .independent()
                .because(EvidenceKind::RegeneratedOnDemand {
                    owner: "the game".into(),
                })
                .because(EvidenceKind::LeftAlone {
                    what: some_of(&keep),
                })
                .costs(
                    Cleanup::Obsolete,
                    "Everything else in the game's folder stays, saves and mods included.",
                ),
        );
    }
    unit = match elsewhere {
        Some(copy) => unit.because(EvidenceKind::Superseded {
            by: format!("the game is installed at {}", copy.display()),
        }),
        None => unit.because(EvidenceKind::FinishedOutput {
            what: format!(
                "if this is most of the game, {} could use it instead of downloading it again",
                kind.label()
            ),
        }),
    };
    Some(unit.costs(
        Cleanup::Obsolete,
        "No saves, mods or screenshots were found in it. Installing the game again downloads it.",
    ))
}

/// What a person put into a game's folder, or would miss.
fn keepsakes(folder: &Path, look: &Look<'_>) -> Vec<String> {
    const PRECIOUS: [&str; 29] = [
        "save",
        "saves",
        "saved",
        "savegame",
        "savegames",
        "savedata",
        "save_data",
        "userdata",
        "user_data",
        "profile",
        "profiles",
        "playerdata",
        "characters",
        "worlds",
        "mod",
        "mods",
        "addons",
        "plugins",
        "bepinex",
        "melonloader",
        "reshade-shaders",
        "workshop",
        "maps",
        "custom",
        "screenshots",
        "recordings",
        "captures",
        "config",
        "vortex",
    ];
    const ENDINGS: [&str; 10] = [
        "sav", "save", "savegame", "ess", "dsv", "esp", "esm", "esl", "ini", "cfg",
    ];
    let mut found = Vec::new();
    let mut left = 20_000;
    let mut pending = vec![(folder.to_path_buf(), String::new(), 0)];
    while let Some((dir, rel, depth)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            // Not being able to look is a reason to leave it alone.
            found.push(format!("{rel} (could not be read)"));
            continue;
        };
        for entry in entries.flatten() {
            left -= 1;
            if left == 0 || (look.cancel)() {
                found.push("more than Scuttle looks through".into());
                return found;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let lower = name.to_lowercase();
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            let below = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            let precious = if is_dir {
                PRECIOUS.contains(&lower.as_str()) || lower.starts_with("vortex")
            } else {
                lower
                    .rsplit_once('.')
                    .is_some_and(|(_, ending)| ENDINGS.contains(&ending))
            };
            if precious {
                found.push(below);
                if found.len() >= 8 {
                    return found;
                }
            } else if is_dir && depth < 5 {
                pending.push((entry.path(), below, depth + 1));
            }
        }
    }
    found
}

/// Folders a game fills by itself, recognised by name *and* by holding nothing
/// but the kind of file that goes with it.
fn written_by_the_game(folder: &Path, look: &Look<'_>) -> Vec<String> {
    const FOLDERS: [(&str, &[&str]); 12] = [
        (
            "shadercache",
            &[
                "cache",
                "bin",
                "idx",
                "toc",
                "upipelinecache",
                "ushaderprecache",
                "dxbc",
                "dxil",
                "spv",
                "",
            ],
        ),
        ("shader_cache", &["cache", "bin", "idx", "toc", "spv", ""]),
        ("d3dscache", &["idx", "val", "lock", "bin", ""]),
        ("dxcache", &["nvph", "toc", "bin", "idx", ""]),
        ("glcache", &["bin", "toc", "nvph", ""]),
        ("gpucache", &[""]),
        (
            "crashes",
            &["dmp", "log", "txt", "xml", "runtime-xml", "mdmp", ""],
        ),
        ("crashdumps", &["dmp", "log", "txt", "mdmp"]),
        ("crashreports", &["dmp", "log", "txt", "json", "mdmp"]),
        ("crash_reports", &["dmp", "log", "txt", "json", "mdmp"]),
        ("logs", &["log", "txt", "bak", "gz", "old"]),
        ("log", &["log", "txt", "gz", "old"]),
    ];
    let only_holds = |dir: &Path, endings: &[&str]| {
        walkdir::WalkDir::new(dir)
            .max_depth(6)
            .follow_links(false)
            .into_iter()
            .take(10_000)
            .all(|entry| {
                entry.is_ok_and(|e| {
                    e.file_type().is_dir()
                        || (e.file_type().is_file() && {
                            let name = paths::file_name_lower(e.path());
                            let ending = name.rsplit_once('.').map_or("", |(_, end)| end);
                            endings.contains(&ending)
                        })
                })
            })
    };
    walkdir::WalkDir::new(folder)
        .min_depth(1)
        .max_depth(5)
        .follow_links(false)
        .into_iter()
        .take(20_000)
        .flatten()
        .filter(|entry| entry.file_type().is_dir() && !(look.cancel)())
        .filter(|entry| {
            let name = paths::file_name_lower(entry.path());
            FOLDERS
                .iter()
                .find(|(known, _)| *known == name)
                .is_some_and(|(_, endings)| only_holds(entry.path(), endings))
        })
        .filter_map(|entry| {
            Some(
                entry
                    .path()
                    .strip_prefix(folder)
                    .ok()?
                    .to_str()?
                    .replace('\\', "/"),
            )
        })
        .collect()
}
