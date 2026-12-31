//! Rust: what Cargo writes, and which of it is still part of the work.
//!
//! Checked against what Cargo 1.98 and 1.101 really put on disk, and against
//! what each does when pieces go missing:
//!
//! * a profile folder (`target/debug`) can go whole — that is what
//!   `cargo clean --profile` does;
//! * `incremental` and any crate's folder in it can go; rustc documents it as
//!   a cache, and Cargo does not even recompile when it is missing;
//! * since Cargo 1.100 every compiled unit lives in a folder of its own with
//!   its fingerprint beside its output, so a unit can go whole and Cargo sees
//!   it was never built. Before that, a unit's files were spread over three
//!   folders, and those folders are only ever offered together.
//!
//! What is never done: picking single files out of `deps`, or calling a unit
//! old because of its date. A dependency compiled in March and used by every
//! build since looks exactly like one nobody needs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{git, some_of, Look, Place, Unit};
use crate::evidence::EvidenceKind;
use crate::model::{Category, Cleanup};
use crate::safety::paths;
use crate::scanning::measure::Tree;

const ID: &str = "cargo";
const BUILDERS: &[&str] = &[
    "cargo",
    "rustc",
    "rustdoc",
    "clippy-driver",
    "miri",
    "trunk",
    "bacon",
    "tauri",
    "dx",
    "wasm-pack",
    "maturin",
    "lldb",
    "gdb",
    "lldb-server",
    "debugserver",
    "codelldb",
];
const LOCKS: [&str; 3] = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];
/// Everything in a profile folder that only Cargo reads. Taken together they
/// are the build; the finished program stands on its own.
const INTERNALS: [&str; 5] = [".fingerprint", "build", "deps", "examples", "incremental"];
const MAX_UNITS: usize = 50_000;

/// Is this a folder Cargo made for its own output?
pub fn is_target_dir(dir: &Path, look: &Look<'_>) -> bool {
    look.read(&dir.join("CACHEDIR.TAG")).is_some_and(|tag| {
        tag.starts_with(b"Signature: 8a477f597d28d172789f06886806bc55")
            && String::from_utf8_lossy(&tag).contains("created by cargo")
    })
}

/// Where `.cargo/config.toml` in `place` sends build output, if anywhere.
pub fn configured_target(place: &Path, look: &Look<'_>) -> Option<PathBuf> {
    let config = ["config.toml", "config"]
        .iter()
        .find_map(|name| look.toml(&place.join(".cargo").join(name)))?;
    let dir = config.get("build")?.get("target-dir")?.as_str()?;
    let dir = paths::normalize(&place.join(dir));
    let dir = paths::elsewhere(&dir, &look.around.home).unwrap_or(dir);
    is_target_dir(&dir, look).then_some(dir)
}

pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    if place.file("CACHEDIR.TAG").is_some() && place.file(".rustc_info.json").is_some() {
        // A target folder of its own: `CARGO_TARGET_DIR`, or one that several
        // projects share.
        return survey(&place.root, None, look);
    }
    match (place.file("Cargo.toml"), place.dir("target")) {
        (Some(manifest), Some(target)) => survey(
            &place.root.join(target),
            Some(place.root.join(manifest)),
            look,
        ),
        _ => Vec::new(),
    }
}

struct Profile {
    /// Below the target folder: `debug`, `aarch64-apple-ios/release`.
    rel: String,
    names: Place,
}

struct Target<'a> {
    dir: &'a Path,
    manifest: Option<PathBuf>,
    /// The project the output was built from, when the folder stands alone.
    owners: Owners,
    game: bool,
    tree: std::sync::Arc<Tree>,
}

fn survey(dir: &Path, manifest: Option<PathBuf>, look: &Look<'_>) -> Vec<Unit> {
    if !is_target_dir(dir, look) {
        return Vec::new();
    }
    if let Some(manifest) = &manifest {
        let Some(parsed) = look.toml(manifest) else {
            return Vec::new();
        };
        if parsed.get("package").is_none() && parsed.get("workspace").is_none() {
            return Vec::new();
        }
    }
    let Some(top) = Place::read(dir) else {
        return Vec::new();
    };
    let mut profiles = Vec::new();
    let mut strangers: Vec<String> = Vec::new();
    let mut extras: Vec<&'static str> = Vec::new();
    for name in top.dirs() {
        let before = profiles.len();
        find_profiles(dir, name, 0, &mut profiles);
        if profiles.len() > before {
            continue;
        }
        match name {
            "doc" | "package" | "criterion" => extras.push(match name {
                "doc" => "doc",
                "package" => "package",
                _ => "criterion",
            }),
            "tmp"
            | "cargo-timings"
            | "nextest"
            | "wasm-bindgen"
            | "tests"
            | "miri"
            | ".rustdoc_fingerprint.json" => {}
            other if other.starts_with("flycheck") => {}
            other => strangers.push(other.to_string()),
        }
    }
    for name in top.files() {
        if !matches!(
            name,
            "CACHEDIR.TAG" | ".rustc_info.json" | ".rustdoc_fingerprint.json"
        ) && !name.ends_with(".d")
        {
            strangers.push(name.to_string());
        }
    }
    // Documentation and packages are Cargo's without a build beside them, as
    // long as it is clear whose they are.
    if profiles.is_empty() && (extras.is_empty() || manifest.is_none()) {
        return Vec::new();
    }

    let owners = match &manifest {
        Some(_) => Owners::default(),
        None => owners_of(dir, &profiles, look),
    };
    let lock = manifest
        .as_ref()
        .map(|m| m.with_file_name("Cargo.lock"))
        .or_else(|| owners.found.first().map(|o| o.join("Cargo.lock")));
    let target = Target {
        dir,
        game: lock
            .as_ref()
            .and_then(|l| look.text(l))
            .is_some_and(|text| text.contains("name = \"bevy\"")),
        manifest,
        owners,
        tree: look.tree(dir),
    };

    let mut shapes: Vec<Shape> = profiles.iter().map(|p| shape_of(&target, p)).collect();
    let settled = look.is_settled(target.tree.total());
    let plain = strangers.is_empty()
        && !extras.contains(&"criterion")
        && shapes.iter().all(|s| s.strangers.is_empty() && !s.finished);
    if settled && plain {
        return vec![target
            .unit("target", "Cargo build output", dir.to_path_buf(), look)
            .costs(
                Cleanup::Rebuild,
                "The next build compiles everything again, dependencies included. Nothing is \
                 downloaded.",
            )
            .locked_by(&profiles, dir)];
    }

    let mut units = Vec::new();
    for shape in &mut shapes {
        units.extend(profile_units(&target, shape, look));
    }
    for extra in extras {
        let base = dir.join(extra);
        units.push(match extra {
            "doc" => target
                .unit("doc", "Generated documentation", base, look)
                .costs(Cleanup::Rebuild, "`cargo doc` writes it again when asked."),
            "package" => target.unit("package", "Packaged crates", base, look).costs(
                Cleanup::Rebuild,
                "`cargo package` makes them again when asked.",
            ),
            _ => target
                .unit("criterion", "Benchmark results", base, look)
                .costs(
                    Cleanup::Obsolete,
                    "Benchmarks can run again, but earlier results to compare against are gone.",
                )
                .because(EvidenceKind::FinishedOutput {
                    what: "saved benchmark baselines".into(),
                }),
        });
    }
    if let (Some(first), false) = (units.first_mut(), strangers.is_empty()) {
        first.evidence.push(EvidenceKind::LeftAlone {
            what: some_of(&strangers),
        });
    }
    units
}

/// Profile folders at or a little below `target/<name>`: directly, inside a
/// platform folder, or inside a tool's own target folder.
fn find_profiles(target: &Path, rel: &str, depth: usize, out: &mut Vec<Profile>) {
    let Some(names) = Place::read(&target.join(rel)) else {
        return;
    };
    let cargo_was_here = LOCKS.iter().any(|lock| names.file(lock).is_some());
    // Installers can outlive the files they were built from.
    let built_here = ["incremental", "build", "deps", "bundle"]
        .iter()
        .any(|name| names.dir(name).is_some());
    if cargo_was_here && built_here {
        out.push(Profile {
            rel: rel.to_string(),
            names,
        });
        return;
    }
    if depth < 2 {
        for child in names.dirs() {
            if !INTERNALS.contains(&child) {
                find_profiles(target, &format!("{rel}/{child}"), depth + 1, out);
            }
        }
    }
}

/// A profile folder, sorted into what Cargo put there and what it did not.
struct Shape {
    rel: String,
    internals: Vec<String>,
    strangers: Vec<String>,
    /// Installers and packages somebody asked for.
    finished: bool,
}

fn shape_of(target: &Target<'_>, profile: &Profile) -> Shape {
    let names = &profile.names;
    let internals: Vec<String> = INTERNALS
        .iter()
        .filter_map(|name| names.dir(name))
        .map(str::to_string)
        .collect();
    let programs: Vec<&str> = names
        .files()
        .filter_map(|f| f.strip_suffix(".d"))
        .map(|stem| stem.strip_prefix("lib").unwrap_or(stem))
        .collect();
    let mut strangers = Vec::new();
    for name in names.dirs() {
        let staging = matches!(name, "wix" | "nsis" | "WixTools" | "resources" | "_up_");
        if !(internals.iter().any(|i| i == name)
            || name == "bundle"
            || name.ends_with(".dSYM")
            || (staging && target.is_tauri()))
        {
            strangers.push(name.to_string());
        }
    }
    for name in names.files() {
        let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
        let stem = stem.strip_prefix("lib").unwrap_or(stem);
        let built = matches!(
            ext,
            "d" | "rlib"
                | "rmeta"
                | "pdb"
                | "dylib"
                | "so"
                | "dll"
                | "a"
                | "lib"
                | "exp"
                | "exe"
                | "wasm"
                | "dwp"
        );
        let program = programs.contains(&name) || programs.contains(&stem);
        if !(built || program || LOCKS.contains(&name)) {
            strangers.push(name.to_string());
        }
    }
    let bundle = target.dir.join(&profile.rel).join("bundle");
    Shape {
        finished: names.dir("bundle").is_some() && !finished_in(&bundle).is_empty(),
        rel: profile.rel.clone(),
        internals,
        strangers,
    }
}

const FINISHED: [&str; 10] = [
    "dmg", "app", "msi", "exe", "deb", "rpm", "appimage", "pkg", "msix", "gz",
];

/// Finished installers below a `bundle` folder, as `dmg/App_1.0.0.dmg`.
fn finished_in(bundle: &Path) -> Vec<String> {
    let Some(formats) = Place::read(bundle) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for format in formats.dirs() {
        let Some(inside) = Place::read(&bundle.join(format)) else {
            continue;
        };
        for name in inside.files().chain(inside.dirs()) {
            let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase());
            if ext.is_some_and(|e| FINISHED.contains(&e.as_str())) && !is_half_made(name) {
                found.push(format!("{format}/{name}"));
            }
        }
    }
    found
}

/// `rw.<process>.<name>.dmg` is the writable image the disk image script works
/// in and deletes when it finishes. One that is still there was interrupted.
fn is_half_made(name: &str) -> bool {
    name.strip_prefix("rw.")
        .and_then(|rest| rest.split_once('.'))
        .is_some_and(|(pid, rest)| {
            !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()) && rest.ends_with(".dmg")
        })
}

fn profile_units(target: &Target<'_>, shape: &Shape, look: &Look<'_>) -> Vec<Unit> {
    let base = target.dir.join(&shape.rel);
    let title = title_of(&shape.rel);
    let mut units = Vec::new();
    let Some(totals) = target.tree.at(&shape.rel) else {
        return units;
    };
    let inline = super::lower_first(&title);
    let locks: Vec<PathBuf> = LOCKS.iter().map(|l| base.join(l)).collect();
    let of = |id: &str, label: String, base: PathBuf| {
        let mut unit = target.unit(format!("{id}:{}", shape.rel), label, base, look);
        unit.locks = locks.clone();
        unit
    };

    let mut profile = of("profile", format!("{title} build"), base.clone()).costs(
        Cleanup::Rebuild,
        format!(
            "The next {} build compiles everything again, dependencies included{}. Nothing is \
             downloaded.",
            title.to_lowercase(),
            if target.game {
                ", which takes a while with Bevy"
            } else {
                ""
            }
        ),
    );
    if !shape.strangers.is_empty() || shape.finished {
        profile = profile.only(shape.internals.clone());
        profile.label = format!("{title} build files");
    }
    if !shape.strangers.is_empty() {
        profile = profile.because(EvidenceKind::LeftAlone {
            what: some_of(&shape.strangers),
        });
    }
    units.push(profile);

    // While the profile is in use, look for the parts of it that are not.
    if !look.is_settled(totals) {
        units.extend(
            other_compilers(&base, &shape.rel, target, look).map(|(parts, days)| {
                of(
                    "compiler",
                    format!("{title} output from another Rust version"),
                    base.clone(),
                )
                .only(parts)
                .costs(
                    Cleanup::Obsolete,
                    "Only needed if you go back to that Rust version, which would compile it \
                     again.",
                )
                .because(EvidenceKind::Superseded {
                    by: format!(
                        "another Rust version made these, and it last built something here \
                         {days} days ago"
                    ),
                })
            }),
        );
        let incremental = format!("{}/incremental", shape.rel);
        if target.tree.at(&incremental).is_some() {
            let stale: Vec<String> = target
                .tree
                .children(&incremental)
                .filter(|(_, crate_)| look.is_settled(crate_))
                .filter_map(|(rel, _)| Some(rel.rsplit_once('/')?.1.to_string()))
                .collect();
            let folder = base.join("incremental");
            if !stale.is_empty() && target.tree.children(&incremental).count() > stale.len() {
                units.push(
                    of(
                        "stale-incremental",
                        format!("Old incremental {inline} caches"),
                        folder.clone(),
                    )
                    .only(stale)
                    .costs(
                        Cleanup::Cache,
                        "A crate whose cache goes compiles once at full length the next time \
                             you change it.",
                    ),
                );
            }
            let mut whole = of("incremental", format!("Incremental {inline} cache"), folder).costs(
                Cleanup::Cache,
                "Your own crates compile once at full length the next time you change them. \
                 Dependencies are not affected.",
            );
            // Every build in progress has one. Only a large one is a choice
            // worth putting in front of somebody.
            whole.threshold *= 40;
            units.push(whole);
        }
    }

    let bundle = base.join("bundle");
    let finished = finished_in(&bundle);
    if !finished.is_empty() {
        units.push(
            of(
                "installers",
                format!("Finished {inline} installers"),
                bundle.clone(),
            )
            .only(finished.clone())
            .costs(
                Cleanup::Rebuild,
                "These are finished installers. The same version may not build again once the \
                     code has moved on.",
            )
            .because(EvidenceKind::FinishedOutput {
                what: some_of(&finished),
            }),
        );
    }
    let half_made: Vec<String> = ["macos", "dmg"]
        .iter()
        .filter_map(|format| Some((format, Place::read(&bundle.join(format))?)))
        .flat_map(|(format, inside)| {
            inside
                .files()
                .filter(|name| is_half_made(name))
                .map(|name| format!("{format}/{name}"))
                .collect::<Vec<_>>()
        })
        .collect();
    if !half_made.is_empty() {
        let mut unit = of("staging", "Unfinished disk images".into(), bundle)
            .only(half_made)
            .costs(Cleanup::Obsolete, "Nothing. The next bundle makes its own.")
            .because(EvidenceKind::Interrupted {
                what: "the disk image script deletes these when it finishes".into(),
            });
        unit.settle_days = 1;
        units.push(unit);
    }
    units
}

/// Unit folders built by a compiler the project has moved on from, and how
/// long ago that compiler was last used here. Only for the layout in which a
/// unit is one folder.
fn other_compilers(
    profile: &Path,
    rel: &str,
    target: &Target<'_>,
    look: &Look<'_>,
) -> Option<(Vec<String>, u32)> {
    struct Compiler {
        newest: i64,
        units: Vec<String>,
    }
    let build = profile.join("build");
    let mut compilers: HashMap<u64, Compiler> = HashMap::new();
    let mut seen = 0;
    for package in Place::read(&build)?.dirs() {
        let folder = build.join(package);
        let Some(units) = Place::read(&folder) else {
            continue;
        };
        for unit in units.dirs() {
            seen += 1;
            if seen > MAX_UNITS || (look.cancel)() {
                return None;
            }
            let Some(compiler) = compiler_of(&folder.join(unit), look) else {
                // Not a unit folder as Cargo 1.100 makes them. If this is the
                // older layout, nothing in it can go on its own.
                continue;
            };
            let part = format!("build/{package}/{unit}");
            let newest = target.tree.at(&format!("{rel}/{part}"))?.newest_unix?;
            let known = compilers.entry(compiler).or_insert(Compiler {
                newest: i64::MIN,
                units: Vec::new(),
            });
            known.newest = known.newest.max(newest);
            known.units.push(part);
        }
    }
    let current = compilers.values().map(|c| c.newest).max()?;
    let limit = look.now_unix - i64::from(look.stale_days) * crate::clock::DAY;
    let mut parts = Vec::new();
    let mut last_used = i64::MIN;
    for compiler in compilers.into_values() {
        if compiler.newest < current && compiler.newest <= limit {
            last_used = last_used.max(compiler.newest);
            parts.extend(compiler.units);
        }
    }
    (!parts.is_empty()).then(|| (parts, look.days_since(last_used)))
}

/// The compiler that built one unit, from its fingerprint.
fn compiler_of(unit: &Path, look: &Look<'_>) -> Option<u64> {
    let names = Place::read(unit)?;
    names.dir("out")?;
    let prints = unit.join(names.dir("fingerprint")?);
    let print = Place::read(&prints)?;
    let json = print.files().find(|f| f.ends_with(".json"))?.to_string();
    look.json(&prints.join(json))?.get("rustc")?.as_u64()
}

/// "Debug", "Release", "Debug for aarch64-apple-ios", "Dist".
fn title_of(rel: &str) -> String {
    let (platform, profile) = match rel.rsplit_once('/') {
        Some((platform, profile)) => (Some(platform), profile),
        None => (None, rel),
    };
    let mut title: String = profile.to_string();
    if let Some(first) = title.get(..1) {
        title = first.to_uppercase() + &title[1..];
    }
    match platform {
        Some(platform) => format!("{title} {platform}"),
        None => title,
    }
}

/// The projects a target folder was built from.
#[derive(Debug, Default)]
struct Owners {
    found: Vec<PathBuf>,
    /// Source files it names that are no longer there.
    lost: Vec<PathBuf>,
}

/// Cargo leaves `<program>.d` beside each finished program, naming the source
/// files it came from with their full paths.
fn owners_of(target: &Path, profiles: &[Profile], look: &Look<'_>) -> Owners {
    let mut owners = Owners::default();
    let lists = profiles.iter().flat_map(|p| {
        p.names
            .files()
            .filter(|f| f.ends_with(".d"))
            .map(|f| target.join(&p.rel).join(f))
            .collect::<Vec<_>>()
    });
    for list in lists.take(64) {
        let Some(text) = look.text(&list) else {
            continue;
        };
        for source in sources_in(&text).take(400) {
            if paths::is_within(&source, target)
                || source.components().any(|c| c.as_os_str() == ".cargo")
            {
                continue;
            }
            if !git::real_file(&source) {
                if owners.lost.len() < 8 {
                    owners.lost.push(source);
                }
                continue;
            }
            let project = source
                .ancestors()
                .skip(1)
                .filter(|dir| git::real_file(&dir.join("Cargo.toml")))
                .last();
            if let Some(project) = project {
                if !owners.found.iter().any(|o| o == project) {
                    owners.found.push(project.to_path_buf());
                }
            }
        }
    }
    owners.found.sort();
    owners
}

/// The right-hand side of a make rule, with `\ ` standing for a space.
fn sources_in(rule: &str) -> impl Iterator<Item = PathBuf> + '_ {
    let right = rule
        .lines()
        .next()
        .and_then(|line| line.split_once(": "))
        .map_or("", |(_, right)| right);
    let mut rest = right;
    std::iter::from_fn(move || loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return None;
        }
        let mut name = String::new();
        let mut chars = rest.char_indices().peekable();
        let mut end = rest.len();
        while let Some((at, c)) = chars.next() {
            if c == '\\' && chars.peek().is_some_and(|(_, next)| *next == ' ') {
                name.push(' ');
                chars.next();
            } else if c == ' ' {
                end = at;
                break;
            } else {
                name.push(c);
            }
        }
        rest = &rest[end..];
        let path = PathBuf::from(name);
        if path.is_absolute() {
            return Some(path);
        }
    })
}

impl Target<'_> {
    fn is_tauri(&self) -> bool {
        self.manifest
            .iter()
            .filter_map(|m| m.parent())
            .chain(self.owners.found.iter().map(PathBuf::as_path))
            .any(|root| {
                ["tauri.conf.json", "Tauri.toml", "tauri.conf.json5"]
                    .iter()
                    .any(|n| {
                        git::real_file(&root.join(n))
                            || git::real_file(&root.join("src-tauri").join(n))
                    })
            })
    }

    fn unit(
        &self,
        id: impl Into<String>,
        label: impl Into<String>,
        base: PathBuf,
        look: &Look<'_>,
    ) -> Unit {
        let mut unit = Unit::new(ID, id, label, base, look)
            .inside(self.dir)
            .category(if self.game {
                Category::GameDev
            } else {
                Category::DeveloperDebris
            })
            .built_by(BUILDERS)
            .made_of_packages()
            .proven_by(self.dir.join("CACHEDIR.TAG"))
            .because(EvidenceKind::GeneratedBy {
                tool: "Cargo".into(),
                proof: "it carries Cargo's cache marker and build records".into(),
            });
        if let Some(manifest) = &self.manifest {
            return unit
                .proven_by(manifest.clone())
                .because(EvidenceKind::RebuildableFrom {
                    source: "Cargo.toml".into(),
                });
        }
        unit.owners = self.owners.found.clone();
        if self.owners.found.is_empty() {
            if let Some(lost) = self.owners.lost.first() {
                unit = unit.because(EvidenceKind::OriginGone {
                    what: format!("The project it was built from ({})", lost.display()),
                });
            }
            unit
        } else {
            let names: Vec<String> = self
                .owners
                .found
                .iter()
                .filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
                .collect();
            unit.because(EvidenceKind::RebuildableFrom {
                source: format!("the source of {}", some_of(&names)),
            })
        }
    }
}

impl Unit {
    fn locked_by(mut self, profiles: &[Profile], target: &Path) -> Unit {
        self.locks = profiles
            .iter()
            .flat_map(|p| LOCKS.iter().map(|l| target.join(&p.rel).join(l)))
            .collect();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_titles_read_like_words() {
        assert_eq!(title_of("debug"), "Debug");
        assert_eq!(
            title_of("aarch64-apple-ios/release"),
            "Release aarch64-apple-ios"
        );
        assert_eq!(title_of("rust-analyzer/debug"), "Debug rust-analyzer");
    }

    #[test]
    fn only_the_scripts_own_working_image_counts_as_unfinished() {
        assert!(is_half_made("rw.4711.Scuttle_0.2.0_aarch64.dmg"));
        assert!(!is_half_made("Scuttle_0.2.0_aarch64.dmg"));
        assert!(!is_half_made("rw.final.dmg"));
    }

    #[cfg(unix)]
    #[test]
    fn dependency_lists_are_read_with_their_escapes() {
        let rule = "/t/debug/app: /w/my\\ app/src/main.rs /w/my\\ app/build.rs relative.rs\n\n/x:";
        let found: Vec<PathBuf> = sources_in(rule).collect();
        assert_eq!(
            found,
            [
                PathBuf::from("/w/my app/src/main.rs"),
                PathBuf::from("/w/my app/build.rs")
            ]
        );
    }
}
