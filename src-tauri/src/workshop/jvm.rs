//! Java, Kotlin and Android: Gradle and Maven output.
//!
//! A build with forty modules is one build. It is reported from its top
//! folder, split only into the modules that are still being built and the ones
//! that are not.

use std::path::{Path, PathBuf};

use super::{some_of, Look, Place, Unit};
use crate::evidence::EvidenceKind;
use crate::model::{Category, Cleanup};

const ID: &str = "jvm";
const BUILDERS: &[&str] = &["java", "gradle", "gradlew", "mvn", "mvnd", "kotlinc", "adb"];
const GRADLE: [&str; 2] = ["build.gradle", "build.gradle.kts"];
const SETTINGS: [&str; 2] = ["settings.gradle", "settings.gradle.kts"];

/// What Gradle's own plugins put directly in a module's `build` folder.
const GRADLE_OUTPUT: [&str; 34] = [
    "classes",
    "libs",
    "tmp",
    "reports",
    "generated",
    "intermediates",
    "kotlin",
    "resources",
    "test-results",
    "docs",
    "jacoco",
    "install",
    "scripts",
    "kspcaches",
    "kotlintooling",
    "bin",
    "cxx",
    "compose",
    "dokka",
    "bootjar",
    "bootwar",
    "headers",
    "objs",
    "exe",
    "lib",
    "ksp",
    "extracted-include-protos",
    "extracted-protos",
    "publications",
    "compilelibs",
    "snapshots",
    "crashlytics",
    "native",
    "js",
];
/// Things people hand to other people: signed packages, distributions.
const GRADLE_FINISHED: [&str; 3] = ["outputs", "distributions", "compose"];
const MAVEN_OUTPUT: [&str; 18] = [
    "classes",
    "test-classes",
    "generated-sources",
    "generated-test-sources",
    "maven-status",
    "maven-archiver",
    "surefire-reports",
    "failsafe-reports",
    "antrun",
    "site",
    "apidocs",
    "jacoco",
    "test-results",
    "dependency-maven-plugin-markers",
    "javadoc-bundle-options",
    "archive-tmp",
    "quarkus",
    "docker",
];

pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut units = Vec::new();
    let gradle = |p: &Place| p.first_file(&GRADLE).is_some() || p.first_file(&SETTINGS).is_some();
    if gradle(place) && !look.has_leader(place, |above| above.first_file(&SETTINGS).is_some()) {
        units.extend(gradle_output(place, look));
        units.extend(gradle_caches(place, look));
    }
    if place.file("pom.xml").is_some()
        && !look.has_leader(place, |above| above.file("pom.xml").is_some())
    {
        units.extend(maven_output(place, look));
    }
    units
}

/// One module's contribution: what to take, and what was left.
struct Module {
    /// Below the top folder, with `/`.
    rel: String,
    folder: PathBuf,
    parts: Vec<String>,
    left: Vec<String>,
}

fn rel_to(top: &Path, dir: &Path) -> Option<String> {
    Some(dir.strip_prefix(top).ok()?.to_str()?.replace('\\', "/"))
}

fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        format!("{a}/{b}")
    }
}

fn gradle_output(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut modules = Vec::new();
    for module in look.places_below(&place.root) {
        if module.first_file(&GRADLE).is_none() {
            continue;
        }
        let Some(rel) = rel_to(&place.root, &module.root) else {
            continue;
        };
        if let Some(name) = module.dir("build") {
            let folder = module.root.join(name);
            let inside = Place::read(&folder).unwrap_or_default();
            // `tmp` is where every task writes its scratch files; a folder
            // with that and one real output has been through Gradle.
            let ran = inside.dir("tmp").is_some()
                && [
                    "classes",
                    "intermediates",
                    "libs",
                    "kotlin",
                    "reports",
                    "generated",
                ]
                .iter()
                .any(|n| inside.dir(n).is_some());
            if ran {
                modules.push(sort_module(
                    join(&rel, name),
                    folder,
                    &inside,
                    &GRADLE_OUTPUT,
                    |n| GRADLE_FINISHED.contains(&n),
                ));
            }
        }
        // Native code in an Android module is built beside `build`.
        if let Some(name) = module.dir(".cxx") {
            let folder = module.root.join(name);
            if ["Debug", "Release", "RelWithDebInfo", "cmake"]
                .iter()
                .any(|n| super::git::real_dir(&folder.join(n)))
            {
                modules.push(Module {
                    rel: join(&rel, name),
                    folder,
                    parts: Vec::new(),
                    left: Vec::new(),
                });
            }
        }
    }
    let locks = gradle_locks(&place.root);
    split_by_age(place, modules, look, |unit| {
        let mut unit = unit
            .because(EvidenceKind::GeneratedBy {
                tool: "Gradle".into(),
                proof: "each folder sits beside its build script and holds Gradle's task output"
                    .into(),
            })
            .because(EvidenceKind::RebuildableFrom {
                source: "the build script".into(),
            })
            .costs(
                Cleanup::Rebuild,
                "The next build runs every task again. Libraries already in Gradle's own cache \
                 are not downloaded.",
            );
        unit.locks = locks.clone();
        unit
    })
}

/// Everything recognised in a module's output folder, or the folder itself
/// when there is nothing else in it.
fn sort_module(
    rel: String,
    folder: PathBuf,
    inside: &Place,
    known: &[&str],
    finished: impl Fn(&str) -> bool,
) -> Module {
    let mut parts = Vec::new();
    let mut left = Vec::new();
    for name in inside.dirs() {
        let lower = name.to_lowercase();
        if finished(&lower) && holds_a_package(&folder.join(name), 0) {
            left.push(format!("{rel}/{name}"));
        } else if known.contains(&lower.as_str()) || finished(&lower) {
            parts.push(join(&rel, name));
        } else {
            left.push(format!("{rel}/{name}"));
        }
    }
    for name in inside.files() {
        let lower = name.to_lowercase();
        let ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
        if matches!(
            ext,
            "jar" | "war" | "ear" | "exec" | "lst" | "class" | "properties" | "log"
        ) {
            parts.push(join(&rel, name));
        } else {
            left.push(format!("{rel}/{name}"));
        }
    }
    if left.is_empty() {
        parts.clear();
    }
    Module {
        rel,
        folder,
        parts,
        left,
    }
}

/// An app or a distribution somebody could be about to upload.
fn holds_a_package(dir: &Path, depth: usize) -> bool {
    let Some(inside) = Place::read(dir) else {
        return false;
    };
    let result = inside.files().any(|name| {
        let lower = name.to_lowercase();
        [
            "apk", "aab", "aar", "zip", "tar", "gz", "dmg", "msi", "deb", "rpm", "exe", "pkg",
        ]
        .iter()
        .any(|ext| lower.ends_with(&format!(".{ext}")))
    }) || (depth < 4
        && inside
            .dirs()
            .any(|name| holds_a_package(&dir.join(name), depth + 1)));
    result
}

fn split_by_age(
    place: &Place,
    modules: Vec<Module>,
    look: &Look<'_>,
    describe: impl Fn(Unit) -> Unit,
) -> Vec<Unit> {
    let (mut old, mut current): (Vec<Module>, Vec<Module>) = modules
        .into_iter()
        .partition(|m| look.is_settled(look.tree(&m.folder).total()));
    // Nothing left to tell apart: it is simply the build's output.
    if current.is_empty() {
        std::mem::swap(&mut old, &mut current);
    }
    let mut units = Vec::new();
    for (id, modules) in [("old-output", old), ("output", current)] {
        if modules.is_empty() {
            continue;
        }
        let label = match (id, modules.len()) {
            ("old-output", 1) => "Old output of 1 module".to_string(),
            ("old-output", n) => format!("Old output of {n} modules"),
            (_, 1) => "Build output".to_string(),
            (_, n) => format!("Build output of {n} modules"),
        };
        let left: Vec<String> = modules.iter().flat_map(|m| m.left.clone()).collect();
        let parts = modules
            .iter()
            .flat_map(|m| {
                if m.left.is_empty() {
                    vec![m.rel.clone()]
                } else {
                    m.parts.clone()
                }
            })
            .collect::<Vec<_>>();
        if parts.is_empty() {
            continue;
        }
        let mut unit = Unit::new(ID, id, label, place.root.clone(), look)
            .scattered()
            .built_by(BUILDERS)
            .only(parts);
        if let Some(script) =
            place.first_file(&["pom.xml", GRADLE[0], GRADLE[1], SETTINGS[0], SETTINGS[1]])
        {
            unit = unit.proven_by(place.root.join(script));
        }
        if !left.is_empty() {
            unit = unit.because(EvidenceKind::LeftAlone {
                what: some_of(&left),
            });
        }
        units.push(describe(unit));
    }
    units
}

/// Gradle holds these while it works in a project.
fn gradle_locks(root: &Path) -> Vec<PathBuf> {
    let cache = root.join(".gradle");
    let mut locks = Vec::new();
    let Some(top) = Place::read(&cache) else {
        return locks;
    };
    let mut collect = |dir: PathBuf| {
        if let Some(inside) = Place::read(&dir) {
            locks.extend(
                inside
                    .files()
                    .filter(|f| f.ends_with(".lock"))
                    .map(|f| dir.join(f)),
            );
        }
    };
    for name in top.dirs() {
        let dir = cache.join(name);
        for inner in Place::read(&dir).unwrap_or_default().dirs() {
            collect(dir.join(inner));
        }
        collect(dir);
    }
    locks
}

fn gradle_caches(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut units = Vec::new();
    if let Some(name) = place.dir(".gradle") {
        let base = place.root.join(name);
        let inside = Place::read(&base).unwrap_or_default();
        let versioned = inside.dirs().any(|n| {
            n.starts_with(|c: char| c.is_ascii_digit())
                && super::git::real_dir(&base.join(n).join("fileHashes"))
        });
        if versioned || inside.dir("buildOutputCleanup").is_some() {
            let mut unit = Unit::new(ID, "project-cache", "Gradle project cache", base, look)
                .category(Category::DevCaches)
                .built_by(BUILDERS)
                .because(EvidenceKind::GeneratedBy {
                    tool: "Gradle".into(),
                    proof: "its file fingerprints are inside".into(),
                })
                .because(EvidenceKind::RebuildableFrom {
                    source: "the build script".into(),
                })
                .costs(Cleanup::Cache, "Gradle checks every file again once.");
            unit.locks = gradle_locks(&place.root);
            units.push(unit);
        }
    }
    if let Some(name) = place.dir(".kotlin") {
        let base = place.root.join(name);
        let inside = Place::read(&base).unwrap_or_default();
        if inside.dir("sessions").is_some() || inside.dir("metadata").is_some() {
            units.push(
                Unit::new(ID, "kotlin", "Kotlin compiler sessions", base, look)
                    .category(Category::DevCaches)
                    .built_by(BUILDERS)
                    .because(EvidenceKind::GeneratedBy {
                        tool: "Kotlin".into(),
                        proof: "its compiler sessions are inside".into(),
                    })
                    .because(EvidenceKind::RebuildableFrom {
                        source: "the build script".into(),
                    })
                    .costs(Cleanup::Cache, "The next Kotlin build takes longer once."),
            );
        }
    }
    units
}

fn maven_output(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut modules = Vec::new();
    for module in look.places_below(&place.root) {
        let (Some(_), Some(name)) = (module.file("pom.xml"), module.dir("target")) else {
            continue;
        };
        let folder = module.root.join(name);
        let inside = Place::read(&folder).unwrap_or_default();
        let ran = [
            "maven-status",
            "maven-archiver",
            "surefire-reports",
            "generated-sources",
        ]
        .iter()
        .any(|n| inside.dir(n).is_some());
        let Some(rel) = rel_to(&place.root, &module.root).filter(|_| ran) else {
            continue;
        };
        // An exploded web application is a folder named like its archive.
        let archives: Vec<String> = inside
            .files()
            .filter_map(|f| f.rsplit_once('.'))
            .filter(|(_, ext)| matches!(*ext, "war" | "ear" | "jar"))
            .map(|(stem, _)| stem.to_lowercase())
            .collect();
        let known: Vec<&str> = MAVEN_OUTPUT
            .into_iter()
            .chain(archives.iter().map(String::as_str))
            .collect();
        modules.push(sort_module(
            join(&rel, name),
            folder,
            &inside,
            &known,
            |_| false,
        ));
    }
    split_by_age(place, modules, look, |unit| {
        unit.because(EvidenceKind::GeneratedBy {
            tool: "Maven".into(),
            proof: "each folder sits beside a pom.xml and holds Maven's own records".into(),
        })
        .because(EvidenceKind::RebuildableFrom {
            source: "pom.xml".into(),
        })
        .costs(
            Cleanup::Rebuild,
            "The next build compiles, tests and packages everything again. What you installed \
             into your local Maven repository stays there.",
        )
    })
}
