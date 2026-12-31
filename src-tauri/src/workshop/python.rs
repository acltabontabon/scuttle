//! Python: bytecode, tool caches, virtual environments and packaging output.

use std::path::{Path, PathBuf};

use super::{git, some_of, Look, Place, Unit};
use crate::evidence::EvidenceKind;
use crate::model::{Category, Cleanup};

const ID: &str = "python";
const BUILDERS: &[&str] = &[
    "python", "pytest", "mypy", "dmypy", "ruff", "uv", "pip", "poetry", "tox", "nox", "uvicorn",
    "gunicorn", "jupyter", "ipython", "celery",
];
const PROJECT: [&str; 6] = [
    "pyproject.toml",
    "setup.py",
    "setup.cfg",
    "requirements.txt",
    "Pipfile",
    "tox.ini",
];
/// Files that say what an environment held, best first.
const LOCKS: [&str; 7] = [
    "uv.lock",
    "poetry.lock",
    "pdm.lock",
    "Pipfile.lock",
    "requirements.txt",
    "environment.yml",
    "pyproject.toml",
];
const ENVIRONMENT_SETTLE_DAYS: u32 = 30;

pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    if place.file("pyvenv.cfg").is_some() {
        return environment(place, "environment".into(), look)
            .into_iter()
            .collect();
    }
    // Discovery does not enter hidden folders, and `.venv` is one.
    let mut units: Vec<Unit> = place
        .dirs()
        .filter(|name| name.starts_with('.'))
        .filter(|name| git::real_file(&place.root.join(name).join("pyvenv.cfg")))
        .filter_map(|name| {
            let inside = Place::read(&place.root.join(name))?;
            environment(&inside, format!("environment:{name}"), look)
        })
        .collect();
    if place.first_file(&PROJECT).is_none() {
        return units;
    }
    units.extend(tool_caches(place, look));
    if !look.has_leader(place, |above| above.first_file(&PROJECT).is_some()) {
        units.extend(bytecode(place, look));
    }
    units.extend(packaging(place, look));
    units
}

fn tool_caches(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let mut parts = Vec::new();
    let mut tools = Vec::new();
    for (name, tool, sign) in [
        (".mypy_cache", "mypy", "CACHEDIR.TAG"),
        (".pytest_cache", "pytest", "CACHEDIR.TAG"),
        (".ruff_cache", "Ruff", "CACHEDIR.TAG"),
        ("htmlcov", "coverage.py", "status.json"),
        (".tox", "tox", "CACHEDIR.TAG"),
        (".nox", "nox", "CACHEDIR.TAG"),
    ] {
        let Some(dir) = place.dir(name) else {
            continue;
        };
        if git::real_file(&place.root.join(dir).join(sign)) {
            parts.push(dir.to_string());
            tools.push(tool.to_string());
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(
        Unit::new(
            ID,
            "tool-caches",
            "Python tool caches",
            place.root.clone(),
            look,
        )
        .scattered()
        .only(parts)
        .category(Category::DevCaches)
        .built_by(BUILDERS)
        .made_of_packages()
        .because(EvidenceKind::GeneratedBy {
            tool: tools.join(", "),
            proof: "each folder carries its tool's cache marker".into(),
        })
        .because(EvidenceKind::RebuildableFrom {
            source: "the source".into(),
        })
        .costs(
            Cleanup::Cache,
            "Each tool checks everything again the next time it runs.",
        ),
    )
}

/// `__pycache__` folders that hold nothing but compiled Python.
fn bytecode(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let (places, compiled) = look.below(&place.root);
    // A package's own `build` folder is offered with that package; its copies
    // of the source leave compiled files behind when they are imported.
    let packaged: Vec<PathBuf> = places
        .iter()
        .filter(|p| p.first_file(&PROJECT).is_some())
        .flat_map(|p| ["build", "dist"].map(|name| p.root.join(name)))
        .collect();
    let parts: Vec<String> = compiled
        .iter()
        .filter(|dir| !packaged.iter().any(|build| dir.starts_with(build)))
        .filter(|dir| {
            Place::read(dir).is_some_and(|inside| {
                let result = inside.dirs().next().is_none()
                    && inside.files().next().is_some()
                    && inside.files().all(|f| f.ends_with(".pyc"));
                result
            })
        })
        .filter_map(|dir| {
            Some(
                dir.strip_prefix(&place.root)
                    .ok()?
                    .to_str()?
                    .replace('\\', "/"),
            )
        })
        .collect();
    if parts.is_empty() {
        return None;
    }
    Some(
        Unit::new(
            ID,
            "bytecode",
            "Compiled Python files",
            place.root.clone(),
            look,
        )
        .scattered()
        .only(parts)
        .category(Category::DevCaches)
        .built_by(BUILDERS)
        .because(EvidenceKind::GeneratedBy {
            tool: "Python".into(),
            proof: "these folders hold nothing but compiled bytecode".into(),
        })
        .because(EvidenceKind::RebuildableFrom {
            source: "the source".into(),
        })
        .costs(
            Cleanup::Cache,
            "Python writes them again as each file is imported.",
        ),
    )
}

/// A virtual environment. `place` is the environment itself.
fn environment(place: &Place, id: String, look: &Look<'_>) -> Option<Unit> {
    let config = look.text(&place.root.join("pyvenv.cfg"))?;
    if !config.lines().any(|l| l.trim_start().starts_with("home")) {
        return None;
    }
    let programs = ["bin/python", "bin/python3", "Scripts/python.exe"]
        .iter()
        .any(|p| std::fs::symlink_metadata(place.root.join(p)).is_ok());
    let packages = ["lib", "lib64", "Lib"]
        .iter()
        .any(|l| place.dir(l).is_some());
    if !programs || !packages {
        return None;
    }
    // People do start their project inside the environment. Then this is not
    // an environment beside a project, it is the project.
    const OWN: [&str; 12] = [
        "bin",
        "include",
        "lib",
        "lib64",
        "scripts",
        "share",
        "etc",
        "man",
        "src",
        "var",
        "doc",
        "conda-meta",
    ];
    let strangers = place
        .dirs()
        .any(|d| !OWN.contains(&d.to_lowercase().as_str()) && !d.starts_with('.'))
        || place.files().any(|f| {
            !matches!(f, "pyvenv.cfg" | ".gitignore" | "CACHEDIR.TAG" | ".lock")
                && !f.starts_with("pip-selfcheck")
        });
    if strangers || place.dir("src").is_some() {
        return None;
    }

    let mut unit = Unit::new(ID, id, "Python environment", place.root.clone(), look)
        .category(Category::DevCaches)
        .built_by(BUILDERS)
        .made_of_packages()
        .proven_by(place.root.join("pyvenv.cfg"))
        .because(EvidenceKind::GeneratedBy {
            tool: "Python".into(),
            proof: "its environment record is inside".into(),
        })
        .because(EvidenceKind::NeedsDownload {
            what: "every package".into(),
        })
        .costs(
            Cleanup::Download,
            "Create the environment again and reinstall its packages before running this project.",
        )
        .needed_until_quiet_for(look.stale_days.max(ENVIRONMENT_SETTLE_DAYS));
    let owner = place.root.parent().and_then(Place::read)?;
    match owner.first_file(&LOCKS) {
        Some(file) => {
            unit = unit
                .proven_by(owner.root.join(file))
                .because(EvidenceKind::RebuildableFrom {
                    source: file.to_string(),
                });
            if file == "pyproject.toml" {
                unit = unit.because(EvidenceKind::MayNotDownload {
                    why: "there is no lockfile, so the versions may differ".into(),
                });
            }
        }
        None => {
            unit = unit.because(EvidenceKind::MayNotDownload {
                why: "nothing beside it says which packages it held".into(),
            });
        }
    }
    Some(unit)
}

fn packaging(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut units = Vec::new();
    if place.first_file(&["setup.py", "pyproject.toml"]).is_none() {
        return units;
    }
    if let Some(dir) = place.dir("build") {
        let base = place.root.join(dir);
        let inside = Place::read(&base).unwrap_or_default();
        let ours = |n: &str| {
            n == "lib"
                || n.starts_with("lib.")
                || n.starts_with("bdist.")
                || n.starts_with("temp.")
                || n.starts_with("scripts-")
        };
        let known: Vec<String> = inside
            .dirs()
            .filter(|n| ours(n))
            .map(str::to_string)
            .collect();
        if known
            .iter()
            .any(|n| n.starts_with("bdist.") || n.starts_with("lib"))
        {
            let left: Vec<String> = inside
                .dirs()
                .chain(inside.files())
                .filter(|n| !ours(n))
                .map(str::to_string)
                .collect();
            let mut unit = Unit::new(ID, "build", "Python packaging files", base, look)
                .built_by(BUILDERS)
                .because(EvidenceKind::GeneratedBy {
                    tool: "setuptools".into(),
                    proof: "it holds a package laid out for building".into(),
                })
                .because(EvidenceKind::RebuildableFrom {
                    source: "the project's build settings".into(),
                })
                .costs(Cleanup::Rebuild, "The next package build makes them again.");
            if !left.is_empty() {
                unit = unit.only(known).because(EvidenceKind::LeftAlone {
                    what: some_of(&left),
                });
            }
            units.push(unit);
        }
    }
    if let Some(unit) = place
        .dir("dist")
        .and_then(|d| finished(&place.root.join(d), look))
    {
        units.push(unit);
    }
    units
}

fn finished(base: &Path, look: &Look<'_>) -> Option<Unit> {
    let packages: Vec<String> = Place::read(base)?
        .files()
        .filter(|f| f.ends_with(".whl") || f.ends_with(".tar.gz"))
        .map(str::to_string)
        .collect();
    if packages.is_empty() {
        return None;
    }
    Some(
        Unit::new(
            ID,
            "dist",
            "Finished Python packages",
            base.to_path_buf(),
            look,
        )
        .built_by(BUILDERS)
        .because(EvidenceKind::GeneratedBy {
            tool: "the package build".into(),
            proof: "these are wheels and source archives".into(),
        })
        .because(EvidenceKind::FinishedOutput {
            what: some_of(&packages),
        })
        .only(packages)
        .costs(
            Cleanup::Rebuild,
            "The same version may not build again once the code has moved on.",
        ),
    )
}
