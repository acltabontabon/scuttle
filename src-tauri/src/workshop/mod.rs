//! Understanding projects well enough to say which parts of them are
//! scaffolding.
//!
//! ```text
//! discover    names only: where are the projects, repositories, worktrees
//!    |
//! recognise   one module per ecosystem turns a project folder into units:
//!    |        "this is what Cargo built in debug, here is how I know, here is
//!    |        what it costs to lose"
//!    |
//! judge       the same questions for every unit, whoever recognised it: how
//!             big, how old, tracked, ignored, in use, protected inside
//! ```
//!
//! The question is never "is the project old" but "is this piece still part of
//! the work". A project can be busy every day and still carry a release build
//! from March.
//!
//! What recognisers may not do: claim something for its name or its age, look
//! at a single file inside a folder a build tool manages, or run anything.

mod activity;
mod agents;
mod cargo;
pub mod discover;
mod dotnet;
mod engines;
mod facts;
pub mod git;
mod jvm;
mod known;
mod launchers;
mod litter;
mod native;
pub mod projects;
mod python;
mod stores;
mod web;
pub mod worktrees;

#[cfg(test)]
mod activity_tests;
#[cfg(test)]
mod ecosystem_tests;
#[cfg(test)]
mod places_tests;
#[cfg(test)]
pub(crate) mod tests;

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

pub use activity::Use;
pub use cargo::configured_target;
pub use discover::{discover, Discovery, Ground, Place};
pub use facts::{Facts, RepositoryState, VERSION};
pub use known::{
    agent_behind, checkouts_of_agents, places as known_places, recognise as recognise_known, Known,
};
pub use native::derived_data;
pub use projects::{at_work, Project, Survey, Worker, WorkerKind};
pub use stores::tool_folders;

use crate::clock::DAY;
use crate::evidence::EvidenceKind;
use crate::model::{Category, Cleanup, Details, Disk, Origin, OriginKind, Part, Risk, TargetKind};
use crate::platform::{AppIndex, Processes, Surroundings};
use crate::quarantine::transfer::{FailureKind, FsFailure, Phase};
use crate::safety::{paths, ProtectedPaths};
use crate::scanning::measure::{Cancel, Effort, Measurements, Totals, Tree};
use crate::scanning::{FileEntry, Finding};

pub const DETECTOR: &str = "workshop";
const MB: u64 = 1024 * 1024;
/// Smaller than this and it is not worth a person's attention.
pub const WORTH_MENTIONING: u64 = 5 * MB;

/// Everything a recogniser may consult. Each answer is worked out once.
pub struct Look<'a> {
    pub protected: &'a ProtectedPaths,
    pub processes: &'a Processes,
    pub measurements: &'a Measurements,
    pub now_unix: i64,
    pub stale_days: u32,
    pub effort: Effort,
    pub cancel: Cancel<'a>,
    /// See [`WORTH_MENTIONING`].
    pub worth_mentioning: u64,
    /// Where things are that belong to no project.
    pub around: Surroundings,
    repos: RefCell<git::Repos>,
    running: OnceCell<Vec<activity::Running<'a>>>,
    /// Everything discovery found, or nothing when one finding is being
    /// checked again.
    known: Option<Rc<Everything>>,
}

struct Everything {
    found: Rc<Discovery>,
    at: HashMap<PathBuf, usize>,
}

impl<'a> Look<'a> {
    pub fn new(
        protected: &'a ProtectedPaths,
        processes: &'a Processes,
        measurements: &'a Measurements,
        now_unix: i64,
        stale_days: u32,
        effort: Effort,
        cancel: Cancel<'a>,
    ) -> Look<'a> {
        Look {
            protected,
            processes,
            measurements,
            now_unix,
            stale_days,
            effort,
            cancel,
            worth_mentioning: WORTH_MENTIONING,
            around: Surroundings::default(),
            repos: RefCell::default(),
            running: OnceCell::new(),
            known: None,
        }
    }

    fn running(&self) -> &[activity::Running<'a>] {
        self.running
            .get_or_init(|| activity::running(self.processes))
    }

    /// Remember what discovery found, so nobody has to look again.
    pub fn knows(mut self, found: Rc<Discovery>) -> Look<'a> {
        let at = found
            .places
            .iter()
            .enumerate()
            .map(|(index, (place, _))| (place.root.clone(), index))
            .collect();
        self.known = Some(Rc::new(Everything { found, at }));
        self
    }

    /// `root` and every place of the same project below it: the modules of one
    /// build, together with the compiled Python lying between them.
    fn below(&self, root: &Path) -> (Vec<Place>, Vec<PathBuf>) {
        let again;
        let found: &Discovery = match &self.known {
            Some(known) => &known.found,
            None => {
                again = discover(
                    &[root.to_path_buf()],
                    self.protected,
                    self.effort,
                    self.cancel,
                );
                &again
            }
        };
        let places = sorted_below(&found.places, root, |(place, _)| &place.root);
        let Some(ground) = places
            .first()
            .filter(|(place, _)| place.root == root)
            .map(|(_, ground)| ground)
        else {
            return Default::default();
        };
        let nested: Vec<&PathBuf> = sorted_below(&found.grounds, root, |g| &g.root)
            .iter()
            .map(|g| &g.root)
            .filter(|other| **other != ground.root)
            .collect();
        (
            places
                .iter()
                .filter(|(_, g)| g.root == ground.root)
                .map(|(place, _)| place.clone())
                .collect(),
            sorted_below(&found.compiled, root, |dir| dir)
                .iter()
                .filter(|dir| !nested.iter().any(|n| dir.starts_with(n)))
                .cloned()
                .collect(),
        )
    }

    fn places_below(&self, root: &Path) -> Vec<Place> {
        self.below(root).0
    }

    /// Is `place` a module of a build that is reported from further up? When
    /// one finding is checked again it was reported from here, so no.
    fn has_leader(&self, place: &Place, leads: impl Fn(&Place) -> bool) -> bool {
        let Some(known) = &self.known else {
            return false;
        };
        let place_at = |dir: &Path| known.at.get(dir).map(|index| &known.found.places[*index]);
        let Some((_, ground)) = place_at(&place.root) else {
            return false;
        };
        place
            .root
            .ancestors()
            .skip(1)
            .filter_map(place_at)
            .any(|(above, g)| Arc::ptr_eq(g, ground) && leads(above))
    }

    pub fn tree(&self, root: &Path) -> Arc<Tree> {
        self.measurements
            .tree(root, self.protected, self.effort, self.cancel)
    }

    pub fn repo(&self, root: &Path) -> Option<Rc<git::Repo>> {
        self.repos.borrow_mut().open(root, self.protected)
    }

    /// Whole days since `unix`.
    fn days_since(&self, unix: i64) -> u32 {
        ((self.now_unix - unix).max(0) / DAY) as u32
    }

    fn is_settled(&self, totals: &Totals) -> bool {
        totals
            .newest_unix
            .is_some_and(|t| self.now_unix - t >= i64::from(self.stale_days) * DAY)
    }

    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        git::read_marker(path)
    }

    fn modified(&self, path: &Path) -> Option<i64> {
        std::fs::symlink_metadata(path)
            .ok()?
            .modified()
            .ok()
            .and_then(crate::clock::unix_seconds)
    }

    fn text(&self, path: &Path) -> Option<String> {
        String::from_utf8(self.read(path)?).ok()
    }

    fn json(&self, path: &Path) -> Option<serde_json::Value> {
        serde_json::from_slice(&self.read(path)?).ok()
    }

    fn toml(&self, path: &Path) -> Option<toml::Value> {
        toml::from_str(&self.text(path)?).ok()
    }
}

/// The run of `sorted` that lies in or below `root`. Paths compare component
/// by component, so everything in one folder is side by side.
fn sorted_below<'s, T>(sorted: &'s [T], root: &Path, path: impl Fn(&T) -> &PathBuf) -> &'s [T] {
    let start = sorted.partition_point(|item| path(item).as_path() < root);
    let rest = &sorted[start..];
    let end = rest.partition_point(|item| path(item).starts_with(root));
    &rest[..end]
}

/// One piece of a project that could go on its own.
#[derive(Debug, Clone)]
pub struct Unit {
    /// Names this piece the same way every time the place is looked at.
    pub id: String,
    pub recogniser: &'static str,
    /// "Debug build", as it would read under the project's name.
    pub label: String,
    pub category: Category,
    /// The folder worth measuring in one go: `base`, or one above it that
    /// other pieces share. `None` when the parts lie far apart.
    pub measured: Option<PathBuf>,
    pub base: PathBuf,
    /// Below `base`. `None` when `base` itself is the piece, which is not the
    /// same as there being no pieces.
    pub parts: Option<Vec<String>>,
    pub cleanup: Cleanup,
    pub cost: String,
    pub evidence: Vec<EvidenceKind>,
    /// Files the identification rests on; if they change, look again.
    pub proof: Vec<PathBuf>,
    /// Programs that write here.
    pub builders: &'static [&'static str],
    /// Shared by everything those programs do, wherever they are working.
    pub anywhere: bool,
    /// Each part stands on its own, so others may come and go.
    pub independent: bool,
    /// Lock files a running build holds.
    pub locks: Vec<PathBuf>,
    /// Days without a write before it counts as left behind.
    pub settle_days: u32,
    /// Left behind only if the whole project is.
    pub quiet_project: bool,
    /// Not mentioned below this size.
    pub threshold: u64,
    /// Made of other people's packages, where a certificate is test data.
    pub packages: bool,
    /// Projects it was built from, when it does not sit inside one.
    pub owners: Vec<PathBuf>,
    /// Whose it is, when that is not simply whoever owns the place.
    pub origin: Option<Origin>,
}

impl Unit {
    fn new(
        recogniser: &'static str,
        id: impl Into<String>,
        label: impl Into<String>,
        base: PathBuf,
        look: &Look<'_>,
    ) -> Unit {
        Unit {
            id: id.into(),
            recogniser,
            label: label.into(),
            category: Category::DeveloperDebris,
            measured: Some(base.clone()),
            base,
            parts: None,
            cleanup: Cleanup::Rebuild,
            cost: String::new(),
            evidence: Vec::new(),
            proof: Vec::new(),
            builders: &[],
            anywhere: false,
            independent: false,
            locks: Vec::new(),
            settle_days: look.stale_days,
            quiet_project: false,
            threshold: look.worth_mentioning,
            packages: false,
            owners: Vec::new(),
            origin: None,
        }
    }

    fn inside(mut self, measured: &Path) -> Unit {
        self.measured = Some(measured.to_path_buf());
        self
    }

    /// The parts are spread through a project; measure each by itself.
    fn scattered(mut self) -> Unit {
        self.measured = None;
        self
    }

    fn category(mut self, category: Category) -> Unit {
        self.category = category;
        self
    }

    fn costs(mut self, cleanup: Cleanup, cost: impl Into<String>) -> Unit {
        self.cleanup = cleanup;
        self.cost = cost.into();
        self
    }

    fn because(mut self, kind: EvidenceKind) -> Unit {
        self.evidence.push(kind);
        self
    }

    fn proven_by(mut self, path: PathBuf) -> Unit {
        self.proof.push(path);
        self
    }

    fn built_by(mut self, builders: &'static [&'static str]) -> Unit {
        self.builders = builders;
        self
    }

    fn only(mut self, mut parts: Vec<String>) -> Unit {
        parts.sort_unstable();
        parts.dedup();
        self.parts = Some(parts);
        self
    }

    /// Read rather than written, so only worth giving up once nobody has
    /// worked on the project for `days`.
    fn needed_until_quiet_for(mut self, days: u32) -> Unit {
        self.settle_days = days;
        self.quiet_project = true;
        self
    }

    fn used_anywhere_by(mut self, builders: &'static [&'static str]) -> Unit {
        self.builders = builders;
        self.anywhere = true;
        self
    }

    fn independent(mut self) -> Unit {
        self.independent = true;
        self
    }

    fn quiet_for(mut self, days: u32) -> Unit {
        self.settle_days = days;
        self
    }

    fn made_of_packages(mut self) -> Unit {
        self.packages = true;
        self
    }
}

/// Everything recognised in one place.
pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut units = Vec::new();
    for recogniser in [
        cargo::recognise,
        web::recognise,
        jvm::recognise,
        python::recognise,
        dotnet::recognise,
        native::recognise,
        engines::recognise,
    ] {
        if (look.cancel)() {
            break;
        }
        units.extend(recogniser(place, look));
    }
    keep_apart(&mut units);
    units
}

/// Two findings about one place either have nothing in common or one lies
/// entirely inside the other. Then choosing both is unambiguous, and no total
/// can count the same space twice. A set of pieces that is only partly inside
/// something else leaves those pieces to it.
fn keep_apart(units: &mut [Unit]) {
    let paths = |unit: &Unit| -> Vec<PathBuf> {
        match &unit.parts {
            None => vec![unit.base.clone()],
            Some(parts) => parts.iter().map(|part| unit.base.join(part)).collect(),
        }
    };
    for index in 0..units.len() {
        for other in 0..units.len() {
            if other == index {
                continue;
            }
            let outer = paths(&units[other]);
            let Unit { base, parts, .. } = &mut units[index];
            let Some(parts) = parts else {
                break;
            };
            let inside = |part: &String| outer.iter().any(|path| base.join(part).starts_with(path));
            if !parts.iter().all(inside) {
                parts.retain(|part| !inside(part));
            }
        }
    }
}

/// What measuring and checking a unit came to.
#[derive(Debug, Clone)]
pub struct Checked {
    pub facts: Facts,
    pub parts: Vec<Part>,
    pub disk: Disk,
    pub files: u64,
    pub usage: Use,
    /// Tools that have the project open without building in it.
    pub open_in: Option<String>,
    /// Something inside that no rule allows to move.
    pub forbidden: Option<String>,
    /// A document or database inside.
    pub work: Option<String>,
    /// Parts that were taken out again, and why.
    pub left_alone: Vec<String>,
}

/// Ask every question about one unit. Used by the scan and, with nothing
/// remembered, by the move gate.
pub fn check(unit: &Unit, place: &Place, ground: &Ground, look: &Look<'_>) -> Option<Checked> {
    let whole = unit.parts.is_none();
    let repository = Repository::around(&unit.base, look);
    let base_state = repository.state_of(&unit.base, true);

    let mut digest = blake3::Hasher::new();
    let mut disk = Disk::default();
    let mut parts = Vec::new();
    let mut newest = None;
    let mut files = 0;
    let mut state = if whole {
        base_state
    } else {
        RepositoryState::NotRepository
    };
    let mut forbidden = None;
    let mut work = None;
    let mut left_alone = Vec::new();

    let held = if unit.independent {
        activity::held_in(&unit.base, look)
    } else {
        Vec::new()
    };
    let measured = unit.measured.as_deref().map(|root| look.tree(root));
    let rels: Vec<&str> = match &unit.parts {
        None => vec![""],
        Some(parts) => parts.iter().map(String::as_str).collect(),
    };
    for rel in rels {
        let path = if rel.is_empty() {
            unit.base.clone()
        } else {
            unit.base.join(rel)
        };
        if let Some((_, who)) = held.iter().find(|(at, _)| paths::is_within(at, &path)) {
            left_alone.push(format!("{rel} ({who} is using it)"));
            continue;
        }
        let Piece {
            totals,
            guard,
            work: found,
        } = measure_piece(&path, measured.as_deref(), look)?;
        if let Some(guard) = guard.filter(|g| !(unit.packages && is_package_data(g))) {
            if whole {
                forbidden = Some(guard);
            } else {
                left_alone.push(format!("{rel} ({guard})"));
                continue;
            }
        }
        if !whole {
            let part_state = match base_state {
                RepositoryState::Ignored | RepositoryState::NotRepository => base_state,
                _ => repository.state_of(&path, totals.dirs > 0),
            };
            if part_state == RepositoryState::Tracked {
                left_alone.push(format!("{rel} (under version control)"));
                continue;
            }
            state = worse(state, part_state);
        }
        if let Some(found) = found.filter(|_| !unit.packages) {
            if unit.independent {
                left_alone.push(format!("{rel} (it holds {found})"));
                continue;
            }
            work.get_or_insert(found);
        }
        digest.update(rel.as_bytes());
        digest.update(&[0]);
        digest.update(totals.digest.as_bytes());
        disk.logical += totals.logical;
        disk.allocated += totals.allocated;
        disk.reclaimable += totals.reclaimable;
        disk.partial |= !totals.complete;
        newest = newest.max(totals.newest_unix);
        files += totals.files;
        if !whole {
            parts.push(Part {
                rel: rel.to_string(),
                is_dir: totals.dirs > 0,
                size: totals.reclaimable,
            });
        }
    }
    if !whole && parts.is_empty() {
        return None;
    }

    let mut proof = blake3::Hasher::new();
    for path in &unit.proof {
        proof.update(path.as_os_str().as_encoded_bytes());
        // A marker that vanished is a change like any other.
        proof.update(&look.read(path).unwrap_or_default());
    }
    Some(Checked {
        facts: Facts {
            version: VERSION,
            recogniser: unit.recogniser.to_string(),
            unit: unit.id.clone(),
            place: place.root.clone(),
            digest: digest.finalize().to_hex()[..32].to_string(),
            proof: proof.finalize().to_hex()[..32].to_string(),
            repository: state,
            newest_unix: newest,
            settle_days: unit.settle_days,
            stale_days: look.stale_days,
            quiet_project: unit.quiet_project,
            project_unix: ground.last_active_unix.filter(|_| unit.quiet_project),
            complete: !disk.partial,
        },
        usage: activity::usage(unit, &ground.root, look),
        open_in: activity::open_in(&ground.root, look),
        parts,
        disk,
        files,
        forbidden,
        work,
        left_alone,
    })
}

fn worse(a: RepositoryState, b: RepositoryState) -> RepositoryState {
    fn rank(s: RepositoryState) -> u8 {
        match s {
            RepositoryState::NotRepository => 0,
            RepositoryState::Ignored => 1,
            RepositoryState::NotIgnored => 2,
            RepositoryState::Unknown => 3,
            RepositoryState::Tracked => 4,
        }
    }
    if rank(b) > rank(a) {
        b
    } else {
        a
    }
}

/// Packages bring certificates and keys as test data, and instructions their
/// own authors wrote. Everything else the protected table recognises by name
/// stays off limits even there.
fn is_package_data(rule: &str) -> bool {
    matches!(rule, "Private key" | "Certificate bundle")
        || rule == crate::safety::protected::AGENT_INSTRUCTIONS
}

struct Piece {
    totals: Totals,
    /// The first protected thing inside.
    guard: Option<String>,
    work: Option<String>,
}

/// One piece, taken from the folder already measured when it is near enough to
/// the top.
fn measure_piece(path: &Path, measured: Option<&Tree>, look: &Look<'_>) -> Option<Piece> {
    let from = |tree: &Tree, rel: &str| {
        Some(Piece {
            totals: tree.at(rel)?.clone(),
            guard: strictest(tree.guarded(rel).map(|g| g.rule.as_str())),
            work: tree.work(rel).map(str::to_string),
        })
    };
    if let Some((tree, rel)) =
        measured.and_then(|tree| Some((tree, path.strip_prefix(&tree.root).ok()?)))
    {
        let rel = rel.to_str()?.replace('\\', "/");
        if let Some(piece) = from(tree, &rel) {
            return Some(piece);
        }
    }
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.is_dir() {
        from(&look.tree(path), "")
    } else if meta.is_file() {
        let name = paths::file_name_lower(path);
        Some(Piece {
            totals: crate::scanning::measure::file_totals(path, &meta),
            guard: look.protected.name_rule(&name).map(str::to_string),
            work: crate::scanning::measure::may_be_work(&name).then_some(name),
        })
    } else {
        None
    }
}

/// One guard to report. Anything that can never be package data comes first,
/// so a harmless certificate cannot hide it.
fn strictest<'r>(rules: impl Iterator<Item = &'r str>) -> Option<String> {
    let mut first = None;
    for rule in rules {
        if !is_package_data(rule) {
            return Some(rule.to_string());
        }
        first.get_or_insert(rule);
    }
    first.map(str::to_string)
}

/// The repository around a folder, ready for questions.
enum Repository {
    None,
    Open(Rc<git::Repo>),
    Unreadable,
}

impl Repository {
    fn around(folder: &Path, look: &Look<'_>) -> Repository {
        match git::boundary_of(folder) {
            git::Boundary::None => Repository::None,
            git::Boundary::Other => Repository::Unreadable,
            git::Boundary::Git(root) => match look.repo(&root) {
                Some(repo) => Repository::Open(repo),
                None => Repository::Unreadable,
            },
        }
    }

    fn state_of(&self, path: &Path, is_dir: bool) -> RepositoryState {
        match self {
            Repository::None => RepositoryState::NotRepository,
            Repository::Open(repo) => repo.state_of(path, is_dir),
            Repository::Unreadable => RepositoryState::Unknown,
        }
    }
}

/// Where a unit's project stands, for grouping and for people.
pub fn origin_of(ground: &Ground, kinds: &str, look: &Look<'_>) -> Origin {
    let quiet = ground.quiet_days(look.now_unix);
    let (kind, detail) = match &ground.worktree {
        Some(tree) => (
            OriginKind::Worktree,
            Some(format!(
                "Worktree of {}{}{}",
                tree.main.file_name().unwrap_or_default().to_string_lossy(),
                tree.branch
                    .as_deref()
                    .map(|b| format!(", on {b}"))
                    .unwrap_or_default(),
                agent_behind(&ground.root, &look.around)
                    .map(|agent| format!(", made by {agent}"))
                    .unwrap_or_default()
            )),
        ),
        None if agent_behind(&ground.root, &look.around).is_some() => (
            OriginKind::Project,
            agent_behind(&ground.root, &look.around).map(|agent| format!("Made by {agent}")),
        ),
        None => (
            OriginKind::Project,
            (!kinds.is_empty()).then(|| format!("{kinds} project")),
        ),
    };
    Origin {
        kind,
        name: ground.name(),
        path: Some(ground.root.clone()),
        detail,
        active: quiet.map(|days| days < look.stale_days),
        last_active_unix: ground.last_active_unix,
    }
}

/// Turn a checked unit into something the rest of Scuttle understands. `origin`
/// is whose the place is, for everything there that has no owner of its own.
pub fn finding(
    mut unit: Unit,
    checked: Checked,
    place: &Place,
    ground: &Ground,
    origin: Origin,
    look: &Look<'_>,
) -> Option<Finding> {
    if checked.disk.reclaimable < unit.threshold {
        return None;
    }
    let origin = unit.origin.take().unwrap_or(origin);
    if unit.category == Category::DeveloperDebris
        && agent_behind(&ground.root, &look.around).is_some()
    {
        unit.category = Category::AgentLeftovers;
    }
    let facts = &checked.facts;
    let settled = facts.settled(look.now_unix);
    let mut evidence = unit.evidence;
    match facts.repository {
        RepositoryState::Tracked => evidence.push(EvidenceKind::TrackedFiles),
        RepositoryState::Ignored => evidence.push(EvidenceKind::IgnoredByGit),
        RepositoryState::NotIgnored => evidence.push(EvidenceKind::NotIgnoredByGit),
        RepositoryState::Unknown => evidence.push(EvidenceKind::RepositoryUnreadable),
        RepositoryState::NotRepository => {}
    }
    if let Some(rule) = &checked.forbidden {
        evidence.push(EvidenceKind::ProtectedByRule {
            rule: format!("it holds something Scuttle never moves ({rule})"),
        });
    }
    if let Some(what) = checked.work {
        evidence.push(EvidenceKind::HoldsWork { what });
    }
    match facts.newest_unix {
        Some(newest) if settled => evidence.push(EvidenceKind::NotWrittenFor {
            days: look.days_since(newest),
        }),
        Some(newest) => evidence.push(EvidenceKind::WrittenRecently {
            days: look.days_since(newest),
        }),
        None => evidence.push(EvidenceKind::ActivityUnknown),
    }
    match ground.quiet_days(look.now_unix) {
        Some(days) if days >= look.stale_days => {
            evidence.push(EvidenceKind::ProjectQuiet { days });
        }
        Some(days) if unit.quiet_project => evidence.push(EvidenceKind::NeededByProject { days }),
        Some(days) if settled => evidence.push(EvidenceKind::ProjectActive { days }),
        _ => {}
    }
    match &checked.usage {
        Use::Idle => {}
        Use::By(who) => evidence.push(EvidenceKind::InUse { by: who.clone() }),
        Use::Unknown => evidence.push(EvidenceKind::ActivityUnknown),
    }
    if let (Some(by), false) = (&checked.open_in, settled) {
        evidence.push(EvidenceKind::OpenIn { by: by.clone() });
    }
    if !checked.left_alone.is_empty() {
        evidence.push(EvidenceKind::LeftAlone {
            what: some_of(&checked.left_alone),
        });
    }

    // In a monorepo two places can have the same kind of build.
    let within = place
        .root
        .strip_prefix(&ground.root)
        .ok()
        .filter(|rel| !rel.as_os_str().is_empty())
        .map(|rel| rel.to_string_lossy().replace('\\', "/"));
    let label = match within {
        Some(within) => format!("{} in {within}", unit.label),
        None => unit.label,
    };

    let entry = FileEntry::for_directory(
        &unit.base,
        checked.disk.reclaimable,
        facts.newest_unix.unwrap_or_default(),
    );
    let mut finding = Finding::new(
        DETECTOR,
        unit.category,
        &entry,
        format!("{}: {}", origin.name, lower_first(&label)),
    )
    .risk(Risk::Low)
    .classified();
    finding.modified_unix = facts.newest_unix;
    if !checked.parts.is_empty() {
        finding.target_kind = TargetKind::Set;
    }
    for kind in evidence {
        finding = finding.with(kind);
    }
    finding.details = Details {
        label: Some(label),
        origin: Some(origin),
        disk: Some(checked.disk),
        cleanup: Some(unit.cleanup),
        cost: Some(unit.cost),
        parts: checked.parts,
        facts: Some(Box::new(checked.facts)),
        newer: None,
    };
    Some(finding)
}

/// The kinds of project a place belongs to, for people.
pub fn kinds_of(place: &Place, look: &Look<'_>) -> Vec<&'static str> {
    let mut kinds = Vec::new();
    if let Some(manifest) = place.file("Cargo.toml") {
        kinds.push("Rust");
        let text = look.text(&place.root.join(manifest)).unwrap_or_default();
        if text.lines().any(|l| l.trim_start().starts_with("bevy")) {
            kinds.push("Bevy");
        }
        if place.file("tauri.conf.json").is_some() {
            kinds.push("Tauri");
        }
    }
    if let Some(json) = place
        .file("package.json")
        .and_then(|f| look.json(&place.root.join(f)))
    {
        let uses = |name: &str| {
            ["dependencies", "devDependencies"]
                .iter()
                .any(|g| json.get(g).and_then(|g| g.get(name)).is_some())
        };
        // The first of these is what the project is; the rest it is made with.
        const FRAMEWORKS: [(&str, &str); 10] = [
            ("turbo", "Turborepo"),
            ("next", "Next.js"),
            ("nuxt", "Nuxt"),
            ("@sveltejs/kit", "SvelteKit"),
            ("astro", "Astro"),
            ("@angular/core", "Angular"),
            ("@remix-run/react", "Remix"),
            ("expo", "Expo"),
            ("react-native", "React Native"),
            ("electron", "Electron"),
        ];
        let named = FRAMEWORKS.iter().filter(|(package, _)| uses(package));
        let before = kinds.len();
        kinds.extend(named.map(|(_, name)| *name));
        if place.file("tsconfig.json").is_some() || uses("typescript") {
            kinds.push("TypeScript");
        } else if kinds.len() == before {
            kinds.push("JavaScript");
        }
        if uses("three") || uses("@react-three/fiber") {
            kinds.push("Three.js");
        }
    }
    if place
        .first_file(&["build.gradle", "build.gradle.kts"])
        .is_some()
    {
        kinds.push("Gradle");
    }
    if place.file("pom.xml").is_some() {
        kinds.push("Maven");
    }
    if place
        .first_file(&["pyproject.toml", "setup.py", "requirements.txt"])
        .is_some()
    {
        kinds.push("Python");
    }
    if let Some(engine) = engines::kind_of(place) {
        kinds.push(engine);
    } else if place
        .file_ending(&[".csproj", ".fsproj", ".sln", ".slnx"])
        .is_some()
    {
        kinds.push(".NET");
    }
    if place
        .first_file(&["CMakeLists.txt", "meson.build"])
        .is_some()
        || place.file_ending(&[".vcxproj"]).is_some()
    {
        kinds.push("C++");
    }
    if place.dir_ending(&[".xcodeproj"]).is_some() || place.file("Package.swift").is_some() {
        kinds.push("Swift");
    }
    kinds
}

/// "a, b and 3 more".
pub(crate) fn some_of(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [one, two, rest @ ..] => format!("{one}, {two} and {} more", rest.len()),
    }
}

/// "Debug build" in the middle of a sentence. Names that start with something
/// other than an ordinary word keep their capitals.
fn lower_first(label: &str) -> String {
    let mut chars = label.chars();
    match (chars.next(), chars.next()) {
        (Some(first), Some(second)) if first.is_uppercase() && second.is_lowercase() => {
            let word: String = label.chars().take_while(|c| c.is_alphanumeric()).collect();
            const NAMES: [&str; 14] = [
                "Next",
                "Nuxt",
                "Angular",
                "Unity",
                "Unreal",
                "Godot",
                "Gradle",
                "Maven",
                "Kotlin",
                "Python",
                "Tauri",
                "Playwright",
                "Xcode",
                "Android",
            ];
            if NAMES.contains(&word.as_str()) || word.chars().skip(1).any(char::is_uppercase) {
                label.to_string()
            } else {
                first.to_lowercase().chain(label.chars().skip(1)).collect()
            }
        }
        _ => label.to_string(),
    }
}

/// What was found out about the computer for one preview. Fifteen pieces of
/// one project are not a reason to measure it fifteen times.
#[derive(Default)]
pub struct Glance {
    processes: OnceLock<Processes>,
    apps: OnceLock<AppIndex>,
    measurements: Measurements,
}

impl Glance {
    /// Everything that is running. Empty when nobody can tell.
    pub(crate) fn processes(&self, ctx: &crate::safety::ActionContext<'_>) -> &Processes {
        self.processes.get_or_init(|| {
            ctx.platform
                .map(|p| p.running_processes())
                .unwrap_or_default()
        })
    }

    /// Every installed application. Empty when nobody can tell.
    pub(crate) fn apps(&self, ctx: &crate::safety::ActionContext<'_>) -> &AppIndex {
        self.apps.get_or_init(|| {
            AppIndex::new(ctx.platform.map(|p| p.installed_apps()).unwrap_or_default())
        })
    }

    /// Everything a folder holds.
    pub(crate) fn tree(&self, root: &Path, ctx: &crate::safety::ActionContext<'_>) -> Arc<Tree> {
        let cancel = || ctx.cancelled();
        self.measurements
            .tree(root, ctx.protected, Effort::Foreground, &cancel)
    }
}

/// The computer as it is right now, with nothing remembered from the scan.
fn look_now<T>(
    ctx: &crate::safety::ActionContext<'_>,
    stale_days: u32,
    then: impl FnOnce(&Look<'_>) -> T,
) -> T {
    let own = Glance::default();
    let glance = ctx.glance.unwrap_or(&own);
    let cancel = || ctx.cancelled();
    let mut look = Look::new(
        ctx.protected,
        glance.processes(ctx),
        &glance.measurements,
        crate::clock::now_unix(),
        stale_days,
        Effort::Foreground,
        &cancel,
    );
    if let Some(platform) = ctx.platform {
        look.around = platform.surroundings();
    }
    then(&look)
}

fn stale(why: &str) -> crate::ScuttleError {
    crate::ScuttleError::Stale(format!("{why} Look again before moving it."))
}

fn in_use(who: &str) -> crate::ScuttleError {
    crate::ScuttleError::InUse(format!(
        "{who} is using this right now. Try again when it has finished."
    ))
}

fn gone() -> crate::ScuttleError {
    stale("What is around this changed since Scuttle looked.")
}

fn facts_of(candidate: &crate::model::CleanupCandidate) -> crate::Result<&Facts> {
    candidate
        .details
        .facts
        .as_deref()
        .filter(|facts| facts.version == VERSION)
        .ok_or_else(|| stale("An earlier version of Scuttle found this."))
}

/// Everything there is to say about one place, whoever says it.
fn units_at(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut units = recognise(place, look);
    units.extend(derived_data(&place.root, look).map(|(unit, _)| unit));
    units.extend(recognise_known(place, look));
    units
}

/// Is this the unit a finding was made from?
fn is_unit_of(unit: &Unit, candidate: &crate::model::CleanupCandidate, old: &Facts) -> bool {
    unit.recogniser == old.recogniser
        && unit.id == old.unit
        && paths::normalize(&unit.base) == paths::normalize(&candidate.path)
}

/// What a finding's own place holds now, for somebody who wants to look again
/// after something changed. A build that ran in between can turn one large
/// finding into several smaller ones, so this answers for the whole place.
/// With each comes whether it is large enough for a scan to bring it up.
pub fn again(
    candidate: &crate::model::CleanupCandidate,
    ctx: &crate::safety::ActionContext<'_>,
) -> crate::Result<Vec<(Finding, bool)>> {
    let old = facts_of(candidate)?;
    let Some(mut origin) = candidate.details.origin.clone() else {
        return Err(gone());
    };
    look_now(ctx, old.stale_days, |look| {
        let place = Place::read(&old.place).ok_or_else(gone)?;
        let ground = ground_again(&place.root, &old.recogniser, true, look);
        if let Some(days) = ground.quiet_days(look.now_unix) {
            origin.last_active_unix = ground.last_active_unix;
            origin.active = Some(days < look.stale_days);
        }
        // The finding can be about one of many games in a library. Whose the
        // library is, it does not say.
        if let Some(known) = known::owner_of(&place.root, &old.recogniser, look) {
            origin = known;
        }
        if old.recogniser == worktrees::RECOGNISER {
            let quiet = worktrees::finding(&ground, look);
            return Ok(quiet.into_iter().map(|finding| (finding, true)).collect());
        }
        Ok(units_at(&place, look)
            .into_iter()
            .filter(|unit| unit.recogniser == old.recogniser)
            .filter_map(|mut unit| {
                let checked = check(&unit, &place, &ground, look)?;
                let large = checked.disk.reclaimable >= std::mem::take(&mut unit.threshold);
                let finding = finding(unit, checked, &place, &ground, origin.clone(), look)?;
                Some((finding, large))
            })
            .collect())
    })
}

/// Look again and insist on the same answer. Called by the move gate.
pub fn revalidate(
    candidate: &crate::model::CleanupCandidate,
    ctx: &crate::safety::ActionContext<'_>,
) -> crate::Result<()> {
    let old = facts_of(candidate)?;
    let answer = look_now(ctx, old.stale_days, |look| {
        same_answer(candidate, old, look)
    });
    if ctx.cancelled() {
        // Whatever it came to, it was not finished.
        return Err(FsFailure::new(
            FailureKind::Cancelled,
            Phase::Check,
            candidate.display_name.clone(),
        )
        .into());
    }
    answer
}

fn same_answer(
    candidate: &crate::model::CleanupCandidate,
    old: &Facts,
    look: &Look<'_>,
) -> crate::Result<()> {
    use crate::ScuttleError;
    let now = look.now_unix;
    let place = Place::read(&old.place).ok_or_else(gone)?;
    let mut unit = units_at(&place, look)
        .into_iter()
        .find(|unit| is_unit_of(unit, candidate, old))
        .ok_or_else(gone)?;
    if unit.independent {
        // Others may have joined them since; only these were agreed to.
        let agreed = |rel: &String| candidate.details.parts.iter().any(|p| p.rel == *rel);
        let parts = unit.parts.get_or_insert_default();
        parts.retain(agreed);
        if parts.is_empty() {
            return Err(gone());
        }
        if let Some(who) = activity::holder(&unit, look) {
            return Err(in_use(&who));
        }
    }
    let ground = ground_again(&place.root, &old.recogniser, unit.quiet_project, look);
    let new = check(&unit, &place, &ground, look).ok_or_else(gone)?;

    if let Some(rule) = &new.forbidden {
        return Err(ScuttleError::Refused(format!(
            "This folder contains something protected ({rule}). Moving the folder would move \
             that too, so Scuttle will not."
        )));
    }
    if new.facts.repository == RepositoryState::Tracked {
        return Err(ScuttleError::Refused(
            "This folder now contains version-controlled files. Scuttle will not move it.".into(),
        ));
    }
    match &new.usage {
        Use::Idle => {}
        Use::By(who) => return Err(in_use(who)),
        Use::Unknown if old.verified(now) => {
            return Err(stale(
                "Scuttle could not tell whether something is using this.",
            ))
        }
        Use::Unknown => {}
    }
    if !new.facts.complete {
        return Err(stale("Part of this could not be read."));
    }
    if new.facts.digest != old.digest || new.parts != candidate.details.parts {
        return Err(stale("Its contents changed since Scuttle looked."));
    }
    if new.facts.proof != old.proof || new.facts.repository != old.repository {
        return Err(gone());
    }
    if old.verified(now) && !new.facts.verified(now) {
        return Err(stale(
            "Somebody has worked on this project since Scuttle looked.",
        ));
    }
    Ok(())
}

/// The project around a place, worked out again: its repository, or the place
/// itself. Finding out when it was last worked on means going through its
/// files, so that is only done when the answer matters. What belongs to a tool
/// is no part of a project, whatever repository it is kept in.
fn ground_again(place: &Path, recogniser: &str, when: bool, look: &Look<'_>) -> Ground {
    let of_a_tool = known::speaks(recogniser);
    let when = when && !of_a_tool;
    let root = match git::boundary_of(place) {
        git::Boundary::Git(root) if !of_a_tool => root,
        _ => place.to_path_buf(),
    };
    when.then(|| {
        discover(
            std::slice::from_ref(&root),
            look.protected,
            look.effort,
            look.cancel,
        )
    })
    .and_then(|found| {
        let known = found.grounds.iter().find(|g| g.root == root)?;
        Some(Ground::clone(known))
    })
    .unwrap_or(Ground {
        root,
        worktree: None,
        last_active_unix: None,
    })
}
