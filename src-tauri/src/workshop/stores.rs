//! Caches that tools share between projects.
//!
//! Three kinds, and the difference decides everything:
//!
//! * **Clearable.** The owner documents that the whole of it, or a whole
//!   named part, can go at any time: npm's `_cacache`, pip's downloads, Go's
//!   build cache, the unpacked half of Cargo's registry. Scuttle does what the
//!   tool's own "clean" command does, only through the Drawer.
//! * **Superseded.** The owner keeps a record of what is still needed, or
//!   documents after how long something is not: Playwright's browsers,
//!   Gradle's per-version caches. Only what fails that test is named.
//! * **Not ours to touch.** pnpm's store, uv's cache, Maven's repository and
//!   NuGet's package folder are linked into projects, or hold packages that
//!   were published nowhere else. Those are measured and shown, with the
//!   command that cleans them properly.
//!
//! "No project Scuttle looked at uses this" is never a reason here. There may
//! be a project it did not look at.

use std::collections::HashSet;
use std::path::PathBuf;

use super::known::{drive_is_there, quiet_entries, Known};
use super::{git, some_of, Look, Place, Unit};
use crate::evidence::EvidenceKind;
use crate::model::{Category, Cleanup, OriginKind};
use crate::platform::Surroundings;

pub const ID: &str = "stores";
const JS: &[&str] = &["npm", "yarn"];
const RUST: &[&str] = &["cargo", "rustc", "rustdoc", "clippy-driver"];
const GODOT_GAMES: &str = "app_userdata";
const GRADLE: &[&str] = &["gradle", "gradlew", "kotlinc"];

/// Where each tool keeps its cache on this kind of computer.
struct Folders {
    npm: PathBuf,
    yarn: Vec<PathBuf>,
    pip: PathBuf,
    nuget: PathBuf,
    uv: PathBuf,
    pnpm: Vec<PathBuf>,
    unreal: PathBuf,
    godot: PathBuf,
}

fn folders(around: &Surroundings) -> Folders {
    let home = |rel: &str| around.home.join(rel);
    if cfg!(target_os = "windows") {
        Folders {
            npm: around.data.join("npm-cache"),
            yarn: vec![around.data.join("Yarn/Cache")],
            pip: around.data.join("pip/Cache"),
            nuget: around.data.join("NuGet"),
            uv: around.data.join("uv/cache"),
            pnpm: vec![around.data.join("pnpm/store")],
            unreal: around.data.join("UnrealEngine/Common"),
            godot: home("AppData/Roaming/Godot"),
        }
    } else {
        Folders {
            npm: home(".npm"),
            yarn: vec![around.caches.join("Yarn"), home(".cache/yarn")],
            pip: around.caches.join("pip"),
            nuget: home(".local/share/NuGet"),
            uv: home(".cache/uv"),
            pnpm: vec![home("Library/pnpm/store"), home(".local/share/pnpm/store")],
            unreal: around.data.join("Epic/UnrealEngine/Common"),
            godot: around.data.join("Godot"),
        }
    }
}

/// Everything these tools manage by themselves, whether or not it exists.
pub fn tool_folders(around: &Surroundings) -> Vec<(&'static str, PathBuf)> {
    let at = folders(around);
    let home = |rel: &str| around.home.join(rel);
    let mut tools = vec![
        ("npm", at.npm),
        ("pip", at.pip),
        ("NuGet", at.nuget),
        ("NuGet", home(".nuget")),
        ("uv", at.uv),
        ("Cargo", home(".cargo")),
        ("Gradle", home(".gradle")),
        ("Maven", home(".m2")),
        ("Go", around.caches.join("go-build")),
        ("CocoaPods", around.caches.join("CocoaPods")),
        ("Playwright", around.caches.join("ms-playwright")),
        ("Puppeteer", home(".cache/puppeteer")),
        ("Unreal Engine", at.unreal),
        ("Godot", at.godot),
    ];
    tools.extend(at.yarn.into_iter().map(|p| ("Yarn", p)));
    tools.extend(at.pnpm.into_iter().map(|p| ("pnpm", p)));
    tools
}

pub fn places(around: &Surroundings) -> Vec<Known> {
    let mut places: Vec<Known> = tool_folders(around)
        .into_iter()
        .map(|(tool, folder)| Known::tool(tool, around.place(folder)))
        .collect();
    // Godot keeps a folder for every game somebody has run from it.
    let games = around.place(folders(around).godot).join(GODOT_GAMES);
    places.extend(Place::read(&games).into_iter().flat_map(|all| {
        all.dirs()
            .map(|game| {
                let mut known = Known::of(OriginKind::Project, game, all.root.join(game));
                known.origin.detail = Some("Godot project".into());
                known
            })
            .collect::<Vec<_>>()
    }));
    places
}

pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let around = &look.around;
    let at = folders(around);
    let is = |address: PathBuf| place.root == around.place(address);
    let home = |rel: &str| is(around.home.join(rel));
    let cache = |rel: &str| is(around.caches.join(rel));
    let mut units: Vec<Unit> = Vec::new();
    if is(at.npm) {
        units.extend(npm(place, look));
        units.extend(npx(place, look));
    } else if at.yarn.into_iter().any(is) {
        units.extend(yarn(place, look));
    } else if is(at.pip) {
        units.extend(pip(place, look));
    } else if is(at.nuget) {
        units.extend(nuget(place, look));
    } else if home(".cargo") {
        units.extend(cargo(place, look));
    } else if home(".gradle") {
        units.extend(gradle(place, look));
    } else if cache("go-build") {
        units.extend(go(place, look));
    } else if cache("CocoaPods") {
        units.extend(pods(place, look));
    } else if cache("ms-playwright") {
        units.extend(playwright(place, look));
    } else if home(".cache/puppeteer") {
        units.extend(puppeteer(place, look));
    } else if is(at.unreal) {
        units.extend(unreal(place, look));
    } else if place.root.parent() == Some(&around.place(at.godot).join(GODOT_GAMES)) {
        units.extend(godot(place, look));
    } else if is(at.uv) {
        units.extend(hands_off(
            place,
            place
                .first_file(&["cachedir.tag", ".gitignore"])
                .map(|_| ""),
            "Package cache",
            "uv says its cache must never be changed from outside. `uv cache prune` removes what \
             is unused",
            look,
        ));
    } else if at.pnpm.into_iter().any(is) {
        units.extend(hands_off(
            place,
            place.dirs().any(|d| d.starts_with('v')).then_some(""),
            "Package store",
            "Projects are linked to the files in here. `pnpm store prune` removes what none of \
             them uses",
            look,
        ));
    } else if home(".m2") {
        units.extend(hands_off(
            place,
            place.dir("repository"),
            "Local repository",
            "It can hold packages that were only ever published on this computer. Settings shows \
             what is in it",
            look,
        ));
    } else if home(".nuget") {
        units.extend(hands_off(
            place,
            place.dir("packages"),
            "Installed packages",
            "Projects use these where they are. `dotnet nuget locals global-packages --clear` \
             removes them all, and each project has to be restored afterwards",
            look,
        ));
    }
    units
        .into_iter()
        .map(|unit| {
            let packages = unit.made_of_packages();
            if packages.category == Category::DeveloperDebris {
                packages.category(Category::DevCaches)
            } else {
                packages
            }
        })
        .collect()
}

/// Measured and shown, never moved.
fn hands_off(
    place: &Place,
    folder: Option<&str>,
    label: &str,
    why: &str,
    look: &Look<'_>,
) -> Option<Unit> {
    let base = match folder? {
        "" => place.root.clone(),
        inside => place.root.join(inside),
    };
    let mut unit = Unit::new(ID, "store", label, base, look)
        .because(EvidenceKind::ForYouToDecide { why: why.into() });
    // Every computer with the tool on it has some of this.
    unit.threshold *= 100;
    Some(unit)
}

fn downloads(tool: &str, proof: &str, label: &str, base: PathBuf, look: &Look<'_>) -> Unit {
    let mut unit = Unit::new(ID, "downloads", label, base, look)
        .because(EvidenceKind::GeneratedBy {
            tool: tool.into(),
            proof: proof.into(),
        })
        .because(EvidenceKind::RegeneratedOnDemand { owner: tool.into() })
        .because(EvidenceKind::NeedsDownload {
            what: "the packages your next installs need".into(),
        })
        .costs(
            Cleanup::Download,
            "Installed projects keep working. The next install of each package downloads it again.",
        );
    unit.threshold *= 10;
    unit
}

fn npm(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let base = place.root.join(place.dir("_cacache")?);
    let inside = Place::read(&base)?;
    inside.dir("content-v2")?;
    inside.dir("index-v5")?;
    Some(
        downloads(
            "npm",
            "npm keeps what it downloads here and checks it before every use",
            "Downloaded packages",
            base,
            look,
        )
        .used_anywhere_by(JS),
    )
}

/// `npx something` installs it here and leaves it. Nothing records when it was
/// last run.
fn npx(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let base = place.root.join(place.dir("_npx")?);
    let installed = quiet_entries(&base, look.stale_days, look, |_, is_dir| is_dir)
        .into_iter()
        .filter(|name| git::real_file(&base.join(name).join("package.json")))
        .collect::<Vec<_>>();
    (!installed.is_empty()).then(|| {
        Unit::new(ID, "npx", "Programs installed by npx", base, look)
            .only(installed)
            .independent()
            .because(EvidenceKind::GeneratedBy {
                tool: "npm".into(),
                proof: "`npx` installs each program into a numbered folder here".into(),
            })
            .because(EvidenceKind::RegeneratedOnDemand {
                owner: "npx".into(),
            })
            .because(EvidenceKind::ExpensiveToRemake {
                what: "npx does not record when it last ran these, so one may still be in use"
                    .into(),
            })
            .costs(
                Cleanup::Download,
                "npx installs a program again the next time you run it.",
            )
    })
}

fn yarn(place: &Place, look: &Look<'_>) -> Option<Unit> {
    // `v6` is Yarn 1's current layout; `v1` to `v5` belong to older ones.
    let layouts: Vec<String> = place
        .dirs()
        .filter(|name| {
            name.strip_prefix('v')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(str::to_string)
        .collect();
    (!layouts.is_empty()).then(|| {
        downloads(
            "Yarn",
            "Yarn keeps what it downloads here, one folder per package",
            "Downloaded packages",
            place.root.clone(),
            look,
        )
        .only(layouts)
        .used_anywhere_by(JS)
    })
}

fn pip(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    const PIP: &[&str] = &["pip"];
    let mut units = Vec::new();
    let known: Vec<String> = ["http-v2", "http", "wheels", "selfcheck"]
        .iter()
        .filter_map(|name| place.dir(name))
        .map(str::to_string)
        .collect();
    if known.is_empty() {
        return units;
    }
    units.push(
        downloads(
            "pip",
            "pip keeps downloads and the wheels it built here",
            "Downloaded packages",
            place.root.clone(),
            look,
        )
        .only(known)
        .used_anywhere_by(PIP),
    );
    units
}

fn nuget(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let folders: Vec<String> = ["v3-cache", "http-cache"]
        .iter()
        .filter_map(|name| place.dir(name))
        .map(str::to_string)
        .collect();
    (!folders.is_empty()).then(|| {
        downloads(
            "NuGet",
            "NuGet keeps the answers of its servers here",
            "Downloaded packages",
            place.root.clone(),
            look,
        )
        .only(folders)
        .used_anywhere_by(&["dotnet", "nuget", "msbuild"])
        .because(EvidenceKind::Superseded {
            by: "NuGet asks its servers again for anything older than half an hour".into(),
        })
    })
}

/// Cargo keeps every crate twice: as it was downloaded, and unpacked. The
/// Cargo book says any part of either may go; losing the unpacked half costs
/// no download.
fn cargo(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let has = |rel: &str| git::real_dir(&place.root.join(rel));
    let part = |rels: &[&str]| -> Vec<String> {
        rels.iter()
            .filter(|rel| has(rel))
            .map(|rel| rel.to_string())
            .collect()
    };
    let locks = vec![place.root.join(".package-cache")];
    let mut units = Vec::new();
    let unpacked: Vec<String> = [
        ("registry/src", "registry/cache"),
        ("git/checkouts", "git/db"),
    ]
    .iter()
    .filter(|(copy, original)| has(copy) && has(original))
    .map(|(copy, _)| (*copy).to_string())
    .collect();
    if !unpacked.is_empty() {
        let mut unit = Unit::new(ID, "unpacked", "Unpacked crates", place.root.clone(), look)
            .only(unpacked)
            .scattered()
            .used_anywhere_by(RUST)
            .because(EvidenceKind::GeneratedBy {
                tool: "Cargo".into(),
                proof: "it unpacks crates here from the copies it keeps beside them".into(),
            })
            .because(EvidenceKind::RebuildableFrom {
                source: "each crate as it was downloaded".into(),
            })
            .costs(
                Cleanup::Cache,
                "The next build unpacks the crates it needs. Nothing is downloaded.",
            );
        unit.locks.clone_from(&locks);
        unit.threshold *= 10;
        units.push(unit);
    }
    let downloaded = part(&["registry/cache", "git/db"]);
    if !downloaded.is_empty() {
        let mut unit = downloads(
            "Cargo",
            "Cargo keeps the crates it downloads here",
            "Downloaded crates",
            place.root.clone(),
            look,
        )
        .only(downloaded)
        .scattered()
        .used_anywhere_by(RUST);
        unit.locks = locks;
        units.push(unit);
    }
    units
}

/// Gradle documents its own rule for these: a version's folder may go once
/// nothing has used it for 30 days. It only applies the rule when that
/// version runs, which for an old one is never.
fn gradle(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    const UNUSED_DAYS: u32 = 30;
    let mut units = Vec::new();
    let is_version = |name: &str| {
        name.split_once('.')
            .is_some_and(|(major, _)| major.bytes().all(|b| b.is_ascii_digit()))
            && name.bytes().next().is_some_and(|b| b.is_ascii_digit())
    };
    for (folder, id, label) in [
        ("caches", "versions", "Caches of unused Gradle versions"),
        ("daemon", "daemons", "Logs of unused Gradle versions"),
    ] {
        let Some(base) = place.dir(folder).map(|d| place.root.join(d)) else {
            continue;
        };
        // Judged one by one: measuring `caches` whole would go through every
        // downloaded library too.
        let unused: Vec<String> = Place::read(&base)
            .into_iter()
            .flat_map(|all| {
                all.dirs()
                    .filter(|name| is_version(name))
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .filter(|name| {
                look.tree(&base.join(name))
                    .total()
                    .idle_days(look.now_unix)
                    .is_some_and(|idle| idle >= i64::from(UNUSED_DAYS))
            })
            .collect();
        if unused.is_empty() {
            continue;
        }
        units.push(
            Unit::new(ID, id, label, base, look)
                .only(unused)
                .independent()
                .scattered()
                .quiet_for(UNUSED_DAYS)
                .built_by(GRADLE)
                .because(EvidenceKind::GeneratedBy {
                    tool: "Gradle".into(),
                    proof: "every version of Gradle keeps a folder of its own here".into(),
                })
                .because(EvidenceKind::Superseded {
                    by: "Gradle itself gives a version's folder up after 30 unused days".into(),
                })
                .costs(
                    Cleanup::Obsolete,
                    "If a project ever goes back to that version, Gradle prepares the folder again.",
                ),
        );
    }
    let build_cache = place.root.join("caches/build-cache-1");
    if git::real_dir(&build_cache) {
        let mut unit = Unit::new(ID, "build-cache", "Build cache", build_cache, look)
            .used_anywhere_by(GRADLE)
            .because(EvidenceKind::GeneratedBy {
                tool: "Gradle".into(),
                proof: "it stores the results of finished build steps here".into(),
            })
            .because(EvidenceKind::RegeneratedOnDemand {
                owner: "Gradle".into(),
            })
            .costs(
                Cleanup::Cache,
                "The next build of each project does work again that it could have skipped.",
            );
        unit.threshold *= 10;
        units.push(unit);
    }
    units
}

fn go(place: &Place, look: &Look<'_>) -> Option<Unit> {
    // Go leaves a note saying what the folder is and how to clear it.
    let note = place.root.join(place.file("README")?);
    look.text(&note)?
        .contains("cached build artifacts from the Go build system")
        .then_some(())?;
    let mut unit = Unit::new(ID, "build-cache", "Build cache", place.root.clone(), look)
        .used_anywhere_by(&["go", "compile", "link"])
        .proven_by(note)
        .because(EvidenceKind::GeneratedBy {
            tool: "Go".into(),
            proof: "it left a note in here saying so".into(),
        })
        .because(EvidenceKind::RegeneratedOnDemand { owner: "Go".into() })
        .costs(
            Cleanup::Cache,
            "The next build of each project compiles everything once. This is what `go clean \
             -cache` does.",
        );
    unit.threshold *= 10;
    Some(unit)
}

fn pods(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let folders: Vec<String> = place.dir("Pods").map(str::to_string).into_iter().collect();
    (!folders.is_empty()).then(|| {
        downloads(
            "CocoaPods",
            "CocoaPods keeps what it downloads here",
            "Downloaded packages",
            place.root.clone(),
            look,
        )
        .only(folders)
        .used_anywhere_by(&["pod", "ruby", "xcodebuild"])
    })
}

/// Playwright writes down which installation of it needs which browser, and
/// removes what none needs. But it only looks when something is installed, so
/// the browsers of deleted projects stay. This asks its question, its way.
fn playwright(place: &Place, look: &Look<'_>) -> Option<Unit> {
    const BROWSERS: [&str; 6] = [
        "chromium", "firefox", "webkit", "ffmpeg", "winldd", "android",
    ];
    let links = Place::read(&place.root.join(place.dir(".links")?))?;
    let mut needed = HashSet::new();
    for link in links.files() {
        let target = PathBuf::from(look.text(&links.root.join(link))?.trim());
        if std::fs::symlink_metadata(&target).is_err() {
            if drive_is_there(&target) {
                continue;
            }
            // It may well still be there once the drive is back.
            return None;
        }
        // An installation that cannot say what it needs may need anything.
        let wanted = look.json(&target.join("browsers.json"))?;
        for browser in wanted.get("browsers")?.as_array()? {
            let text = |key: &str| browser.get(key).and_then(|v| v.as_str());
            let name = text("name")?.replace('-', "_");
            needed.insert(format!("{name}-{}", text("revision")?));
            for (system, revision) in browser
                .get("revisionOverrides")
                .and_then(|o| o.as_object())
                .into_iter()
                .flatten()
            {
                let system = system.replace('-', "_");
                needed.insert(format!("{name}_{system}_special-{}", revision.as_str()?));
            }
        }
    }
    let unneeded: Vec<String> = place
        .dirs()
        .filter(|name| {
            name.rsplit_once('-').is_some_and(|(browser, revision)| {
                BROWSERS.iter().any(|known| browser.starts_with(known))
                    && revision.bytes().all(|b| b.is_ascii_digit())
            }) && !needed.contains(*name)
        })
        .map(str::to_string)
        .collect();
    (!unneeded.is_empty()).then(|| {
        Unit::new(
            ID,
            "browsers",
            "Browsers nothing uses",
            place.root.clone(),
            look,
        )
        .only(unneeded)
        .independent()
        .scattered()
        .quiet_for(look.stale_days.min(3))
        .because(EvidenceKind::GeneratedBy {
            tool: "Playwright".into(),
            proof: "it keeps a list here of every project that needs one of its browsers".into(),
        })
        .because(EvidenceKind::Superseded {
            by: "no Playwright on this computer asks for these versions any more".into(),
        })
        .costs(
            Cleanup::Obsolete,
            "Nothing uses them. `npx playwright install` brings back any version you need.",
        )
    })
}

/// Puppeteer pins an exact browser and keeps no record of who asked, so the
/// older ones are pointed out rather than recommended.
fn puppeteer(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let mut older = Vec::new();
    for browser in place.dirs() {
        let Some(versions) = Place::read(&place.root.join(browser)) else {
            continue;
        };
        // `mac_arm-131.0.6778.204`
        let mut all: Vec<(Vec<u32>, &str)> = versions
            .dirs()
            .filter_map(|name| {
                let (_, version) = name.split_once('-')?;
                let numbers: Option<Vec<u32>> =
                    version.split('.').map(|n| n.parse().ok()).collect();
                Some((numbers?, name))
            })
            .collect();
        all.sort();
        all.pop();
        older.extend(all.into_iter().map(|(_, name)| format!("{browser}/{name}")));
    }
    (!older.is_empty()).then(|| {
        let count = older.len();
        Unit::new(ID, "browsers", "Older browsers", place.root.clone(), look)
            .only(older)
            .independent()
            .because(EvidenceKind::GeneratedBy {
                tool: "Puppeteer".into(),
                proof: format!(
                    "it downloaded {count} browsers that have a newer version beside them"
                ),
            })
            .because(EvidenceKind::NeedsDownload {
                what: "that version".into(),
            })
            .because(EvidenceKind::ExpensiveToRemake {
                what: "Puppeteer does not record which project uses which, so one may still be \
                       needed"
                    .into(),
            })
            .costs(
                Cleanup::Download,
                "A project that needs one of these asks you to run `npx puppeteer browsers \
                 install`.",
            )
    })
}

fn unreal(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    [
        ("DerivedDataCache", "Shared derived data"),
        ("Zen", "Shared derived data (Zen storage)"),
    ]
    .iter()
    .filter_map(|(folder, label)| {
        let base = place.root.join(place.dir(folder)?);
        Some(
            Unit::new(ID, format!("ddc:{folder}"), *label, base, look)
                .category(Category::GameDev)
                .used_anywhere_by(&[
                    "unrealeditor",
                    "ue4editor",
                    "shadercompileworker",
                    "zenserver",
                    "unrealbuildtool",
                ])
                .because(EvidenceKind::GeneratedBy {
                    tool: "Unreal Engine".into(),
                    proof: "every project on this computer keeps compiled shaders and converted \
                            assets here"
                        .into(),
                })
                .because(EvidenceKind::RegeneratedOnDemand {
                    owner: "Unreal Engine".into(),
                })
                .because(EvidenceKind::ExpensiveToRemake {
                    what: "Opening a large project again can take hours while shaders compile"
                        .into(),
                })
                .costs(
                    Cleanup::Cache,
                    "Your projects and assets stay. Each project prepares its shaders and assets \
                     again when it is next opened.",
                ),
        )
    })
    .collect()
}

/// What a game run from Godot wrote about itself. Its saves are right beside
/// these, and stay.
fn godot(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let generated: Vec<String> = ["shader_cache", "vulkan", "logs"]
        .iter()
        .filter_map(|name| place.dir(name))
        .map(str::to_string)
        .collect();
    if generated.is_empty() {
        return None;
    }
    let beside: Vec<String> = place
        .dirs()
        .chain(place.files())
        .filter(|name| !generated.iter().any(|g| g == name) && !name.starts_with('.'))
        .map(str::to_string)
        .collect();
    let mut unit = Unit::new(
        ID,
        "godot-user",
        "Shader cache and logs of test runs",
        place.root.clone(),
        look,
    )
    .category(Category::GameDev)
    .only(generated)
    .used_anywhere_by(&["godot"])
    .because(EvidenceKind::GeneratedBy {
        tool: "Godot".into(),
        proof: "every game gets a folder like this for what it writes while running".into(),
    })
    .because(EvidenceKind::RegeneratedOnDemand {
        owner: "the game".into(),
    })
    .costs(
        Cleanup::Cache,
        "The game prepares its shaders again the next time it runs. Saves stay.",
    );
    if !beside.is_empty() {
        unit = unit.because(EvidenceKind::LeftAlone {
            what: some_of(&beside),
        });
    }
    Some(unit)
}
