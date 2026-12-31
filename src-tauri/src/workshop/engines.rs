//! Game engines and Blender.
//!
//! Engines mix scaffolding and somebody's work under one roof: Unreal's
//! `Saved` holds both shader debug dumps and autosaves, Godot's `.godot` holds
//! both an import cache and which scenes were open. So no engine folder is
//! ever offered by its top name. Each piece named here is one the engine's own
//! documentation calls generated, and everything not named stays.

use super::{git, Look, Place, Unit};
use crate::evidence::EvidenceKind;
use crate::model::{Category, Cleanup};

const ID: &str = "engines";
const UNITY: &[&str] = &["unity", "il2cpp", "bee_backend", "unityshadercompiler"];
const UNREAL: &[&str] = &[
    "unrealeditor",
    "ue4editor",
    "shadercompileworker",
    "unrealbuildtool",
    "automationtool",
    "dotnet",
    "clang",
    "cl",
    "link",
];
const GODOT: &[&str] = &["godot", "dotnet"];

pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut units = Vec::new();
    if place.is_unity() {
        units.extend(unity(place, look));
    }
    if let Some(project) = place.file_ending(&[".uproject"]) {
        units.extend(unreal(place, project, look));
    }
    if place.file("project.godot").is_some() {
        units.extend(godot(place, look));
    }
    if place.file("Cargo.toml").is_some() {
        units.extend(bevy(place, look));
    }
    units
}

fn unit(
    id: &str,
    label: &str,
    place: &Place,
    parts: Vec<String>,
    tool: &str,
    proof: &str,
    look: &Look<'_>,
) -> Unit {
    Unit::new(ID, id, label, place.root.clone(), look)
        .scattered()
        .only(parts)
        .category(Category::GameDev)
        .because(EvidenceKind::GeneratedBy {
            tool: tool.into(),
            proof: proof.into(),
        })
}

/// With asset processing switched on, Bevy converts everything in `assets`
/// and keeps the result, with a log of what it did. A build without the
/// processor reads only the result, so it is not scaffolding to everybody.
fn bevy(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let manifest = place.root.join(place.file("Cargo.toml")?);
    place.dir("assets")?;
    let base = place.root.join(place.dir("imported_assets")?);
    let log = base.join("log");
    if !git::real_file(&log) || !look.text(&manifest)?.contains("bevy") {
        return None;
    }
    Some(
        Unit::new(ID, "imported-assets", "Processed assets", base, look)
            .category(Category::GameDev)
            .proven_by(log)
            .because(EvidenceKind::GeneratedBy {
                tool: "Bevy".into(),
                proof: "its asset processor left its log in here".into(),
            })
            .because(EvidenceKind::RebuildableFrom {
                source: "`assets`".into(),
            })
            .because(EvidenceKind::ExpensiveToRemake {
                what: "A build without the asset processor cannot run until this is made again"
                    .into(),
            })
            .costs(
                Cleanup::Rebuild,
                "The originals in `assets` stay. Running the game with asset processing converts \
                 them again.",
            ),
    )
}

/// Folders among `wanted` that are there.
fn present(place: &Place, parent: &str, wanted: &[&str]) -> Vec<String> {
    let base = place.root.join(parent);
    let Some(inside) = Place::read(&base) else {
        return Vec::new();
    };
    wanted
        .iter()
        .filter_map(|name| inside.dir(name))
        .map(|name| format!("{parent}/{name}"))
        .collect()
}

fn unity(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let version = place.root.join("ProjectSettings/ProjectVersion.txt");
    let Some(editor) = look.text(&version).and_then(|text| {
        text.lines()
            .find_map(|l| l.strip_prefix("m_EditorVersion:"))
            .map(|v| v.trim().to_string())
    }) else {
        return Vec::new();
    };
    let tool = format!("Unity {editor}");
    let lock = place.root.join("Temp/UnityLockfile");
    let finish = |unit: Unit| {
        let mut unit = unit.built_by(UNITY).proven_by(version.clone()).because(
            EvidenceKind::RebuildableFrom {
                source: "Assets".into(),
            },
        );
        unit.locks.push(lock.clone());
        unit
    };
    let mut units = Vec::new();

    let library = place
        .dir("Library")
        .map(|name| (name, place.root.join(name)));
    if let Some((name, base)) = &library {
        let inside = Place::read(base).unwrap_or_default();
        // Either generation of the asset database proves whose folder it is.
        let imported = inside.file("ArtifactDB").is_some()
            || inside.file("SourceAssetDB").is_some()
            || inside.dir("Artifacts").is_some()
            || inside.dir("metadata").is_some();
        if imported {
            let caches = present(
                place,
                name,
                &[
                    "ShaderCache",
                    "Bee",
                    "BurstCache",
                    "il2cpp_cache",
                    "PlayerDataCache",
                    "BuildPlayerData",
                    "TempArtifacts",
                    "PramData",
                ],
            );
            if !caches.is_empty() {
                units.push(finish(
                    unit(
                        "unity-build",
                        "Unity build and shader caches",
                        place,
                        caches,
                        &tool,
                        "they sit beside the asset database of this project",
                        look,
                    )
                    .costs(
                        Cleanup::Cache,
                        "The next player build and shader compile start without a cache. Imported \
                         assets are not affected.",
                    ),
                ));
            }
            let assets = present(place, name, &["Artifacts", "metadata", "PackageCache"])
                .into_iter()
                .chain(
                    ["ArtifactDB", "SourceAssetDB"]
                        .iter()
                        .filter_map(|f| inside.file(f))
                        .map(|f| format!("{name}/{f}")),
                )
                .collect();
            units.push(finish(
                unit(
                    "unity-import",
                    "Unity imported assets",
                    place,
                    assets,
                    &tool,
                    "this is Unity's own database of imported assets",
                    look,
                )
                .made_of_packages()
                .because(EvidenceKind::ExpensiveToRemake {
                    what: "Unity imports every asset again when the project is opened, which can \
                           take hours in a large one"
                        .into(),
                })
                .costs(
                    Cleanup::Rebuild,
                    "Opening the project imports every asset again. In a large project that can \
                     take hours, and packages are downloaded again.",
                ),
            ));
        }
    }
    if let Some(name) = place.dir("Temp") {
        // A backup of the open scene lives here after a crash.
        let inside = Place::read(&place.root.join(name)).unwrap_or_default();
        let parts: Vec<String> = inside
            .dirs()
            .chain(inside.files())
            .filter(|n| {
                let lower = n.to_lowercase();
                !lower.contains("backup") && !lower.ends_with(".unity") && lower != "unitylockfile"
            })
            .map(|n| format!("{name}/{n}"))
            .collect();
        if inside.file("UnityLockfile").is_some() && !parts.is_empty() {
            units.push(finish(
                unit(
                    "unity-temp",
                    "Unity working files",
                    place,
                    parts,
                    &tool,
                    "Unity deletes this folder when it closes normally",
                    look,
                )
                .because(EvidenceKind::Interrupted {
                    what: "the editor stopped without tidying up".into(),
                })
                .costs(
                    Cleanup::Obsolete,
                    "Nothing. Unity makes a new one each time it opens.",
                ),
            ));
        }
    }
    if let Some(name) = place.dir("obj") {
        let inside = Place::read(&place.root.join(name)).unwrap_or_default();
        if inside.dir("Debug").is_some() || inside.dir("Release").is_some() {
            units.push(finish(
                unit(
                    "unity-obj",
                    "Script build files",
                    place,
                    vec![name.to_string()],
                    &tool,
                    "they come from the script projects Unity generates",
                    look,
                )
                .costs(
                    Cleanup::Rebuild,
                    "The code editor compiles the scripts again.",
                ),
            ));
        }
    }
    if let Some(unit) = old_logs(place, "Logs", &tool, "unity-logs", look) {
        units.push(finish(unit));
    }
    units
}

/// Logs past the point where anybody is still reading them.
fn old_logs(place: &Place, dir: &str, tool: &str, id: &str, look: &Look<'_>) -> Option<Unit> {
    let base = place.root.join(dir);
    let logs: Vec<String> = Place::read(&base)?
        .files()
        .filter(|f| f.to_lowercase().ends_with(".log"))
        .filter(|f| {
            look.modified(&base.join(f))
                .is_some_and(|at| look.days_since(at) >= look.stale_days)
        })
        .map(|f| format!("{dir}/{f}"))
        .collect();
    if logs.is_empty() {
        return None;
    }
    Some(
        unit(
            id,
            "Old logs",
            place,
            logs,
            tool,
            "it writes a log for every session",
            look,
        )
        .costs(
            Cleanup::Obsolete,
            "Only the record of what happened back then.",
        ),
    )
}

fn unreal(place: &Place, project: &str, look: &Look<'_>) -> Vec<Unit> {
    let manifest = place.root.join(project);
    let Some(json) = look.json(&manifest) else {
        return Vec::new();
    };
    if json.get("FileVersion").is_none() {
        return Vec::new();
    }
    let version = json
        .get("EngineAssociation")
        .and_then(|v| v.as_str())
        .filter(|v| v.len() < 12 && v.starts_with(|c: char| c.is_ascii_digit()));
    let tool = version.map_or("Unreal Engine".to_string(), |v| {
        format!("Unreal Engine {v}")
    });
    let finish = |unit: Unit| {
        unit.built_by(UNREAL)
            .proven_by(manifest.clone())
            .because(EvidenceKind::RebuildableFrom {
                source: project.to_string(),
            })
    };
    let mut units = Vec::new();

    let mut intermediate: Vec<String> = place
        .dir("Intermediate")
        .map(str::to_string)
        .into_iter()
        .collect();
    if let Some(plugins) = place.dir("Plugins") {
        // A plugin without its source cannot be compiled again, and then its
        // intermediate files may be all there is.
        let base = place.root.join(plugins);
        for name in Place::read(&base).unwrap_or_default().dirs() {
            let plugin = Place::read(&base.join(name)).unwrap_or_default();
            if let (Some(_), Some(dir)) = (plugin.dir("Source"), plugin.dir("Intermediate")) {
                intermediate.push(format!("{plugins}/{name}/{dir}"));
            }
        }
    }
    if !intermediate.is_empty() {
        units.push(finish(
            unit(
                "unreal-intermediate",
                "Unreal intermediate files",
                place,
                intermediate,
                &tool,
                "`Intermediate` is what the build tool and editor generate on the way",
                look,
            )
            .costs(
                Cleanup::Rebuild,
                "The editor and the build tool generate these again. Code projects compile fully \
                 once.",
            ),
        ));
    }
    if let Some(dir) = place.dir("DerivedDataCache") {
        units.push(finish(
            unit(
                "unreal-ddc",
                "Unreal derived data cache",
                place,
                vec![dir.to_string()],
                &tool,
                "it is the project's own derived data cache",
                look,
            )
            .because(EvidenceKind::ExpensiveToRemake {
                what: "Shaders and textures are prepared again as the editor needs them, which \
                       can take hours in a large project"
                    .into(),
            })
            .costs(
                Cleanup::Cache,
                "The editor compiles shaders and prepares textures again when you open the \
                 project. In a large one that can take hours.",
            ),
        ));
    }
    if let Some(saved) = place.dir("Saved") {
        // Only these. `Saved` is also where autosaves, backups, save games,
        // screenshots, movie renders and local settings live.
        let scraps = present(
            place,
            saved,
            &["ShaderDebugInfo", "Cooked", "MaterialStatsDebug"],
        );
        if !scraps.is_empty() {
            units.push(finish(
                unit(
                    "unreal-cooked",
                    "Unreal cooked content and shader dumps",
                    place,
                    scraps,
                    &tool,
                    "cooking and shader debugging write here on every run",
                    look,
                )
                .costs(
                    Cleanup::Rebuild,
                    "Packaging cooks the content again, which takes a while.",
                ),
            ));
        }
        let staged = present(place, saved, &["StagedBuilds"]);
        if !staged.is_empty() {
            units.push(finish(
                unit(
                    "unreal-staged",
                    "Unreal staged builds",
                    place,
                    staged,
                    &tool,
                    "packaging assembles the game here",
                    look,
                )
                .because(EvidenceKind::FinishedOutput {
                    what: "a packaged game, if it was never copied anywhere else".into(),
                })
                .costs(Cleanup::Rebuild, "Packaging assembles the game again."),
            ));
        }
        if let Some(unit) = old_logs(place, &format!("{saved}/Logs"), &tool, "unreal-logs", look) {
            units.push(finish(unit));
        }
    }
    units
}

fn godot(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let manifest = place.root.join("project.godot");
    let Some(text) = look.text(&manifest) else {
        return Vec::new();
    };
    if !text.contains("config_version=") {
        return Vec::new();
    }
    let finish = |unit: Unit| {
        unit.built_by(GODOT)
            .proven_by(manifest.clone())
            .because(EvidenceKind::RebuildableFrom {
                source: "the project's assets".into(),
            })
    };
    let mut units = Vec::new();
    if let Some(dir) = place.dir(".godot") {
        // `editor` in the same folder remembers which scenes were open and how
        // they were folded. That is a person's, and stays.
        let mut caches = present(place, dir, &["imported", "shader_cache", "exported"]);
        if git::real_dir(&place.root.join(dir).join("mono/temp")) {
            caches.push(format!("{dir}/mono/temp"));
        }
        if !caches.is_empty() {
            units.push(finish(
                unit(
                    "godot-import",
                    "Godot import and shader caches",
                    place,
                    caches,
                    "Godot 4",
                    "they are the generated folders inside `.godot`",
                    look,
                )
                .costs(
                    Cleanup::Cache,
                    "Godot imports the project's assets again the next time you open it.",
                ),
            ));
        }
    }
    if let Some(dir) = place.dir(".import") {
        let imported = Place::read(&place.root.join(dir))
            .unwrap_or_default()
            .files()
            .any(|f| f.ends_with(".stex") || f.ends_with(".md5"));
        if imported {
            units.push(finish(
                unit(
                    "godot3-import",
                    "Godot import cache",
                    place,
                    vec![dir.to_string()],
                    "Godot 3",
                    "it holds imported copies of the project's assets",
                    look,
                )
                .costs(
                    Cleanup::Cache,
                    "Godot imports the project's assets again the next time you open it.",
                ),
            ));
        }
    }
    units
}

/// What kind of project this is, for the line under its name.
pub fn kind_of(place: &Place) -> Option<&'static str> {
    if place.is_unity() {
        Some("Unity")
    } else if place.file_ending(&[".uproject"]).is_some() {
        Some("Unreal Engine")
    } else if place.file("project.godot").is_some() {
        Some("Godot")
    } else {
        None
    }
}
