//! C, C++, Swift and Xcode: folders a generator filled and can fill again.
//!
//! CMake and Meson both write down which source folder a build folder belongs
//! to. That record is the evidence; the folder's name is not looked at.

use std::path::{Path, PathBuf};

use super::{git, some_of, Look, Place, Unit};
use crate::evidence::EvidenceKind;
use crate::model::{Category, Cleanup};
use crate::safety::paths;

const ID: &str = "native";
const BUILDERS: &[&str] = &[
    "cmake", "ninja", "make", "gmake", "clang", "clang++", "gcc", "g++", "cc1", "cc1plus", "ld",
    "cl", "link", "msbuild", "meson", "ctest", "lldb", "gdb", "swift", "swiftc",
];
const XCODE: &[&str] = &["xcode", "xcodebuild", "swift-frontend", "clang", "ibtoold"];

pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut units = Vec::new();
    units.extend(cmake(place, look));
    units.extend(meson(place, look));
    units.extend(visual_studio(place, look));
    units.extend(swift_package(place, look));
    units.extend(pods(place, look));
    units
}

/// `KEY:TYPE=value` in CMakeCache.txt.
fn cached(cache: &str, key: &str) -> Option<PathBuf> {
    cache.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.split(':').next()? == key).then(|| PathBuf::from(value.trim()))
    })
}

fn cmake(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let cache = place.root.join(place.file("CMakeCache.txt")?);
    place.dir("CMakeFiles")?;
    let text = look.text(&cache)?;
    let source = cached(&text, "CMAKE_HOME_DIRECTORY")?;
    // The folder has to be where the record says it is, and it has to be a
    // folder of its own: built in place, output and source are one folder.
    let recorded = cached(&text, "CMAKE_CACHEFILE_DIR")?;
    let same = |a: &Path, b: &Path| paths::folded_components(a) == paths::folded_components(b);
    if !same(&recorded, &place.root) || same(&source, &place.root) {
        return None;
    }

    let manifest = source.join("CMakeLists.txt");
    let unit = Unit::new(ID, "cmake", "CMake build", place.root.clone(), look)
        .built_by(BUILDERS)
        .made_of_packages()
        .proven_by(cache)
        .because(EvidenceKind::GeneratedBy {
            tool: "CMake".into(),
            proof: "its cache names this folder and the source it was made from".into(),
        });
    let mut unit = if git::real_file(&manifest) {
        unit.proven_by(manifest)
            .because(EvidenceKind::RebuildableFrom {
                source: "CMakeLists.txt".into(),
            })
    } else {
        unit.because(EvidenceKind::OriginGone {
            what: format!("The source it was built from ({})", source.display()),
        })
    };
    unit.owners = vec![source];

    // The options somebody configured it with live in CMakeCache.txt and
    // nowhere else, and `_deps` holds repositories it fetched. Both stay.
    let (built, left) = built_by_cmake(place);
    if built.is_empty() {
        return None;
    }
    if !left.is_empty() {
        unit = unit.because(EvidenceKind::LeftAlone {
            what: some_of(&left),
        });
    }
    Some(unit.only(built).costs(
        Cleanup::Rebuild,
        "Run `cmake .` in this folder, then build again. The options it was configured with are \
         kept, and nothing is downloaded.",
    ))
}

/// What a build put in its folder, and what else is there.
fn built_by_cmake(place: &Place) -> (Vec<String>, Vec<String>) {
    const FOLDERS: [&str; 15] = [
        "cmakefiles",
        "testing",
        "bin",
        "lib",
        "lib64",
        "debug",
        "release",
        "relwithdebinfo",
        "minsizerel",
        "x64",
        "win32",
        "generated",
        "include",
        "_cpack_packages",
        "build",
    ];
    const FILES: [&str; 14] = [
        "a", "lib", "so", "dylib", "dll", "exe", "pdb", "ilk", "exp", "o", "obj", "wasm", "pch",
        "idb",
    ];
    // Every target has a folder of its own: `CMakeFiles/app.dir`.
    let targets = place
        .dir("CMakeFiles")
        .and_then(|d| Place::read(&place.root.join(d)))
        .unwrap_or_default();
    let mut built = Vec::new();
    let mut left = Vec::new();
    for name in place.dirs() {
        let lower = name.to_lowercase();
        if FOLDERS.contains(&lower.as_str())
            || lower.ends_with(".dir")
            || lower.ends_with(".tlog")
            || git::real_dir(&place.root.join(name).join("CMakeFiles"))
        {
            built.push(name.to_string());
        } else if !matches!(lower.as_str(), "_deps" | ".cmake" | "vcpkg_installed") {
            left.push(name.to_string());
        }
    }
    for name in place.files() {
        let lower = name.to_lowercase();
        let (stem, ext) = lower.rsplit_once('.').unwrap_or((&lower, ""));
        let program = ext.is_empty() && targets.dir(&format!("{stem}.dir")).is_some();
        // `libz.so.1.3` ends in a version.
        if program || FILES.contains(&ext) || lower.contains(".so.") {
            built.push(name.to_string());
        } else if ["dmg", "msi", "deb", "rpm", "pkg", "zip", "gz", "appimage"].contains(&ext) {
            left.push(name.to_string());
        }
    }
    (built, left)
}

fn meson(place: &Place, look: &Look<'_>) -> Option<Unit> {
    place.file("build.ninja")?;
    let private = place.root.join(place.dir("meson-private")?);
    let info = place
        .root
        .join(place.dir("meson-info")?)
        .join("meson-info.json");
    git::real_file(&private.join("coredata.dat")).then_some(())?;
    let source = PathBuf::from(look.json(&info)?.pointer("/directories/source")?.as_str()?);
    let manifest = source.join("meson.build");
    let unit = Unit::new(ID, "meson", "Meson build", place.root.clone(), look)
        .built_by(BUILDERS)
        .proven_by(info)
        .because(EvidenceKind::GeneratedBy {
            tool: "Meson".into(),
            proof: "its record names the source it was made from".into(),
        })
        .costs(Cleanup::Rebuild, "Set the build up and compile again.");
    let mut unit = if git::real_file(&manifest) {
        unit.proven_by(manifest)
            .because(EvidenceKind::RebuildableFrom {
                source: "meson.build".into(),
            })
    } else {
        unit.because(EvidenceKind::OriginGone {
            what: format!("The source it was built from ({})", source.display()),
        })
    };
    unit.owners = vec![source];
    Some(unit)
}

/// Visual C++ leaves a `<project>.tlog` folder, its own record of what each
/// step read and wrote, in every intermediate folder.
fn visual_studio(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut units = Vec::new();
    let project = place.file_ending(&[".vcxproj"]);
    let solution = place.file_ending(&[".sln", ".slnx"]);
    if let Some(project) = project {
        let mut parts = Vec::new();
        for platform in ["x64", "Win32", "ARM64", ""] {
            for configuration in ["Debug", "Release"] {
                let rel = if platform.is_empty() {
                    configuration.to_string()
                } else {
                    format!("{platform}/{configuration}")
                };
                let folder = place.root.join(&rel);
                let Some(inside) = Place::read(&folder) else {
                    continue;
                };
                let mut candidates = vec![(rel.clone(), inside)];
                if let Some(nested) = candidates[0].1.dir(&stem(project)).map(str::to_string) {
                    if let Some(place) = Place::read(&folder.join(&nested)) {
                        candidates.push((format!("{rel}/{nested}"), place));
                    }
                }
                for (rel, inside) in candidates {
                    let intermediate = inside.dir_ending(&[".tlog"]).is_some()
                        && inside.files().all(|f| {
                            let lower = f.to_lowercase();
                            [
                                "obj",
                                "pch",
                                "pdb",
                                "ilk",
                                "idb",
                                "log",
                                "res",
                                "tlog",
                                "recipe",
                                "lastbuildstate",
                                "iobj",
                                "ipdb",
                                "ifc",
                                "enc",
                                "sbr",
                                "asm",
                                "txt",
                            ]
                            .iter()
                            .any(|e| lower.ends_with(&format!(".{e}")))
                        });
                    if intermediate {
                        parts.push(rel);
                    }
                }
            }
        }
        if !parts.is_empty() {
            units.push(
                Unit::new(
                    ID,
                    "vc",
                    "Visual C++ intermediate files",
                    place.root.clone(),
                    look,
                )
                .scattered()
                .only(parts)
                .built_by(BUILDERS)
                .proven_by(place.root.join(project))
                .because(EvidenceKind::GeneratedBy {
                    tool: "Visual C++".into(),
                    proof: "its own build log folder is inside each of them".into(),
                })
                .because(EvidenceKind::RebuildableFrom {
                    source: project.to_string(),
                })
                .costs(
                    Cleanup::Rebuild,
                    "The next build compiles every file again. Finished programs stay.",
                ),
            );
        }
    }
    if let (Some(_), Some(vs)) = (project.or(solution), place.dir(".vs")) {
        // `ipch` is IntelliSense's precompiled headers. The rest of `.vs` is
        // how a person arranged their windows.
        let base = place.root.join(vs);
        let mut parts = Vec::new();
        for outer in Place::read(&base).unwrap_or_default().dirs() {
            for inner in Place::read(&base.join(outer)).unwrap_or_default().dirs() {
                if git::real_dir(&base.join(outer).join(inner).join("ipch")) {
                    parts.push(format!("{outer}/{inner}/ipch"));
                }
            }
        }
        if !parts.is_empty() {
            units.push(
                Unit::new(ID, "ipch", "IntelliSense cache", base, look)
                    .only(parts)
                    .category(Category::DevCaches)
                    .built_by(BUILDERS)
                    .because(EvidenceKind::GeneratedBy {
                        tool: "Visual Studio".into(),
                        proof: "`ipch` is where it keeps precompiled headers".into(),
                    })
                    .because(EvidenceKind::RebuildableFrom {
                        source: "the solution".into(),
                    })
                    .costs(
                        Cleanup::Cache,
                        "Code completion is slower until it is filled again.",
                    ),
            );
        }
    }
    units
}

fn stem(file: &str) -> String {
    file.rsplit_once('.').map_or(file, |(s, _)| s).to_string()
}

fn swift_package(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let manifest = place.root.join(place.file("Package.swift")?);
    let base = place.root.join(place.dir(".build")?);
    git::real_file(&base.join("workspace-state.json")).then_some(())?;
    // Dependencies are repositories checked out in here. They stay, so nothing
    // has to be fetched again.
    let built: Vec<String> = Place::read(&base)?
        .dirs()
        .filter(|name| {
            !matches!(
                *name,
                "checkouts" | "repositories" | "artifacts" | "registry"
            )
        })
        .map(str::to_string)
        .collect();
    if built.is_empty() {
        return None;
    }
    Some(
        Unit::new(ID, "swiftpm", "Swift package build", base, look)
            .only(built)
            .built_by(BUILDERS)
            .made_of_packages()
            .proven_by(manifest)
            .because(EvidenceKind::GeneratedBy {
                tool: "Swift Package Manager".into(),
                proof: "its workspace record is inside".into(),
            })
            .because(EvidenceKind::RebuildableFrom {
                source: "Package.swift".into(),
            })
            .costs(
                Cleanup::Rebuild,
                "The next build compiles everything again. Dependencies it checked out stay.",
            ),
    )
}

fn pods(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let lock = place.root.join(place.file("Podfile.lock")?);
    let base = place.root.join(place.dir("Pods")?);
    let manifest = base.join("Manifest.lock");
    let matches = look.read(&lock)? == look.read(&manifest)?;
    let mut unit = Unit::new(ID, "pods", "CocoaPods packages", base, look)
        .category(Category::DevCaches)
        .built_by(XCODE)
        .made_of_packages()
        .proven_by(lock)
        .proven_by(manifest)
        .because(EvidenceKind::GeneratedBy {
            tool: "CocoaPods".into(),
            proof: "its manifest is inside".into(),
        })
        .because(EvidenceKind::RebuildableFrom {
            source: "Podfile.lock".into(),
        })
        .because(EvidenceKind::NeedsDownload {
            what: "every pod".into(),
        })
        .costs(
            Cleanup::Download,
            "Run `pod install` before opening this project again.",
        )
        .needed_until_quiet_for(look.stale_days.max(30));
    if !matches {
        unit = unit.because(EvidenceKind::MayNotDownload {
            why: "what is installed does not match Podfile.lock".into(),
        });
    }
    Some(unit)
}

/// One project's folder in Xcode's DerivedData, which records the project it
/// was made for and when it was last opened.
pub fn derived_data(folder: &Path, look: &Look<'_>) -> Option<(Unit, Option<PathBuf>)> {
    let info = folder.join("info.plist");
    let project = made_for(&look.read(&info)?)?;
    let inside = Place::read(folder)?;
    // `SourcePackages` holds checked-out repositories and `Logs` holds test
    // results; both stay.
    let built: Vec<String> = [
        "Build",
        "Index.noindex",
        "Index",
        "TextIndex",
        "ModuleCache.noindex",
        "CompilationCache.noindex",
    ]
    .iter()
    .filter_map(|name| inside.dir(name))
    .map(str::to_string)
    .collect();
    if built.is_empty() {
        return None;
    }
    let unit = Unit::new(
        ID,
        "derived-data",
        "Xcode derived data",
        folder.to_path_buf(),
        look,
    )
    .built_by(XCODE)
    .made_of_packages()
    .only(built)
    .proven_by(info)
    .because(EvidenceKind::GeneratedBy {
        tool: "Xcode".into(),
        proof: "its record names the project this was made for".into(),
    })
    .costs(
        Cleanup::Rebuild,
        "Xcode builds and indexes the project again the next time you open it.",
    );
    let there = std::fs::symlink_metadata(&project).is_ok();
    let unit = if there {
        unit.because(EvidenceKind::RebuildableFrom {
            source: "the project".into(),
        })
    } else {
        unit.because(EvidenceKind::OriginGone {
            what: format!("The project it was made for ({})", project.display()),
        })
    };
    Some((unit, there.then_some(project)))
}

#[cfg(target_os = "macos")]
fn made_for(record: &[u8]) -> Option<PathBuf> {
    let record = plist::Value::from_reader(std::io::Cursor::new(record)).ok()?;
    let project = record.as_dictionary()?.get("WorkspacePath")?.as_string()?;
    Some(PathBuf::from(project))
}

/// Xcode runs on macOS only, so nothing else leaves such a record.
#[cfg(not(target_os = "macos"))]
fn made_for(_record: &[u8]) -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_entries_are_read_by_key() {
        let text = "# comment\nCMAKE_HOME_DIRECTORY:INTERNAL=/w/app\nCMAKE_CACHEFILE_DIR:INTERNAL=/w/app/build\n";
        assert_eq!(cached(text, "CMAKE_HOME_DIRECTORY"), Some("/w/app".into()));
        assert_eq!(cached(text, "CMAKE_HOME"), None);
    }
}
