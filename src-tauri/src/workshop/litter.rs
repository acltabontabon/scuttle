//! Things that were only ever meant to be there for a moment.
//!
//! Temporary files, logs, crash reports and half-finished updates have one
//! thing in common: the program that made them had a clear idea of when they
//! would stop mattering, and then crashed, was closed or forgot. None of it is
//! judged by age alone. It has to be in the folder kept for the purpose, and
//! nothing may have written to it since.

use super::known::{quiet_entries, Known};
use super::{git, Look, Place, Unit};
use crate::evidence::EvidenceKind;
use crate::model::{Category, Cleanup};
use crate::platform::Surroundings;

pub const ID: &str = "litter";
/// A build that was interrupted is not picked up again days later.
const UNFINISHED_DAYS: u32 = 3;
/// Systems clear temporary files after three days, when they do at all.
const TEMPORARY_DAYS: u32 = 7;
/// Long enough that whatever a log would explain has been dealt with.
const LOG_DAYS: u32 = 30;
/// Where macOS files crash reports, among everybody's logs.
const REPORTS: &str = "DiagnosticReports";
/// Where Windows writes them for programs that ask it to.
const DUMPS: &str = "CrashDumps";

/// Folders a tool makes for one run and removes when it ends. That one is
/// still there means the run never ended properly.
const UNFINISHED: [(&str, &str); 16] = [
    ("cargo-install", "Cargo"),
    ("rustc", "the Rust compiler"),
    ("rustdoctest", "rustdoc"),
    ("go-build", "Go"),
    ("go-link-", "Go"),
    ("pip-install-", "pip"),
    ("pip-unpack-", "pip"),
    ("pip-build-", "pip"),
    ("pip-req-build-", "pip"),
    ("pip-wheel-", "pip"),
    ("yarn--", "Yarn"),
    ("xfs-", "Yarn"),
    ("playwright-artifacts-", "Playwright"),
    ("playwright_", "Playwright"),
    ("puppeteer_dev_", "Puppeteer"),
    ("_mei", "PyInstaller"),
];

pub fn places(around: &Surroundings) -> Vec<Known> {
    let mut places = vec![Known::tool("Applications", around.caches.clone())];
    if around.data != around.caches {
        places.push(Known::tool("Applications", around.data.clone()));
    }
    places.extend(around.logs.clone().map(|p| Known::tool("Logs", p)));
    places.extend(
        around
            .temporary
            .clone()
            .map(|p| Known::tool("Temporary files", p)),
    );
    places
}

pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let around = &look.around;
    let mut units = Vec::new();
    if around.temporary.as_ref() == Some(&place.root) {
        units.extend(unfinished(place, look));
        units.extend(forgotten(place, look));
    }
    if around.logs.as_ref() == Some(&place.root) {
        units.extend(logs(place, look));
        units.extend(crash_reports(place, REPORTS, "macOS", look));
    }
    if around.caches == place.root {
        units.extend(updates(place, look));
        if cfg!(windows) {
            units.extend(crash_reports(place, DUMPS, "Windows", look));
        }
    }
    if around.data == place.root {
        units.extend(unreal_games(place, look));
    }
    units
        .into_iter()
        .map(|unit| unit.category(Category::Temporary).independent())
        .collect()
}

/// The tool that names its one-run folders like this.
fn maker_of(name: &str, is_dir: bool) -> Option<&'static str> {
    if !is_dir {
        return None;
    }
    UNFINISHED
        .iter()
        .find(|(start, _)| {
            name.strip_prefix(start).is_some_and(|rest| {
                // What follows is random or a number, never another word.
                !rest.is_empty()
                    && rest
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            })
        })
        .map(|(_, tool)| *tool)
}

fn unfinished(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let names = quiet_entries(&place.root, UNFINISHED_DAYS, look, |name, is_dir| {
        maker_of(name, is_dir).is_some()
    });
    let mut makers: Vec<String> = names
        .iter()
        .filter_map(|name| maker_of(&name.to_lowercase(), true))
        .map(str::to_string)
        .collect();
    makers.sort_unstable();
    makers.dedup();
    (!names.is_empty()).then(|| {
        Unit::new(
            ID,
            "unfinished",
            "Unfinished builds and installs",
            place.root.clone(),
            look,
        )
        .only(names)
        .quiet_for(UNFINISHED_DAYS)
        .made_of_packages()
        .because(EvidenceKind::GeneratedBy {
            tool: super::some_of(&makers),
            proof: "each made a folder for one run, under a name only it uses".into(),
        })
        .because(EvidenceKind::Interrupted {
            what: "these are removed when a run ends, and theirs never did".into(),
        })
        .costs(
            Cleanup::Obsolete,
            "Nothing picks these up again. The next run starts with a folder of its own.",
        )
    })
}

fn forgotten(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let sessions = look.around.sessions.as_ref().and_then(|p| p.file_name());
    let days = look.stale_days.max(TEMPORARY_DAYS);
    let names = quiet_entries(&place.root, days, look, |name, is_dir| {
        // The system's own, and what has an account of its own elsewhere.
        maker_of(name, is_dir).is_none()
            && !name.starts_with('.')
            && !name.starts_with("com.apple.")
            && !name.starts_with("com.microsoft.")
            && !matches!(name, "temporaryitems" | "low" | "cleanup at startup")
            && sessions.is_none_or(|s| !s.eq_ignore_ascii_case(name))
    });
    (!names.is_empty()).then(|| {
        Unit::new(
            ID,
            "forgotten",
            "Old temporary files",
            place.root.clone(),
            look,
        )
        .only(names)
        .quiet_for(days)
        .because(EvidenceKind::MeantToBeTemporary {
            place: "your folder for temporary files".into(),
        })
        .costs(
            Cleanup::Obsolete,
            "Programs make new ones when they need them.",
        )
    })
}

fn logs(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let days = look.stale_days.max(LOG_DAYS);
    let names = quiet_entries(&place.root, days, look, |name, _| {
        !name.starts_with('.')
            && !name.eq_ignore_ascii_case(REPORTS)
            && !name.starts_with("com.apple.")
            && !name.starts_with("app.scuttle")
    });
    (!names.is_empty()).then(|| {
        Unit::new(ID, "logs", "Old application logs", place.root.clone(), look)
            .only(names)
            .quiet_for(days)
            .because(EvidenceKind::MeantToBeTemporary {
                place: "the folder applications write their logs to".into(),
            })
            .costs(
                Cleanup::Obsolete,
                "Applications start new logs. Old ones only matter while something is being \
                 investigated.",
            )
    })
}

fn crash_reports(place: &Place, folder: &str, system: &str, look: &Look<'_>) -> Option<Unit> {
    let base = place.root.join(place.dir(folder)?);
    let days = look.stale_days.max(LOG_DAYS);
    let names = quiet_entries(&base, days, look, |name, is_dir| {
        const KINDS: [&str; 8] = [
            "ips", "crash", "hang", "spin", "diag", "panic", "synced", "dmp",
        ];
        match name.rsplit_once('.') {
            Some((_, kind)) => !is_dir && KINDS.contains(&kind),
            None => is_dir && name == "retired",
        }
    });
    (!names.is_empty()).then(|| {
        Unit::new(ID, "crash-reports", "Old crash reports", base, look)
            .only(names)
            .quiet_for(days)
            .because(EvidenceKind::GeneratedBy {
                tool: system.into(),
                proof: "it files a report here whenever a program crashes".into(),
            })
            .because(EvidenceKind::Superseded {
                by: "these are about crashes from more than a month ago".into(),
            })
            .costs(
                Cleanup::Obsolete,
                "A report is only useful to whoever is looking into that crash.",
            )
    })
}

/// Games made with Unreal keep one folder each for everything they write while
/// running. Crash dumps and logs lie in it right beside the saves.
fn unreal_games(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let mut parts = Vec::new();
    // On a Mac they share a folder named after the engine's maker.
    for above in ["", "Epic/"] {
        let Some(games) = Place::read(&place.root.join(above)) else {
            continue;
        };
        for game in games.dirs() {
            for folder in ["Crashes", "Logs"] {
                let rel = format!("{above}{game}/Saved/{folder}");
                let dir = place.root.join(&rel);
                if git::real_dir(&dir)
                    && look
                        .tree(&dir)
                        .total()
                        .idle_days(look.now_unix)
                        .is_some_and(|idle| idle >= i64::from(LOG_DAYS))
                {
                    parts.push(rel);
                }
            }
        }
    }
    (!parts.is_empty()).then(|| {
        Unit::new(
            ID,
            "unreal-games",
            "Old logs and crash dumps of games",
            place.root.clone(),
            look,
        )
        .only(parts)
        .scattered()
        .quiet_for(look.stale_days.max(LOG_DAYS))
        .because(EvidenceKind::GeneratedBy {
            tool: "games made with Unreal Engine".into(),
            proof: "each writes its crashes and logs to `Saved`, in folders of their own".into(),
        })
        .because(EvidenceKind::Superseded {
            by: "these are from sessions more than a month ago".into(),
        })
        .costs(
            Cleanup::Obsolete,
            "Saves and settings are in the folders beside these and stay.",
        )
    })
}

/// Updates that were downloaded and then installed, abandoned or replaced.
/// Three updaters, each with a layout of its own.
fn updates(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let days = look.stale_days.min(TEMPORARY_DAYS);
    let mut parts = Vec::new();
    let mut take = |folder: String, wanted: &dyn Fn(&str, bool) -> bool| {
        parts.extend(
            quiet_entries(&place.root.join(&folder), days, look, wanted)
                .into_iter()
                .map(|name| format!("{folder}/{name}")),
        );
    };
    for name in place.dirs() {
        let lower = name.to_lowercase();
        if lower.ends_with(".shipit") {
            take(name.to_string(), &|entry, is_dir| {
                is_dir && entry.starts_with("update.")
            });
        } else if lower.ends_with("-updater") {
            take(name.to_string(), &|entry, is_dir| {
                if is_dir {
                    entry == "pending"
                } else {
                    [".exe", ".zip", ".dmg", ".7z", ".appimage"]
                        .iter()
                        .any(|ending| entry.ends_with(ending))
                }
            });
        } else if lower.contains('.') {
            let sparkle = format!("{name}/org.sparkle-project.Sparkle");
            take(sparkle, &|entry, is_dir| {
                is_dir && matches!(entry, "persistentdownloads" | "installation")
            });
        }
    }
    (!parts.is_empty()).then(|| {
        Unit::new(
            ID,
            "updates",
            "Leftover update downloads",
            place.root.clone(),
            look,
        )
        .only(parts)
        .scattered()
        .quiet_for(days)
        .made_of_packages()
        .because(EvidenceKind::GeneratedBy {
            tool: "applications updating themselves".into(),
            proof: "this is where their updaters unpack what they download".into(),
        })
        .because(EvidenceKind::Interrupted {
            what: "an update is installed within a day or two, or downloaded afresh".into(),
        })
        .costs(
            Cleanup::Obsolete,
            "The applications stay as they are. One that is due an update downloads it \
                 again.",
        )
    })
}
