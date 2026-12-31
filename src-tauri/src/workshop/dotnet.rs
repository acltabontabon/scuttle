//! .NET: `obj`, `bin` and test results, reported once per solution.

use std::path::Path;

use super::{git, some_of, Look, Place, Unit};
use crate::evidence::EvidenceKind;
use crate::model::Cleanup;
use crate::safety::paths;

const ID: &str = "dotnet";
const BUILDERS: &[&str] = &["dotnet", "msbuild", "vbcscompiler", "testhost"];
const PROJECTS: [&str; 3] = [".csproj", ".fsproj", ".vbproj"];
const SOLUTIONS: [&str; 2] = [".sln", ".slnx"];

pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    if place.is_unity() {
        // Unity writes solution files too; its `obj` is described there.
        return Vec::new();
    }
    let project = place.file_ending(&PROJECTS).is_some();
    let solution = place.file_ending(&SOLUTIONS).is_some();
    if !(project || solution) || look.has_leader(place, |a| a.file_ending(&SOLUTIONS).is_some()) {
        return Vec::new();
    }
    let mut parts = Vec::new();
    let mut kept = Vec::new();
    let mut markers = Vec::new();
    let mut results = Vec::new();
    for module in look.places_below(&place.root) {
        let Some(rel) = module
            .root
            .strip_prefix(&place.root)
            .ok()
            .and_then(Path::to_str)
            .map(|r| r.replace('\\', "/"))
        else {
            continue;
        };
        let at = |name: &str| {
            if rel.is_empty() {
                name.to_string()
            } else {
                format!("{rel}/{name}")
            }
        };
        if let Some(name) = module.dir("TestResults") {
            let folder = Place::read(&module.root.join(name)).unwrap_or_default();
            let ran = folder.file_ending(&[".trx"]).is_some()
                || folder.dirs().any(|d| {
                    git::real_file(
                        &module
                            .root
                            .join(name)
                            .join(d)
                            .join("coverage.cobertura.xml"),
                    )
                });
            if ran {
                results.push(at(name));
            }
        }
        let (Some(manifest), Some(obj)) = (module.file_ending(&PROJECTS), module.dir("obj")) else {
            continue;
        };
        let assets = module.root.join(obj).join("project.assets.json");
        if !restored_for(&assets, &module.root.join(manifest), look) {
            continue;
        }
        markers.push(assets);
        parts.push(at(obj));
        if let Some(bin) = module.dir("bin") {
            // A program run from its output folder may have written there.
            match strangers_in_bin(&module, bin) {
                None => kept.push(at(bin)),
                Some(strangers) if strangers.is_empty() => parts.push(at(bin)),
                Some(strangers) => {
                    kept.push(format!("{} (holds {})", at(bin), some_of(&strangers)))
                }
            }
        }
    }

    let mut units = Vec::new();
    if !parts.is_empty() {
        let count = markers.len();
        let mut unit = Unit::new(
            ID,
            "output",
            if count == 1 {
                "Build output".to_string()
            } else {
                format!("Build output of {count} projects")
            },
            place.root.clone(),
            look,
        )
        .scattered()
        .only(parts)
        .built_by(BUILDERS)
        .because(EvidenceKind::GeneratedBy {
            tool: ".NET".into(),
            proof: "the restore record inside names this project".into(),
        })
        .because(EvidenceKind::RebuildableFrom {
            source: "the project file".into(),
        })
        .costs(
            Cleanup::Rebuild,
            "The next build restores and compiles everything again. Packages already in NuGet's \
             own cache are not downloaded.",
        );
        unit.proof = markers;
        if !kept.is_empty() {
            unit = unit.because(EvidenceKind::LeftAlone {
                what: some_of(&kept),
            });
        }
        units.push(unit);
    }
    if !results.is_empty() {
        units.push(
            Unit::new(ID, "test-results", "Test results", place.root.clone(), look)
                .scattered()
                .only(results)
                .built_by(BUILDERS)
                .because(EvidenceKind::GeneratedBy {
                    tool: "dotnet test".into(),
                    proof: "they are test logs and coverage files".into(),
                })
                .because(EvidenceKind::RebuildableFrom {
                    source: "the test project".into(),
                })
                .costs(Cleanup::Obsolete, "The next test run writes new ones."),
        );
    }
    units
}

/// NuGet writes which project it restored for. A folder that names another
/// project, or none, is not this project's.
fn restored_for(assets: &Path, manifest: &Path, look: &Look<'_>) -> bool {
    let Some(json) = look.json(assets) else {
        return false;
    };
    json.get("version").is_some()
        && json.get("targets").is_some_and(|t| t.is_object())
        && json
            .pointer("/project/restore/projectPath")
            .and_then(|p| p.as_str())
            .is_some_and(|owner| {
                paths::folded_components(Path::new(owner)) == paths::folded_components(manifest)
            })
}

/// Files in `bin/<configuration>/<framework>` that a build does not write and
/// the project does not have. `None` when the layout is not the usual one.
fn strangers_in_bin(module: &Place, bin: &str) -> Option<Vec<String>> {
    const BUILT: [&str; 22] = [
        "dll",
        "exe",
        "pdb",
        "json",
        "xml",
        "config",
        "so",
        "dylib",
        "a",
        "lib",
        "winmd",
        "pri",
        "resources",
        "manifest",
        "txt",
        "md",
        "js",
        "css",
        "html",
        "ico",
        "png",
        "cache",
    ];
    let base = module.root.join(bin);
    let top = Place::read(&base)?;
    let mut strangers = Vec::new();
    let mut frameworks = 0;
    for configuration in top.dirs() {
        let folder = base.join(configuration);
        let inside = Place::read(&folder)?;
        for framework in inside.dirs() {
            if framework == "publish" {
                strangers.push(format!("{configuration}/publish"));
                continue;
            }
            let output = Place::read(&folder.join(framework))?;
            output.file_ending(&[".deps.json", ".runtimeconfig.json", ".dll"])?;
            frameworks += 1;
            if output.dir("publish").is_some() {
                strangers.push(format!("{configuration}/{framework}/publish"));
            }
            for name in output.files() {
                let ext = name
                    .rsplit_once('.')
                    .map_or(String::new(), |(_, e)| e.to_lowercase());
                let plain_program = ext.is_empty() && output.file(&format!("{name}.dll")).is_some();
                if !(BUILT.contains(&ext.as_str()) || plain_program || module.file(name).is_some())
                {
                    strangers.push(name.to_string());
                }
            }
        }
    }
    (frameworks > 0 && top.files().next().is_none()).then_some(strangers)
}
