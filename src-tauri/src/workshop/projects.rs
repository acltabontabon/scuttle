//! Projects as a person thinks of them: what each one is, how much room it
//! takes, and how much of that its tools could make again.
//!
//! Everything here is for reading. What can be cleaned up is decided finding
//! by finding, elsewhere; a project is never something that can be moved.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{activity, agent_behind, Checked, Cleanup, Discovery, Ground, Look, Place, Unit, Use};
use crate::platform::Processes;
use crate::scanning::measure;

/// One project as the last scan saw it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// The same for as long as the project stays where it is.
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    /// The repository this is another checkout of.
    pub worktree_of: Option<PathBuf>,
    pub branch: Option<String>,
    /// The coding agent whose habit it is to put a checkout here.
    pub agent: Option<String>,
    /// "Rust", "TypeScript", "Unity": every kind of project in it.
    pub stack: Vec<String>,
    /// Folders in it with a build of their own.
    pub modules: u32,
    pub repository: bool,
    /// The latest sign of somebody working on it.
    pub last_active_unix: Option<i64>,
    /// Worked on within the days Settings gives. `None` when nothing says so.
    pub active: Option<bool>,
    /// What all of it takes up on disk.
    pub size: u64,
    /// What builds and checks wrote into it.
    pub generated: u64,
    /// Installed packages.
    pub dependencies: u64,
    /// False when part of it could not be read, so every figure is a floor.
    pub complete: bool,
    /// An editor had it open, or something was building in it, during the scan.
    pub open_in: Option<String>,
    pub busy_with: Option<String>,
}

/// What a project is called everywhere it is asked for.
pub fn id_of(path: &Path) -> String {
    let digest = blake3::hash(path.as_os_str().as_encoded_bytes());
    digest.to_hex()[..12].to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerKind {
    Build,
    Agent,
    Editor,
}

/// A program working in a project right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Worker {
    pub name: String,
    pub kind: WorkerKind,
}

/// What is running in a project at this moment. Empty when nothing is, and
/// also when the system will not say; `processes.known()` tells which.
pub fn at_work(project: &Path, processes: &Processes) -> Vec<Worker> {
    activity::workers(project, processes)
}

/// Something a tool wrote, found while going through a project.
struct Output {
    paths: Vec<PathBuf>,
    bytes: u64,
    packages: bool,
}

#[derive(Default)]
struct Notes {
    outputs: Vec<Output>,
    complete: bool,
    busy_with: Option<String>,
}

/// Collects what the scan measures anyway, so that knowing the size of a
/// project costs one more look at its own files and nothing else.
#[derive(Default)]
pub struct Survey {
    by_ground: BTreeMap<PathBuf, Notes>,
}

impl Survey {
    pub fn note(&mut self, unit: &Unit, checked: &Checked, ground: &Ground) {
        let notes = self.of(ground);
        notes.complete &= !checked.disk.partial;
        if let Use::By(who) = &checked.usage {
            // Something shared by every project says nothing about this one.
            if !unit.anywhere {
                notes.busy_with.get_or_insert_with(|| who.clone());
            }
        }
        let paths: Vec<PathBuf> = if unit.parts.is_some() {
            checked
                .parts
                .iter()
                .map(|p| unit.base.join(&p.rel))
                .collect()
        } else {
            vec![unit.base.clone()]
        };
        if paths.iter().all(|path| path.starts_with(&ground.root)) {
            notes.outputs.push(Output {
                paths,
                bytes: checked.disk.allocated,
                // Everything else is made again from what is in the project.
                packages: unit.cleanup == Cleanup::Download,
            });
        }
    }

    fn of(&mut self, ground: &Ground) -> &mut Notes {
        self.by_ground
            .entry(ground.root.clone())
            .or_insert_with(|| Notes {
                complete: true,
                ..Default::default()
            })
    }

    /// The project around `ground`, measured. `None` when nothing in it says
    /// that it is one.
    pub fn project(
        &mut self,
        ground: &Arc<Ground>,
        found: &Discovery,
        stack: Vec<String>,
        look: &Look<'_>,
    ) -> Option<Project> {
        let places: Vec<&Place> = found
            .places
            .iter()
            .filter(|(_, g)| Arc::ptr_eq(g, ground))
            .map(|(place, _)| place)
            .collect();
        let repository =
            super::git::real_dir(&ground.root.join(".git")) || ground.root.join(".git").is_file();
        if places.is_empty() && !repository {
            return None;
        }
        let notes = std::mem::replace(
            self.of(ground),
            Notes {
                complete: true,
                ..Default::default()
            },
        );

        let mut without: HashSet<PathBuf> = notes
            .outputs
            .iter()
            .flat_map(|output| output.paths.iter().cloned())
            .collect();
        let whole = Outermost::of(&notes.outputs);
        // A project inside this one is counted as itself.
        without.extend(
            found
                .grounds
                .iter()
                .filter(|g| g.root != ground.root && g.root.starts_with(&ground.root))
                .map(|g| g.root.clone()),
        );
        let rest = measure::measure_the_rest(&ground.root, &without, look.effort, look.cancel);

        let quiet = ground.quiet_days(look.now_unix);
        let tree = ground.worktree.as_ref();
        Some(Project {
            id: id_of(&ground.root),
            name: ground.name(),
            path: ground.root.clone(),
            worktree_of: tree.map(|t| t.main.clone()),
            branch: match tree {
                Some(tree) => tree.branch.clone(),
                None => {
                    super::git::git_dir_of(&ground.root).and_then(|dir| super::git::branch_in(&dir))
                }
            },
            agent: agent_behind(&ground.root, &look.around).map(str::to_string),
            stack,
            modules: places.len() as u32,
            repository,
            last_active_unix: ground.last_active_unix,
            active: quiet.map(|days| days < look.stale_days),
            size: rest
                .allocated
                .saturating_add(whole.generated)
                .saturating_add(whole.packages),
            generated: whole.generated,
            dependencies: whole.packages,
            complete: notes.complete && rest.complete,
            open_in: activity::open_in(&ground.root, look),
            busy_with: notes.busy_with,
        })
    }
}

/// Sums that leave out whatever lies inside something already counted. Two
/// outputs are either apart or one is entirely inside the other.
#[derive(Default)]
struct Outermost {
    generated: u64,
    packages: u64,
}

impl Outermost {
    fn of(outputs: &[Output]) -> Outermost {
        let mut sums = Outermost::default();
        for (index, output) in outputs.iter().enumerate() {
            let covered = outputs.iter().enumerate().any(|(other, outer)| {
                other != index
                    && output.paths.iter().all(|path| {
                        outer.paths.iter().any(|around| {
                            path.starts_with(around) && (path != around || other < index)
                        })
                    })
            });
            if covered {
                continue;
            }
            let sum = if output.packages {
                &mut sums.packages
            } else {
                &mut sums.generated
            };
            *sum = sum.saturating_add(output.bytes);
        }
        sums
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Process;

    fn output(paths: &[&str], bytes: u64, packages: bool) -> Output {
        Output {
            paths: paths.iter().map(PathBuf::from).collect(),
            bytes,
            packages,
        }
    }

    #[test]
    fn what_lies_inside_something_else_is_counted_with_it() {
        let sums = Outermost::of(&[
            output(&["/w/app/target/debug"], 100, false),
            output(
                &["/w/app/target/debug/a", "/w/app/target/debug/b"],
                40,
                false,
            ),
            output(&["/w/app/node_modules"], 7, true),
            // The same folder, recognised twice.
            output(&["/w/app/target/debug"], 100, false),
        ]);
        assert_eq!((sums.generated, sums.packages), (100, 7));
    }

    #[test]
    fn an_id_depends_on_the_place_and_nothing_else() {
        assert_eq!(id_of(Path::new("/w/app")), id_of(Path::new("/w/app")));
        assert_ne!(id_of(Path::new("/w/app")), id_of(Path::new("/w/app2")));
        assert_eq!(id_of(Path::new("/w/app")).len(), 12);
    }

    #[test]
    fn a_shell_is_not_somebody_at_work_and_an_agent_is() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let project = root.join("app");
        std::fs::create_dir_all(&project).unwrap();
        let at = |name: &str, place: &Path| Process {
            cwd: Some(place.to_path_buf()),
            ..Process::named(name)
        };
        let processes = Processes::new(vec![
            at("zsh", &project),
            at("claude", &project),
            at("cargo", &project),
            at("cargo", &root),
            at("rust-analyzer", &project),
        ]);
        let found: Vec<(String, WorkerKind)> = at_work(&project, &processes)
            .into_iter()
            .map(|w| (w.name, w.kind))
            .collect();
        assert_eq!(
            found,
            [
                ("cargo".to_string(), WorkerKind::Build),
                ("Claude Code".to_string(), WorkerKind::Agent),
                ("rust-analyzer".to_string(), WorkerKind::Editor),
            ]
        );
    }
}
