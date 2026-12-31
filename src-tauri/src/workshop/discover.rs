//! Finding the projects.
//!
//! One pass over the names in each workspace, noticing manifests and
//! repositories. It never opens a file, never enters what a build tool made —
//! that is measured separately, once — and never runs anything it finds.
//!
//! A **place** is a folder with something a build system reads in it. A
//! **ground** is what a person would call the project: the repository, or the
//! topmost place when there is no repository. A monorepo is one ground with
//! many places.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use super::git::{self, Worktree};
use crate::error::{Hiccup, HiccupKind};
use crate::safety::{paths, ProtectedPaths};
use crate::scanning::measure::{is_bystander, pool, Cancel, Effort};

const MAX_DEPTH: usize = 14;
const MAX_ENTRIES: u64 = 5_000_000;
const MAX_NAMES: usize = 4096;

/// Files that make a folder a place.
const MANIFESTS: [&str; 35] = [
    "cargo.toml",
    "package.json",
    "deno.json",
    "deno.jsonc",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    "pyproject.toml",
    "setup.py",
    "setup.cfg",
    "requirements.txt",
    "pipfile",
    "tox.ini",
    "pytest.ini",
    "pyvenv.cfg",
    ".venv",
    "cmakelists.txt",
    "cmakecache.txt",
    "build.ninja",
    "meson.build",
    "package.swift",
    "podfile",
    "composer.json",
    "gemfile",
    "go.mod",
    "global.json",
    "directory.build.props",
    "project.godot",
    "pubspec.yaml",
    "cachedir.tag",
    "makefile",
    "nuget.config",
    "conanfile.txt",
];
const MANIFEST_ENDINGS: [&str; 10] = [
    ".csproj",
    ".fsproj",
    ".vbproj",
    ".vcxproj",
    ".sln",
    ".slnx",
    ".uproject",
    ".xcodeproj",
    ".xcworkspace",
    ".blend",
];

/// Folders made by a tool, given what is beside them. Not entered while
/// looking for projects, and not counted as somebody working on the source.
const OUTPUTS: [(&str, &[&str]); 22] = [
    ("target", &["cargo.toml", "pom.xml", "build.sbt"]),
    (
        "build",
        &[
            "build.gradle",
            "build.gradle.kts",
            "package.json",
            "cmakelists.txt",
            "setup.py",
            "pyproject.toml",
            "pubspec.yaml",
            "podfile",
        ],
    ),
    (
        "out",
        &[
            "package.json",
            "build.gradle",
            "build.gradle.kts",
            "cmakelists.txt",
            "cmakesettings.json",
        ],
    ),
    ("dist", &["package.json", "pyproject.toml", "setup.py"]),
    ("coverage", &["package.json"]),
    ("test-results", &["package.json"]),
    ("playwright-report", &["package.json"]),
    ("blob-report", &["package.json"]),
    (
        "htmlcov",
        &["pyproject.toml", "setup.py", "setup.cfg", "tox.ini"],
    ),
    ("storybook-static", &["package.json"]),
    ("bin", &[".csproj", ".fsproj", ".vbproj"]),
    ("obj", &[".csproj", ".fsproj", ".vbproj"]),
    ("testresults", &[".csproj", ".fsproj", ".sln", ".slnx"]),
    ("x64", &[".vcxproj", ".sln"]),
    ("debug", &[".vcxproj"]),
    ("release", &[".vcxproj"]),
    ("pods", &["podfile"]),
    ("vendor", &["composer.json", "gemfile", "go.mod"]),
    ("binaries", &[".uproject"]),
    ("intermediate", &[".uproject"]),
    ("deriveddatacache", &[".uproject"]),
    ("saved", &[".uproject"]),
];
const UNITY_OUTPUTS: [&str; 6] = [
    "library",
    "temp",
    "obj",
    "logs",
    "usersettings",
    "memorycaptures",
];
const NEVER_ENTERED: [&str; 4] = [
    "node_modules",
    "__pycache__",
    "bower_components",
    "__macosx",
];

/// Is `name` something a tool made, going by its neighbours? Everything here is
/// lowercase.
fn is_output(name: &str, neighbours: &HashSet<String>, unity: bool) -> bool {
    if NEVER_ENTERED.contains(&name) || name.starts_with("cmake-build-") {
        return true;
    }
    if unity && UNITY_OUTPUTS.contains(&name) {
        return true;
    }
    OUTPUTS.iter().any(|(output, beside)| {
        *output == name
            && beside.iter().any(|b| {
                if b.starts_with('.') {
                    neighbours.iter().any(|n| n.ends_with(b))
                } else {
                    neighbours.contains(*b)
                }
            })
    })
}

/// The same question about one folder on its own, for walks that come across
/// it. Costs a look at its neighbours only when its name is one tools use.
pub fn is_made_by_a_tool(folder: &Path) -> bool {
    let name = paths::file_name_lower(folder);
    let known = NEVER_ENTERED.contains(&name.as_str())
        || name.starts_with("cmake-build-")
        || UNITY_OUTPUTS.contains(&name.as_str())
        || OUTPUTS.iter().any(|(output, _)| *output == name);
    if !known {
        return false;
    }
    let Some(parent) = folder.parent().and_then(Place::read) else {
        return false;
    };
    let neighbours: HashSet<String> = parent
        .files()
        .chain(parent.dirs())
        .map(str::to_lowercase)
        .collect();
    is_output(&name, &neighbours, parent.is_unity())
}

/// A folder with something a build system reads in it.
#[derive(Debug, Clone, Default)]
pub struct Place {
    pub root: PathBuf,
    files: Vec<String>,
    dirs: Vec<String>,
}

impl Place {
    /// Look at one folder again.
    pub fn read(root: &Path) -> Option<Place> {
        if !git::real_dir(root) {
            return None;
        }
        let mut place = Place {
            root: root.to_path_buf(),
            ..Default::default()
        };
        for entry in std::fs::read_dir(root).ok()?.take(MAX_NAMES * 4).flatten() {
            let (Ok(name), Ok(kind)) = (entry.file_name().into_string(), entry.file_type()) else {
                continue;
            };
            place.add(name, kind.is_dir(), kind.is_file());
        }
        place.settle();
        Some(place)
    }

    fn add(&mut self, name: String, is_dir: bool, is_file: bool) {
        if is_dir && self.dirs.len() < MAX_NAMES {
            self.dirs.push(name);
        } else if is_file && self.files.len() < MAX_NAMES && !is_bystander(&name.to_lowercase()) {
            self.files.push(name);
        }
    }

    fn settle(&mut self) {
        self.files.sort_unstable();
        self.dirs.sort_unstable();
    }

    /// The file by this name, as spelled on disk. Names are compared without
    /// case, because two of the three filesystems this runs on do.
    pub fn file(&self, name: &str) -> Option<&str> {
        find(&self.files, name)
    }

    pub fn dir(&self, name: &str) -> Option<&str> {
        find(&self.dirs, name)
    }

    pub fn first_file(&self, names: &[&str]) -> Option<&str> {
        names.iter().find_map(|name| self.file(name))
    }

    pub fn file_ending(&self, endings: &[&str]) -> Option<&str> {
        ending(&self.files, endings)
    }

    pub fn dir_ending(&self, endings: &[&str]) -> Option<&str> {
        ending(&self.dirs, endings)
    }

    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(String::as_str)
    }

    pub fn dirs(&self) -> impl Iterator<Item = &str> {
        self.dirs.iter().map(String::as_str)
    }

    /// Unity projects are recognised by their shape: they have no manifest.
    pub fn is_unity(&self) -> bool {
        self.dir("Assets").is_some() && self.dir("ProjectSettings").is_some()
    }

    /// Something is developed here: a manifest, or a repository.
    pub fn is_project(&self) -> bool {
        self.is_place() || self.dir(".git").is_some() || self.file(".git").is_some()
    }

    fn is_place(&self) -> bool {
        self.is_unity()
            || self
                .files
                .iter()
                .chain(&self.dirs)
                .any(|name| is_manifest(&name.to_lowercase()))
    }
}

fn find<'a>(names: &'a [String], wanted: &str) -> Option<&'a str> {
    names
        .iter()
        .find(|n| n.eq_ignore_ascii_case(wanted))
        .map(String::as_str)
}

fn ending<'a>(names: &'a [String], endings: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find(|name| {
            let lower = name.to_lowercase();
            endings.iter().any(|e| lower.ends_with(e))
        })
        .map(String::as_str)
}

fn is_manifest(lower: &str) -> bool {
    MANIFESTS.contains(&lower) || MANIFEST_ENDINGS.iter().any(|e| lower.ends_with(e))
}

/// What a person would call the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ground {
    pub root: PathBuf,
    pub worktree: Option<Worktree>,
    /// The latest sign of somebody working on it: a source file saved, or
    /// something recorded in Git.
    pub last_active_unix: Option<i64>,
}

impl Ground {
    pub fn name(&self) -> String {
        self.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.root.display().to_string())
    }

    /// Whole days since anybody worked on it.
    pub fn quiet_days(&self, now_unix: i64) -> Option<u32> {
        self.last_active_unix
            .map(|t| ((now_unix - t).max(0) / crate::clock::DAY) as u32)
    }
}

#[derive(Debug, Default)]
pub struct Discovery {
    pub places: Vec<(Place, Arc<Ground>)>,
    pub grounds: Vec<Arc<Ground>>,
    /// Worktrees found through their repository rather than by looking, and
    /// outside every workspace that was looked in.
    pub outlying: Vec<PathBuf>,
    /// `__pycache__` folders passed on the way.
    pub compiled: Vec<PathBuf>,
    pub complete: bool,
    /// Names looked at.
    pub entries: u64,
    pub trouble: Vec<Hiccup>,
}

struct Spot {
    root: PathBuf,
    repository: bool,
    newest: AtomicI64,
}

struct Search<'a> {
    protected: &'a ProtectedPaths,
    cancel: Cancel<'a>,
    stopped: AtomicBool,
    entries: AtomicU64,
    places: Mutex<Vec<(Place, Arc<Spot>)>>,
    spots: Mutex<Vec<Arc<Spot>>>,
    seen: Mutex<HashSet<PathBuf>>,
    compiled: Mutex<Vec<PathBuf>>,
    trouble: Mutex<Vec<Hiccup>>,
}

/// Look for projects below `roots`.
pub fn discover(
    roots: &[PathBuf],
    protected: &ProtectedPaths,
    effort: Effort,
    cancel: Cancel<'_>,
) -> Discovery {
    let search = Search {
        protected,
        cancel,
        stopped: AtomicBool::new(false),
        entries: AtomicU64::new(0),
        places: Mutex::default(),
        spots: Mutex::default(),
        seen: Mutex::default(),
        compiled: Mutex::default(),
        trouble: Mutex::default(),
    };
    let mut roots = crate::scanning::roots::deduplicate(roots.to_vec());
    let mut outlying = Vec::new();
    let mut asked: HashSet<PathBuf> = HashSet::new();
    // A repository knows where its other checkouts are. Agents keep them in
    // hidden folders and under the home folder, where a search would not look.
    while !roots.is_empty() {
        pool(effort).scope(|scope| {
            for root in &roots {
                if git::real_dir(root) {
                    search.enter(scope, root.clone(), None, 0);
                }
            }
        });
        let repositories: Vec<PathBuf> = search
            .spots
            .lock()
            .map(|spots| {
                spots
                    .iter()
                    .filter(|s| s.repository)
                    .map(|s| s.root.clone())
                    .collect()
            })
            .unwrap_or_default();
        roots.clear();
        for repository in repositories {
            if !asked.insert(repository.clone()) || search.should_stop() {
                continue;
            }
            for tree in git::worktrees_of(&repository) {
                let known = search
                    .seen
                    .lock()
                    .is_ok_and(|seen| seen.contains(&tree.root));
                if known || protected.is_protected(&tree.root) || !git::real_dir(&tree.root) {
                    continue;
                }
                outlying.push(tree.root.clone());
                roots.push(tree.root);
            }
        }
    }

    let stopped = search.stopped.load(Ordering::Relaxed);
    let grounds: Vec<(Arc<Spot>, Arc<Ground>)> = search
        .spots
        .into_inner()
        .unwrap_or_default()
        .into_iter()
        .map(|spot| {
            let newest = Some(spot.newest.load(Ordering::Relaxed)).filter(|t| *t > 0);
            let recorded = spot
                .repository
                .then(|| git::last_activity(&spot.root))
                .flatten();
            let ground = Arc::new(Ground {
                worktree: spot
                    .repository
                    .then(|| git::worktree_at(&spot.root))
                    .flatten(),
                last_active_unix: newest.max(recorded),
                root: spot.root.clone(),
            });
            (spot, ground)
        })
        .collect();
    let mut places: Vec<(Place, Arc<Ground>)> = search
        .places
        .into_inner()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(place, spot)| {
            let ground = grounds.iter().find(|(s, _)| Arc::ptr_eq(s, &spot))?;
            Some((place, ground.1.clone()))
        })
        .collect();
    places.sort_by(|a, b| a.0.root.cmp(&b.0.root));
    let mut grounds: Vec<Arc<Ground>> = grounds.into_iter().map(|(_, g)| g).collect();
    grounds.sort_by(|a, b| a.root.cmp(&b.root));
    let mut compiled = search.compiled.into_inner().unwrap_or_default();
    compiled.sort_unstable();
    Discovery {
        compiled,
        places,
        grounds,
        outlying,
        complete: !stopped,
        entries: search.entries.load(Ordering::Relaxed),
        trouble: search.trouble.into_inner().unwrap_or_default(),
    }
}

impl<'a> Search<'a> {
    fn should_stop(&self) -> bool {
        if self.stopped.load(Ordering::Relaxed) {
            return true;
        }
        let stop = (self.cancel)() || self.entries.load(Ordering::Relaxed) >= MAX_ENTRIES;
        if stop {
            self.stopped.store(true, Ordering::Relaxed);
        }
        stop
    }

    fn note(&self, kind: HiccupKind, path: &Path) {
        if let Ok(mut trouble) = self.trouble.lock() {
            trouble.push(Hiccup::new(kind, path));
        }
    }

    /// CMake and Meson builds say which source they belong to, so each is a
    /// place of its own. Presets put them a level or two down: `build/debug`,
    /// `out/build/x64-Debug`.
    fn note_configured(&self, dir: &Path, spot: Option<&Arc<Spot>>, depth: usize) {
        let Some(place) = Place::read(dir) else {
            return;
        };
        if place.file("CMakeCache.txt").is_some() || place.dir("meson-info").is_some() {
            if let (Some(spot), Ok(mut places)) = (spot, self.places.lock()) {
                places.push((place, spot.clone()));
            }
        } else if depth < 2 {
            for name in place.dirs().take(32) {
                self.note_configured(&dir.join(name), spot, depth + 1);
            }
        }
    }

    fn enter<'s>(
        &'s self,
        scope: &rayon::Scope<'s>,
        path: PathBuf,
        spot: Option<Arc<Spot>>,
        depth: usize,
    ) {
        scope.spawn(move |scope| self.visit(scope, path, spot, depth));
    }

    fn visit<'s>(
        &'s self,
        scope: &rayon::Scope<'s>,
        path: PathBuf,
        spot: Option<Arc<Spot>>,
        depth: usize,
    ) {
        if self.should_stop() || !self.seen.lock().is_ok_and(|mut s| s.insert(path.clone())) {
            return;
        }
        let entries = match std::fs::read_dir(&path) {
            Ok(entries) => entries,
            Err(error) => {
                self.note(
                    match error.kind() {
                        std::io::ErrorKind::PermissionDenied => HiccupKind::PermissionDenied,
                        std::io::ErrorKind::NotFound => HiccupKind::Vanished,
                        _ => HiccupKind::Unreadable,
                    },
                    &path,
                );
                return;
            }
        };

        let mut place = Place {
            root: path.clone(),
            ..Default::default()
        };
        let mut folders: Vec<OsString> = Vec::new();
        let mut neighbours: HashSet<String> = HashSet::new();
        let mut newest = 0i64;
        let mut repository = false;
        let mut count = 0u64;
        for entry in entries.flatten() {
            count += 1;
            if count.is_multiple_of(1024) && self.should_stop() {
                return;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name();
            let lower = name.to_string_lossy().to_lowercase();
            if lower == ".git" {
                repository = !kind.is_symlink();
                continue;
            }
            if kind.is_file() {
                // Somebody saving a file is what "being worked on" means. The
                // system's own droppings are not that.
                if !is_bystander(&lower) {
                    if let Some(at) = entry
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(crate::clock::unix_seconds)
                    {
                        newest = newest.max(at);
                    }
                }
            } else if kind.is_dir() {
                folders.push(name.clone());
            }
            if neighbours.len() < MAX_NAMES {
                neighbours.insert(lower);
            }
            if let Ok(name) = name.into_string() {
                place.add(name, kind.is_dir(), kind.is_file());
            }
        }
        self.entries.fetch_add(count, Ordering::Relaxed);
        place.settle();

        let is_place = place.is_place();
        let spot = if repository || (is_place && spot.is_none()) {
            let fresh = Arc::new(Spot {
                root: path.clone(),
                repository,
                newest: AtomicI64::new(0),
            });
            if let Ok(mut spots) = self.spots.lock() {
                spots.push(fresh.clone());
            }
            Some(fresh)
        } else {
            spot
        };
        // A folder a tool has labelled as its own holds no projects, and what
        // is written there is not somebody working.
        let cache = [
            "cachedir.tag",
            "pyvenv.cfg",
            "cmakecache.txt",
            "build.ninja",
        ]
        .iter()
        .any(|marker| neighbours.contains(*marker));
        if let (Some(spot), false) = (&spot, cache) {
            spot.newest.fetch_max(newest, Ordering::Relaxed);
        }
        let unity = place.is_unity();
        if let (true, Some(spot)) = (is_place, &spot) {
            if let Ok(mut places) = self.places.lock() {
                places.push((place, spot.clone()));
            }
        }
        if cache || depth >= MAX_DEPTH {
            return;
        }

        for name in folders {
            let lower = name.to_string_lossy().to_lowercase();
            let child = path.join(&name);
            if lower == "__pycache__" {
                if let Ok(mut compiled) = self.compiled.lock() {
                    compiled.push(child);
                }
                continue;
            }
            if lower.starts_with('.') {
                continue;
            }
            if is_output(&lower, &neighbours, unity) {
                if neighbours.contains("cmakelists.txt") || neighbours.contains("meson.build") {
                    self.note_configured(&child, spot.as_ref(), 0);
                }
                continue;
            }
            if paths::is_opaque_bundle(&child) || self.protected.is_protected(&child) {
                continue;
            }
            self.enter(scope, child, spot.clone(), depth + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(root: &Path, rel: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }

    fn look(roots: &[PathBuf]) -> Discovery {
        let mut protected = ProtectedPaths::for_home("/nobody-lives-here");
        for root in roots {
            // Tests live in the temporary folder, and Git resolves that.
            protected.approve(root.parent().unwrap());
        }
        discover(roots, &protected, Effort::Foreground, &|| false)
    }

    fn names(found: &Discovery, root: &Path) -> Vec<String> {
        found
            .places
            .iter()
            .map(|(p, _)| {
                p.root
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect()
    }

    #[test]
    fn a_monorepo_is_one_project_with_several_places() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("shop/.git")).unwrap();
        write(root, "shop/package.json");
        write(root, "shop/apps/web/package.json");
        write(root, "shop/services/api/Cargo.toml");
        write(root, "shop/node_modules/left-pad/package.json");
        write(root, "loose/tool/pyproject.toml");
        let found = look(&[root.to_path_buf()]);
        assert_eq!(
            names(&found, root),
            ["loose/tool", "shop", "shop/apps/web", "shop/services/api"]
        );
        let grounds: Vec<String> = found.grounds.iter().map(|g| g.name()).collect();
        assert_eq!(grounds, ["tool", "shop"]);
        assert!(found.complete);
    }

    #[test]
    fn output_is_not_entered_but_a_folder_that_only_shares_its_name_is() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, "app/Cargo.toml");
        write(root, "app/target/package/copy/Cargo.toml");
        // No manifest beside this one: it is just a folder called "target".
        write(root, "plans/target/thing/Cargo.toml");
        assert_eq!(
            names(&look(&[root.to_path_buf()]), root),
            ["app", "plans/target/thing"]
        );
    }

    #[test]
    fn building_does_not_look_like_working() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, "app/Cargo.toml");
        write(root, "app/src/main.rs");
        write(root, "app/target/debug/app");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(40 * 86_400);
        for rel in ["app/Cargo.toml", "app/src/main.rs"] {
            fs::File::options()
                .write(true)
                .open(root.join(rel))
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        let found = look(&[root.to_path_buf()]);
        assert_eq!(
            found.grounds[0].quiet_days(crate::clock::now_unix()),
            Some(40)
        );
    }

    #[test]
    fn a_worktree_outside_every_workspace_is_found_through_its_repository() {
        let tmp = tempfile::tempdir().unwrap();
        // Git records resolved paths.
        let root = paths::resolved(tmp.path()).unwrap();
        let tree = root.join("hidden/.agent/worktrees/fix");
        write(&root, "work/app/Cargo.toml");
        fs::create_dir_all(root.join("work/app/.git/worktrees/fix")).unwrap();
        fs::write(
            root.join("work/app/.git/worktrees/fix/gitdir"),
            format!("{}\n", tree.join(".git").display()),
        )
        .unwrap();
        fs::write(
            root.join("work/app/.git/worktrees/fix/HEAD"),
            "ref: refs/heads/fix-audio\n",
        )
        .unwrap();
        fs::create_dir_all(&tree).unwrap();
        fs::write(tree.join("Cargo.toml"), b"x").unwrap();
        fs::write(
            tree.join(".git"),
            format!(
                "gitdir: {}\n",
                root.join("work/app/.git/worktrees/fix").display()
            ),
        )
        .unwrap();

        let found = look(&[root.join("work")]);
        assert_eq!(found.outlying, std::slice::from_ref(&tree));
        let ground = found.grounds.iter().find(|g| g.root == tree).unwrap();
        let linked = ground.worktree.as_ref().unwrap();
        assert_eq!(linked.branch.as_deref(), Some("fix-audio"));
        assert_eq!(linked.main, root.join("work/app"));

        // A record that nothing points back at is not followed.
        fs::write(tree.join(".git"), "gitdir: /somewhere/else\n").unwrap();
        assert!(look(&[root.join("work")]).outlying.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_never_entered() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, "elsewhere/app/Cargo.toml");
        fs::create_dir_all(root.join("work")).unwrap();
        std::os::unix::fs::symlink(root.join("elsewhere"), root.join("work/link")).unwrap();
        assert!(look(&[root.join("work")]).places.is_empty());
    }
}
