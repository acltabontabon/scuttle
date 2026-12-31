//! Projects: what compilers, bundlers, package managers and engines left in
//! them, and which of it is no longer part of the work.
//!
//! All of the understanding lives in [`crate::workshop`]; this walks through
//! what it found and hands each piece on.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::model::{Category, Origin, OriginKind};
use crate::safety::paths;
use crate::scanning::measure::Effort;
use crate::scanning::{CandidateSink, Detector, ScanContext};
use crate::workshop::{self, Checked, Discovery, Ground, Look, Place, Survey, Unit};

pub struct WorkshopDetector {
    effort: Effort,
}

impl WorkshopDetector {
    pub fn new() -> Self {
        Self {
            effort: Effort::Foreground,
        }
    }

    /// The same work on one quiet thread, for checks nobody is waiting for.
    pub fn unhurried() -> Self {
        Self {
            effort: Effort::Background,
        }
    }
}

impl Default for WorkshopDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl Detector for WorkshopDetector {
    fn id(&self) -> &'static str {
        workshop::DETECTOR
    }

    fn category(&self) -> Category {
        Category::DeveloperDebris
    }

    fn rummaging_note(&self) -> &'static str {
        "Checking which build output is still in use"
    }

    fn enabled(&self, ctx: &ScanContext) -> bool {
        ctx.options.include_developer_debris
    }

    fn probe(&mut self, ctx: &ScanContext, sink: &mut dyn CandidateSink) {
        let cancel = || ctx.cancelled();
        let mut roots: Vec<PathBuf> = ctx
            .options
            .developer_roots
            .iter()
            .chain(&ctx.options.roots)
            .filter(|root| !ctx.is_application_managed(root))
            .cloned()
            .collect();
        for checkouts in workshop::checkouts_of_agents(&ctx.around) {
            let inside = ctx.root_of(&checkouts).is_some();
            if (inside || ctx.options.everywhere) && !ctx.is_behind_a_link(&checkouts) {
                if !inside {
                    ctx.note_outlying(std::slice::from_ref(&checkouts));
                }
                roots.push(checkouts);
            }
        }
        ctx.looking_at("your projects");
        let mut found = workshop::discover(&roots, &ctx.protected, self.effort, &cancel);
        ctx.measurements
            .seen
            .files
            .fetch_add(found.entries, Ordering::Relaxed);
        ctx.note_trouble(&found.trouble);
        ctx.note_outlying(&found.outlying);
        if !found.complete && !ctx.cancelled() {
            ctx.note_incomplete(
                "There are more project folders than Scuttle looks through at once",
            );
        }

        let look = look_around(ctx, self.effort, &cancel);
        for place in build_folders_elsewhere(ctx, &mut found, &look) {
            ctx.note_build_folder(&place);
        }
        let found = Rc::new(found);
        let look = look.knows(Rc::clone(&found));
        let stacks = stacks_of(&found.places, &look);
        let kinds = in_words(&stacks);
        let mut survey = Survey::default();
        ctx.note_projects_found(found.grounds.len() as u64);

        for (place, ground) in &found.places {
            if ctx.cancelled() {
                return;
            }
            // Something the person has set aside is not worth measuring.
            if ctx.ignores.sets_aside(&ground.root) {
                continue;
            }
            ctx.looking_at(ground.name());
            for unit in workshop::recognise(place, &look) {
                let origin = origin_for(&unit, place, ground, &found.grounds, &kinds, &look);
                let Some(checked) = workshop::check(&unit, place, ground, &look) else {
                    continue;
                };
                survey.note(&unit, &checked, ground);
                hand_on(unit, checked, place, ground, origin, &look, sink);
            }
        }
        for ground in &found.grounds {
            if ctx.cancelled() {
                return;
            }
            if ctx.ignores.sets_aside(&ground.root) {
                continue;
            }
            ctx.looking_at(ground.name());
            let stack = stacks.get(&ground.root).cloned().unwrap_or_default();
            let stack = stack.into_iter().map(str::to_string).collect();
            if let Some(project) = survey.project(ground, &found, stack, &look) {
                ctx.note_project(project);
            }
        }
        for ground in &found.grounds {
            if ctx.cancelled() {
                return;
            }
            if !ctx.ignores.sets_aside(&ground.root) {
                if let Some(finding) = workshop::worktrees::finding(ground, &look) {
                    sink.emit(finding);
                }
            }
        }
        self.xcode(ctx, &found.grounds, &kinds, &look, sink);
    }
}

pub(super) fn look_around<'a>(
    ctx: &'a ScanContext,
    effort: Effort,
    cancel: crate::scanning::measure::Cancel<'a>,
) -> Look<'a> {
    let mut look = Look::new(
        &ctx.protected,
        &ctx.processes,
        &ctx.measurements,
        ctx.now_unix,
        ctx.options.developer_stale_days,
        effort,
        cancel,
    );
    look.worth_mentioning = ctx.options.worth_mentioning;
    look.around = ctx.around.clone();
    look
}

/// Folders outside everything that was looked through, which the projects
/// inside it are set up to build into. Each becomes a place of its own.
fn build_folders_elsewhere(
    ctx: &ScanContext,
    found: &mut Discovery,
    look: &Look<'_>,
) -> Vec<PathBuf> {
    let mut elsewhere: Vec<(PathBuf, Arc<Ground>)> = Vec::new();
    let mut consider = |config: &Path, ground: &Arc<Ground>| {
        let Some(folder) = workshop::configured_target(config, look) else {
            return;
        };
        let known = found.places.iter().any(|(p, _)| p.root == folder)
            || elsewhere.iter().any(|(p, _)| *p == folder)
            || ctx.protected.is_protected(&folder);
        if !known {
            elsewhere.push((folder, Arc::clone(ground)));
        }
    };
    let mut rust: Option<&Arc<Ground>> = None;
    for (place, ground) in &found.places {
        if place.file("Cargo.toml").is_some() {
            rust.get_or_insert(ground);
            if place.dir(".cargo").is_some() {
                consider(&place.root, ground);
            }
        }
    }
    // One folder for every project on this computer.
    if let Some(ground) = rust {
        consider(&ctx.platform.home_dir(), ground);
    }

    let mut added = Vec::new();
    for (folder, _) in elsewhere {
        let Some(place) = Place::read(&folder) else {
            continue;
        };
        let outside = ctx.root_of(&folder).is_none();
        let ground = Arc::new(Ground {
            root: folder.clone(),
            worktree: None,
            last_active_unix: None,
        });
        found.places.push((place, ground));
        if outside {
            added.push(folder);
        }
    }
    found.places.sort_by(|a, b| a.0.root.cmp(&b.0.root));
    added
}

type Kinds = BTreeMap<PathBuf, String>;

impl WorkshopDetector {
    /// Xcode keeps every project's build in one shared folder, each with a
    /// record of the project it belongs to.
    fn xcode(
        &self,
        ctx: &ScanContext,
        grounds: &[Arc<Ground>],
        kinds: &Kinds,
        look: &Look<'_>,
        sink: &mut dyn CandidateSink,
    ) {
        let shared = ctx
            .platform
            .home_dir()
            .join("Library/Developer/Xcode/DerivedData");
        let inside = ctx.root_of(&shared).is_some();
        if !inside && !ctx.options.everywhere {
            return;
        }
        let Some(folders) = Place::read(&shared) else {
            return;
        };
        if !inside {
            ctx.note_outlying(std::slice::from_ref(&shared));
        }
        for name in folders.dirs() {
            if ctx.cancelled() {
                return;
            }
            let folder = shared.join(name);
            let Some((unit, project)) = workshop::derived_data(&folder, look) else {
                continue;
            };
            let Some(place) = Place::read(&folder) else {
                continue;
            };
            let known = project
                .as_ref()
                .and_then(|p| nearest(grounds, p))
                .map(|g| workshop::origin_of(g, kinds.get(&g.root).map_or("", |k| k), look));
            // `Scuttle-hgzkqvwxyz`: the project's name, then a hash.
            let title = name.rsplit_once('-').map_or(name, |(title, _)| title);
            let origin = known.unwrap_or_else(|| Origin {
                kind: OriginKind::Project,
                name: title.to_string(),
                path: project.clone(),
                detail: Some("Xcode project".into()),
                active: None,
                last_active_unix: None,
            });
            let ground = Ground {
                root: folder.clone(),
                worktree: None,
                last_active_unix: origin.last_active_unix,
            };
            emit(unit, &place, &ground, origin, look, sink);
        }
    }
}

/// Check one piece and hand it on, if there is enough of it to mention.
pub(super) fn emit(
    unit: Unit,
    place: &Place,
    ground: &Ground,
    origin: Origin,
    look: &Look<'_>,
    sink: &mut dyn CandidateSink,
) -> bool {
    match workshop::check(&unit, place, ground, look) {
        Some(checked) => hand_on(unit, checked, place, ground, origin, look, sink),
        None => false,
    }
}

fn hand_on(
    unit: Unit,
    checked: Checked,
    place: &Place,
    ground: &Ground,
    origin: Origin,
    look: &Look<'_>,
    sink: &mut dyn CandidateSink,
) -> bool {
    let Some(finding) = workshop::finding(unit, checked, place, ground, origin, look) else {
        return false;
    };
    sink.emit(finding);
    true
}

fn nearest<'g>(grounds: &'g [Arc<Ground>], path: &Path) -> Option<&'g Arc<Ground>> {
    grounds
        .iter()
        .filter(|g| paths::is_within(path, &g.root))
        .max_by_key(|g| g.root.components().count())
}

/// Whose is it? Usually the project it sits in. A folder that several projects
/// build into says so instead of picking one.
fn origin_for(
    unit: &Unit,
    place: &Place,
    ground: &Arc<Ground>,
    grounds: &[Arc<Ground>],
    kinds: &Kinds,
    look: &Look<'_>,
) -> Origin {
    let of = |g: &Ground| workshop::origin_of(g, kinds.get(&g.root).map_or("", |k| k), look);
    let outside: Vec<&PathBuf> = unit
        .owners
        .iter()
        .filter(|owner| !paths::is_within(&unit.base, owner))
        .collect();
    match outside.as_slice() {
        [] => of(ground),
        [owner] => match nearest(grounds, owner) {
            Some(g) => of(g),
            None => Origin {
                kind: OriginKind::Project,
                name: name_of(owner),
                path: Some(owner.to_path_buf()),
                detail: None,
                active: None,
                last_active_unix: None,
            },
        },
        several => Origin {
            kind: OriginKind::Folder,
            name: name_of(&place.root),
            path: Some(place.root.clone()),
            detail: Some(format!(
                "Shared by {}",
                workshop::some_of(&several.iter().map(|p| name_of(p)).collect::<Vec<_>>())
            )),
            active: None,
            last_active_unix: None,
        },
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

type Stacks = BTreeMap<PathBuf, Vec<&'static str>>;

/// Every kind of project there is in each of them, in the order they turn up.
fn stacks_of(places: &[(Place, Arc<Ground>)], look: &Look<'_>) -> Stacks {
    let mut stacks = Stacks::new();
    for (place, ground) in places {
        let known = stacks.entry(ground.root.clone()).or_default();
        for kind in workshop::kinds_of(place, look) {
            if !known.contains(&kind) {
                known.push(kind);
            }
        }
    }
    stacks
}

/// "Rust and Bevy", "TypeScript": the line under a project's name.
fn in_words(stacks: &Stacks) -> Kinds {
    stacks
        .iter()
        .map(|(root, kinds)| {
            let text = match kinds.as_slice() {
                [] => String::new(),
                [one] => (*one).to_string(),
                [one, two] => format!("{one} and {two}"),
                [one, two, ..] => format!("{one}, {two} and more"),
            };
            (root.clone(), text)
        })
        .collect()
}
