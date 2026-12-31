//! Scanning: the rummage itself.
//!
//! Shape of a scan:
//!
//! ```text
//! prepare   read installed apps, game libraries, running processes once
//!    |
//! walk      one streaming pass per root, every entry offered to every
//!    |      stream detector (detectors never walk the tree themselves)
//!    |
//! probe     detectors that need targeted lookups do them here
//!    |
//! finish    deferred expensive work (hashing, grouping) and emission
//!    |
//! guard     every candidate re-checked against the safety layer, and against
//!           what a person already decided, before it is allowed to exist
//! ```
//!
//! Detectors never delete anything and never decide their own confidence.

pub mod contents;
pub mod measure;
pub mod roots;
pub mod snapshot;
pub mod walk;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::Hiccup;
use crate::evidence::{self, ev, Evidence, EvidenceKind};
use crate::kept::Kept;
use crate::model::{Category, CleanupCandidate, GroupMember, Risk, StateFingerprint, TargetKind};
use crate::platform::{AppIndex, PlatformService, Processes, Surroundings};
use crate::safety::{paths, ProtectedPaths};
use crate::workshop::Project;

pub use contents::{ContentProfile, DirectoryIndex};
pub use walk::{FileEntry, Step, WalkOptions};

/// What the user asked for.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanOptions {
    /// Absolute directories to rummage through.
    pub roots: Vec<PathBuf>,
    /// Folders meant to be looked at that cannot be, and why, in words for a
    /// person.
    #[serde(default)]
    pub left_out: Vec<String>,
    /// Shallow loose-file inventory, only during user-started scans.
    #[serde(default)]
    pub organization_roots: Vec<PathBuf>,
    /// Build output and package caches are off by default: they belong to
    /// work in progress more often than not.
    pub include_developer_debris: bool,
    /// Where projects are kept. Only looked at for projects; the general
    /// detectors never go there.
    #[serde(default)]
    pub developer_roots: Vec<PathBuf>,
    #[serde(default = "roots::default_stale_days")]
    pub developer_stale_days: u32,
    /// Managed caches are protected independently of whether preview is enabled.
    #[serde(default)]
    pub dependency_cache_locations: Vec<crate::dependency_cache::CacheLocation>,
    /// Files at or above this size are worth mentioning on their own.
    pub heavy_threshold: u64,
    pub max_depth: usize,
    /// Duplicate detection reads file contents; below this size the saving is
    /// not worth the I/O.
    pub duplicate_min_size: u64,
    /// Smaller pieces of a project are not worth a line of their own.
    #[serde(default = "worth_mentioning")]
    pub worth_mentioning: u64,
    /// Also look where tools, launchers and the system keep things, wherever
    /// that is: caches, temporary files, logs, the checkouts of coding agents.
    /// Off when somebody asked about one folder in particular.
    #[serde(default)]
    pub everywhere: bool,
}

fn worth_mentioning() -> u64 {
    crate::workshop::WORTH_MENTIONING
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            roots: Vec::new(),
            left_out: Vec::new(),
            organization_roots: Vec::new(),
            include_developer_debris: false,
            developer_roots: Vec::new(),
            developer_stale_days: 14,
            dependency_cache_locations: Vec::new(),
            heavy_threshold: 1024 * 1024 * 1024, // 1 GB
            max_depth: 12,
            duplicate_min_size: 1024 * 1024, // 1 MB
            worth_mentioning: worth_mentioning(),
            everywhere: false,
        }
    }
}

/// Which of the three ignore lists an entry belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IgnoreKind {
    Path,
    App,
    Category,
    /// One finding somebody chose to keep; see [`crate::kept`].
    Kept,
}

/// Decisions the user has already made, so Scuttle stops asking.
#[derive(Debug, Clone, Default)]
pub struct IgnoreSet {
    pub paths: Vec<PathBuf>,
    /// Lowercased application names.
    pub apps: Vec<String>,
    pub categories: Vec<Category>,
    pub kept: Vec<Kept>,
}

/// What an ignored folder is called where it stops something.
const LEFT_ALONE: &str = "you asked Scuttle to leave it alone";

impl IgnoreSet {
    /// Is there an ignored file or folder inside any of these?
    pub fn reaches_into(&self, moving: &[PathBuf]) -> bool {
        self.paths
            .iter()
            .any(|ignored| moving.iter().any(|path| paths::is_within(ignored, path)))
    }

    /// Ignored folders are as good as protected: nothing in them is looked at,
    /// and nothing around them moves with them inside.
    pub fn protect(&self, table: &mut ProtectedPaths) {
        for path in &self.paths {
            table.also_protect(LEFT_ALONE, path);
        }
    }

    /// Has everything in this folder been set aside?
    pub fn sets_aside(&self, folder: &std::path::Path) -> bool {
        self.paths.iter().any(|p| paths::is_within(folder, p))
    }

    pub fn covers(&self, path: &std::path::Path, app: Option<&str>, category: Category) -> bool {
        if self.categories.contains(&category) {
            return true;
        }
        if self.paths.iter().any(|p| paths::is_within(path, p)) {
            return true;
        }
        match app {
            Some(app) => {
                let lowered = app.to_lowercase();
                self.apps.contains(&lowered)
            }
            None => false,
        }
    }
}

/// What detectors learned along the way that is not a finding.
#[derive(Debug, Default)]
struct Notes {
    hiccups: HiccupSummary,
    incomplete: Vec<String>,
    outlying: Vec<PathBuf>,
    build_folders: Vec<PathBuf>,
    projects: Vec<Project>,
    area: Option<String>,
}

/// Everything a detector is allowed to know, gathered once.
pub struct ScanContext {
    pub options: ScanOptions,
    pub protected: Arc<ProtectedPaths>,
    pub platform: Arc<dyn PlatformService>,
    pub apps: AppIndex,
    /// Where things are that belong to no project.
    pub around: Surroundings,
    /// What was running when the scan started.
    pub processes: Processes,
    pub ignores: IgnoreSet,
    /// Directories an application maintains on the user's behalf.
    application_areas: Vec<PathBuf>,
    /// Directories a cache rule claims, whether or not that rule is enabled
    /// for this scan.
    cache_areas: Vec<PathBuf>,
    /// Where applications are installed, and what each folder looked like.
    pub installs: crate::platform::InstallIndex,
    pub now_unix: i64,
    /// When this look began. Whatever changes after it is not what was seen.
    began_ns: i64,
    cancel: Arc<AtomicBool>,
    /// Folders measured so far, shared between detectors.
    pub measurements: measure::Measurements,
    projects_found: AtomicU64,
    notes: std::sync::Mutex<Notes>,
    /// Directory profiles gathered during the shared traversal. Set once, by
    /// the scanner, between the walk and the probe phase.
    directories: std::sync::OnceLock<DirectoryIndex>,
}

impl ScanContext {
    pub fn new(
        options: ScanOptions,
        platform: Arc<dyn PlatformService>,
        ignores: IgnoreSet,
        cancel: Arc<AtomicBool>,
    ) -> ScanContext {
        let began_ns = crate::clock::now_ns();
        let around = platform.surroundings();
        let mut protected_paths = ProtectedPaths::for_home(platform.home_dir());
        for folder in options
            .roots
            .iter()
            .chain(&options.developer_roots)
            .chain(&around.temporary)
        {
            protected_paths.approve(folder);
        }
        for folder in around.games.iter().flat_map(|library| library.folders()) {
            protected_paths.open_library(&folder);
        }
        // Scuttle's own database and quarantine drawer live inside a
        // directory Scuttle scans. Finding its own held items and offering to
        // quarantine them again would be absurd.
        crate::platform::protect_own_files(&mut protected_paths, platform.as_ref());
        crate::dependency_cache::protect_managed(
            &mut protected_paths,
            &options.dependency_cache_locations,
        );
        ignores.protect(&mut protected_paths);
        let protected = Arc::new(protected_paths);
        let apps = AppIndex::new(platform.installed_apps());
        let processes = platform.running_processes();
        let application_areas = platform.application_managed_roots();
        let installs = crate::platform::InstallIndex::new(platform.install_areas());
        let cache_areas = platform
            .cache_rules()
            .into_iter()
            .map(|rule| rule.path)
            .collect();
        ScanContext {
            options,
            protected,
            platform,
            apps,
            around,
            processes,
            ignores,
            application_areas,
            cache_areas,
            installs,
            now_unix: crate::clock::now_unix(),
            began_ns,
            cancel,
            measurements: Default::default(),
            projects_found: Default::default(),
            notes: Default::default(),
            directories: std::sync::OnceLock::new(),
        }
    }

    fn notes(&self) -> std::sync::MutexGuard<'_, Notes> {
        self.notes.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn note_trouble(&self, trouble: &[Hiccup]) {
        let mut notes = self.notes();
        for hiccup in trouble {
            notes.hiccups.record(hiccup);
        }
    }

    /// Something could not be looked at properly, in words for a person. Said
    /// once, however often it happens.
    pub fn note_incomplete(&self, what: impl Into<String>) {
        let what = what.into();
        let mut notes = self.notes();
        if !notes.incomplete.contains(&what) {
            notes.incomplete.push(what);
        }
    }

    /// Is this only reached through a link? What applications keep is known by
    /// its address, so a link there is not followed, and the scan says so.
    pub fn is_behind_a_link(&self, folder: &std::path::Path) -> bool {
        let Some(link) = paths::link_on_the_way(folder, self.protected.home()) else {
            return false;
        };
        let shown = link.display();
        match paths::resolved(&link) {
            Some(place) if folder.exists() => self.note_incomplete(format!(
                "{shown} leads to {}. Scuttle does not follow links in what applications keep",
                place.display()
            )),
            Some(_) => {}
            None => self.note_incomplete(format!(
                "{shown} leads to a folder that is not there right now"
            )),
        }
        true
    }

    /// Places outside the scanned folders that something inside them points
    /// at and that point back, such as a repository's other checkouts.
    pub fn note_outlying(&self, roots: &[PathBuf]) {
        self.notes().outlying.extend(roots.iter().cloned());
    }

    /// One folder outside the scanned folders that projects inside them build
    /// into.
    pub fn note_build_folder(&self, folder: &std::path::Path) {
        self.notes().build_folders.push(folder.to_path_buf());
    }

    /// How many projects there are to go through.
    pub fn note_projects_found(&self, count: u64) {
        self.projects_found.store(count, Ordering::Relaxed);
    }

    /// One project, measured.
    pub fn note_project(&self, project: Project) {
        self.notes().projects.push(project);
    }

    /// What is being looked at right now, for the progress line.
    pub fn looking_at(&self, area: impl Into<String>) {
        self.notes().area = Some(area.into());
    }

    /// Hand the scanner's directory index to the detectors. Called once,
    /// after the walk; later calls are ignored.
    pub(crate) fn publish_directories(&self, index: DirectoryIndex) {
        let _ = self.directories.set(index);
    }

    /// What a directory holds.
    ///
    /// Returns the profile built during the shared traversal when there is
    /// one, and walks the directory only when there is not — for paths
    /// outside the scanned roots, or deeper than the index goes. Detectors
    /// should always ask through here rather than walking themselves: on a
    /// real machine the difference was the whole scan again.
    pub fn profile_of(&self, path: &std::path::Path) -> ContentProfile {
        if let Some(index) = self.directories.get() {
            if let Some(profile) = index.get(path) {
                return profile.clone();
            }
        }
        contents::profile(path, &self.protected, &|| self.cancelled())
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Ask the scan using this context to stop at its next checkpoint.
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Is this path inside a directory an application maintains for itself?
    ///
    /// Two copies of the same JAR in two versions of an IDE's plugin folder
    /// are duplicates in the strict sense and useless as a finding: the user
    /// cannot remove either without breaking the thing that put them there.
    /// Detectors about *the user's own* files should skip these.
    pub fn is_application_managed(&self, path: &std::path::Path) -> bool {
        self.application_areas
            .iter()
            .any(|root| paths::is_strictly_within(path, root))
    }

    /// The scanned root `path` sits in — the boundary nothing climbs above.
    pub fn root_of(&self, path: &std::path::Path) -> Option<&std::path::Path> {
        self.options
            .roots
            .iter()
            .chain(&self.options.developer_roots)
            .filter(|root| paths::is_within(path, root))
            .max_by_key(|root| root.components().count())
            .map(PathBuf::as_path)
    }

    /// The application `path` is part of, recognised by its structure. For a
    /// directory, also an application found *inside* it.
    pub fn installation_of(
        &self,
        path: &std::path::Path,
        is_dir: bool,
    ) -> Option<crate::platform::InstallRoot> {
        self.installs.involved(path, is_dir, self.root_of(path))
    }

    /// Does a cache rule claim this path?
    ///
    /// Checked regardless of whether the rule is enabled for this scan.
    /// Otherwise turning off developer debris would hide the Go build cache
    /// from the cache detector and let the ghost detector call it an orphaned
    /// application — a worse answer, delivered more confidently.
    pub fn cache_rule_owns(&self, path: &std::path::Path) -> bool {
        self.cache_areas
            .iter()
            .any(|root| paths::is_within(path, root))
    }

    /// Is a process by this name running? `None` means "could not tell",
    /// which detectors must treat as "possibly yes".
    pub fn process_running(&self, name: &str) -> Option<bool> {
        self.processes.running(name)
    }
}

/// What a detector produces. Note what is *absent*: confidence, risk level and
/// recommended action. Those are computed centrally from the evidence.
pub struct Finding {
    pub detector: &'static str,
    pub category: Category,
    pub target_kind: TargetKind,
    pub path: PathBuf,
    pub display_name: String,
    pub associated_app: Option<String>,
    pub size: u64,
    /// The detector's starting position on how much it would cost to be wrong.
    pub base_risk: Risk,
    pub evidence: Vec<Evidence>,
    /// One restrained line, when the detector has something worth saying.
    pub remark: Option<String>,
    pub group: Vec<GroupMember>,
    /// Set by detectors that positively identified what the file *is*. The
    /// safety net then skips adding generic "this might be yours" evidence,
    /// because the detector already knows, and more precisely.
    pub self_classified: bool,
    pub modified_unix: Option<i64>,
    pub accessed_unix: Option<i64>,
    pub created_unix: Option<i64>,
    pub details: crate::model::Details,
}

impl Finding {
    pub fn new(
        detector: &'static str,
        category: Category,
        entry: &FileEntry,
        display_name: impl Into<String>,
    ) -> Finding {
        Finding {
            detector,
            category,
            target_kind: if entry.is_dir {
                TargetKind::Directory
            } else {
                TargetKind::File
            },
            path: entry.path.clone(),
            display_name: display_name.into(),
            associated_app: None,
            size: entry.on_disk,
            base_risk: Risk::Moderate,
            evidence: Vec::new(),
            remark: None,
            group: Vec::new(),
            self_classified: false,
            modified_unix: entry.modified_unix,
            accessed_unix: entry.accessed_unix,
            created_unix: entry.created_unix,
            details: Default::default(),
        }
    }

    pub fn with(mut self, kind: EvidenceKind) -> Finding {
        self.evidence.push(ev(kind));
        self
    }

    pub fn risk(mut self, risk: Risk) -> Finding {
        self.base_risk = risk;
        self
    }

    pub fn size(mut self, size: u64) -> Finding {
        self.size = size;
        self
    }

    pub fn app(mut self, app: impl Into<String>) -> Finding {
        self.associated_app = Some(app.into());
        self
    }

    pub fn saying(mut self, remark: impl Into<String>) -> Finding {
        self.remark = Some(remark.into());
        self
    }

    /// Declare that this detector knows what the file is, so the generic
    /// user-content signal is not added on top of its own classification.
    pub fn classified(mut self) -> Finding {
        self.self_classified = true;
        self
    }
}

/// Where detectors hand their findings.
pub trait CandidateSink {
    fn emit(&mut self, finding: Finding);
}

/// A detector observes; it never acts.
///
/// Most detectors only implement [`Detector::observe`] and
/// [`Detector::finish`], consuming the shared traversal rather than walking the
/// disk themselves. [`Detector::probe`] exists for the ones that need to look
/// somewhere specific (known cache locations, game libraries).
pub trait Detector: Send {
    fn id(&self) -> &'static str;
    fn category(&self) -> Category;

    /// What Scuttle says it is doing while this detector works. Shown to the
    /// user, so it must describe real work.
    fn rummaging_note(&self) -> &'static str;

    fn enabled(&self, _ctx: &ScanContext) -> bool {
        true
    }

    /// Called for every entry in the shared walk. Must be cheap: no I/O beyond
    /// the metadata already gathered.
    fn observe(&mut self, _entry: &FileEntry, _ctx: &ScanContext) {}

    /// Targeted lookups. Must check [`ScanContext::cancelled`] in any loop.
    fn probe(&mut self, _ctx: &ScanContext, _sink: &mut dyn CandidateSink) {}

    /// Deferred expensive work (hashing, grouping) and emission.
    fn finish(&mut self, _ctx: &ScanContext, _sink: &mut dyn CandidateSink) {}
}

/// How often progress is reported while walking.
const PROGRESS_INTERVAL: std::time::Duration = std::time::Duration::from_millis(120);

/// Where the scan currently is. The note attached to each phase describes work
/// that is genuinely happening — Scuttle does not narrate fiction.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum Phase {
    Preparing,
    Rummaging { area: String },
    Examining { note: String },
    Considering { note: String },
    Finished,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Progress {
    pub files_seen: u64,
    pub bytes_seen: u64,
    pub candidates_found: u64,
    /// Everything found so far that could be freed, each byte once.
    pub reclaimable_bytes: u64,
    pub projects_found: u64,
    pub elapsed_ms: u64,
    pub current_area: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanSummary {
    pub scan_id: String,
    pub files_seen: u64,
    pub bytes_seen: u64,
    pub candidates_found: u64,
    pub reclaimable_bytes: u64,
    pub duration_ms: u64,
    /// Where the time went. Guessing at this is how you optimise the wrong
    /// thing, so the scan measures itself.
    pub walk_ms: u64,
    pub probe_ms: u64,
    pub finish_ms: u64,
    pub cancelled: bool,
    pub hiccups: HiccupSummary,
    /// What could not be looked at, in words for a person. Empty when Scuttle
    /// saw everything it was asked to.
    #[serde(default)]
    pub incomplete: Vec<String>,
}

/// Counts rather than paths: logging every unreadable path would leak the
/// shape of someone's home directory into a log file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HiccupSummary {
    pub permission_denied: u64,
    pub vanished: u64,
    pub unreadable: u64,
    pub loops_avoided: u64,
}

impl HiccupSummary {
    pub fn record(&mut self, hiccup: &Hiccup) {
        use crate::error::HiccupKind::*;
        match hiccup.kind {
            PermissionDenied => self.permission_denied += 1,
            Vanished => self.vanished += 1,
            Unreadable => self.unreadable += 1,
            LoopAvoided => self.loops_avoided += 1,
            TooDeep => {}
        }
    }

    pub fn total(&self) -> u64 {
        self.permission_denied + self.vanished + self.unreadable + self.loops_avoided
    }

    fn add(&mut self, other: &HiccupSummary) {
        self.permission_denied += other.permission_denied;
        self.vanished += other.vanished;
        self.unreadable += other.unreadable;
        self.loops_avoided += other.loops_avoided;
    }
}

/// How the scan reports itself. The Tauri layer forwards these as events; the
/// tests collect them in a vector.
pub trait ScanObserver: Send + Sync {
    fn phase(&self, phase: Phase);
    fn progress(&self, progress: &Progress);
    fn candidate(&self, candidate: &CleanupCandidate);
    fn finished(&self, summary: &ScanSummary);
}

/// An observer that does nothing, for the dry-run report and tests.
pub struct SilentObserver;

/// The same thing under the name the dry run uses.
pub use SilentObserver as CleanupObserver;

impl ScanObserver for SilentObserver {
    fn phase(&self, _phase: Phase) {}
    fn progress(&self, _progress: &Progress) {}
    fn candidate(&self, _candidate: &CleanupCandidate) {}
    fn finished(&self, _summary: &ScanSummary) {}
}

/// The safety net between a detector and the outside world.
///
/// Even if a detector is wrong, buggy or freshly written by someone who has
/// not read the safety docs, nothing protected can get past this.
struct GuardedSink<'a> {
    ctx: &'a ScanContext,
    observer: &'a dyn ScanObserver,
    scan_id: &'a str,
    candidates: Vec<CleanupCandidate>,
    seen: HashMap<PathBuf, Vec<usize>>,
    rejected_protected: u64,
    /// Ids handed out so far.
    issued: usize,
    /// Parts of something that was kept as a whole, by that decision's key,
    /// until it is clear whether the decision still stands.
    held_back: Vec<(String, CleanupCandidate)>,
    /// Decisions that no longer answer the question.
    moot: Vec<String>,
    tally: &'a Tally,
}

impl<'a> GuardedSink<'a> {
    fn new(
        ctx: &'a ScanContext,
        observer: &'a dyn ScanObserver,
        scan_id: &'a str,
        tally: &'a Tally,
    ) -> Self {
        GuardedSink {
            ctx,
            observer,
            scan_id,
            candidates: Vec::new(),
            seen: HashMap::new(),
            rejected_protected: 0,
            issued: 0,
            held_back: Vec::new(),
            moot: Vec::new(),
            tally,
        }
    }

    fn count_into(&self, progress: &mut Progress) {
        self.tally_up();
        let (found, bytes) = *self.tally.lock().unwrap_or_else(|e| e.into_inner());
        progress.candidates_found = found;
        progress.reclaimable_bytes = bytes;
        progress.projects_found = self.ctx.projects_found.load(Ordering::Relaxed);
    }

    /// Bring the running figure up to date. Findings lie inside each other, so
    /// it is worked out from all of them rather than added to.
    fn tally_up(&self) {
        let worth = self.candidates.iter().filter(|c| {
            c.assessment.eligibility != crate::safety::assess::Eligibility::Blocked
                && !crate::results::only_noticed(c)
        });
        *self.tally.lock().unwrap_or_else(|e| e.into_inner()) = (
            self.candidates.len() as u64,
            crate::accounting::union_bytes(worth),
        );
    }

    /// Is this out of bounds, whatever was found there? For a set that is
    /// asked of each part, since the folder they share stays put.
    fn is_out_of_bounds(&self, finding: &Finding, path: &std::path::Path) -> bool {
        let table = &self.ctx.protected;
        let forbidden = |p: &std::path::Path| table.is_protected(p) || table.is_too_shallow(p);
        if finding.target_kind != TargetKind::Set {
            return forbidden(path);
        }
        table.is_protected(path)
            || finding
                .details
                .parts
                .iter()
                .any(|part| forbidden(&paths::normalize(&path.join(&part.rel))))
    }

    /// A finding already here that is an account of the same thing.
    fn same_as(&self, new: &CleanupCandidate) -> Option<usize> {
        self.seen.get(&new.path)?.iter().copied().find(|&index| {
            let old = &self.candidates[index];
            match (&old.details.facts, &new.details.facts) {
                // One folder can hold several sets of parts.
                (Some(a), Some(b)) => a.recogniser == b.recogniser && a.unit == b.unit,
                (None, None) => true,
                _ => old.target_kind != TargetKind::Set && new.target_kind != TargetKind::Set,
            }
        })
    }
}

impl CandidateSink for GuardedSink<'_> {
    fn emit(&mut self, mut finding: Finding) {
        let path = paths::normalize(&finding.path);

        // 1. Nothing protected or structural ever becomes a finding, whatever
        //    the detector believes.
        if self.is_out_of_bounds(&finding, &path) || self.ctx.is_behind_a_link(&path) {
            self.rejected_protected += 1;
            return;
        }

        // 1b. What a tool manages by itself is judged by its own rules or not
        //     at all, never by the size or age of some file inside.
        let recognised = finding.details.facts.is_some();
        if !recognised && self.ctx.protected.kept_by_tool(&path).is_some() {
            self.rejected_protected += 1;
            return;
        }

        // 2. Decisions the user already made.
        if self
            .ctx
            .ignores
            .covers(&path, finding.associated_app.as_deref(), finding.category)
        {
            return;
        }

        // 3. Anything in the user's own territory carries that as evidence,
        //    which raises risk through the normal arithmetic rather than
        //    through a special case.
        if let Some(reason) = self.ctx.protected.sensitivity(&path) {
            let already = finding.self_classified
                || finding
                    .evidence
                    .iter()
                    .any(|e| matches!(e.kind, EvidenceKind::UserContentDetected { .. }));
            if !already {
                finding.evidence.push(ev(EvidenceKind::UserContentDetected {
                    reason: reason.into(),
                }));
            }
        }

        // 3b. Applications. Whatever a detector thought it found, a thing
        //     that is part of an installed application — or a folder holding
        //     one — says so, and the arithmetic below makes sure it is never
        //     proposed as cleanup. This is the net under the Discord incident:
        //     a detector that mistakes an application's own `.exe` for a
        //     finished installer cannot get it into a sweep.
        //     Something recognised by what made it is the exception: a
        //     finished build looks exactly like an application, because it is
        //     one. For those only the places where applications are installed
        //     count.
        let is_dir = finding.target_kind == TargetKind::Directory;
        let install = if recognised {
            self.ctx.installs.reserved(&path)
        } else {
            self.ctx.installation_of(&path, is_dir)
        };
        if finding.category == Category::Caches {
            // A cache is a specific folder an application rebuilds. It may
            // live beside the application; it must never *be* it, or hold it.
            if crate::platform::installations::looks_installed(&path).is_some()
                || self
                    .ctx
                    .installs
                    .contained(&path, crate::platform::installations::CONTAINED_DEPTH)
                    .is_some()
            {
                return;
            }
        } else if let Some(install) = install {
            if !finding
                .evidence
                .iter()
                .any(|e| matches!(e.kind, EvidenceKind::PartOfInstalledApplication { .. }))
            {
                finding
                    .evidence
                    .push(ev(EvidenceKind::PartOfInstalledApplication {
                        app: install.name.clone(),
                        how: install.kind.describe().to_string(),
                    }));
            }
        } else if !recognised
            && self.ctx.is_application_managed(&path)
            && !finding
                .evidence
                .iter()
                .any(|e| matches!(e.kind, EvidenceKind::InsideApplicationData))
        {
            finding
                .evidence
                .push(ev(EvidenceKind::InsideApplicationData));
        }

        // 4. A finding with nothing to say is noise, not a finding.
        if finding.evidence.is_empty() {
            return;
        }

        // Ids come from a counter of their own, never from the list's length:
        // a better-evidenced finding that replaces another below does not grow
        // the list, and an id taken from its length was then handed out twice
        // — so the id a person reviewed could name a different finding.
        self.issued += 1;
        let id = format!("{}-{}", self.scan_id, self.issued - 1);
        finding.path = path;
        let candidate = judged(id, finding, self.ctx.now_unix, self.ctx.began_ns);

        // 5. Something a person already chose to keep, unless there is news.
        if let Some(candidate) = self.asked_before(candidate) {
            self.list(candidate);
        }
    }
}

impl GuardedSink<'_> {
    /// Hold a finding back if it was answered for: the thing itself, or part
    /// of something that was kept as a whole.
    fn asked_before(&mut self, candidate: CleanupCandidate) -> Option<CleanupCandidate> {
        let kept = &self.ctx.ignores.kept;
        if kept.is_empty() {
            return Some(candidate);
        }
        let key = crate::kept::key_of(&candidate);
        if let Some(decision) = kept.iter().find(|k| k.key == key) {
            if decision.answers(&candidate) {
                return None;
            }
            self.moot.push(key);
            return Some(candidate);
        }
        let moving = candidate.moving_paths();
        match kept.iter().find(|k| k.covers(&moving)) {
            Some(decision) => {
                self.held_back.push((decision.key.clone(), candidate));
                None
            }
            None => Some(candidate),
        }
    }

    /// Every detector has had its say. Parts of something whose answer no
    /// longer stands are listed after all, and whatever would take a kept
    /// thing along says so.
    fn settle_decisions(&mut self) {
        for (key, candidate) in std::mem::take(&mut self.held_back) {
            if self.moot.contains(&key) {
                self.list(candidate);
            }
        }
        let standing: Vec<Kept> = self
            .ctx
            .ignores
            .kept
            .iter()
            .filter(|k| !self.moot.contains(&k.key))
            .cloned()
            .collect();
        if standing.is_empty() {
            return;
        }
        for candidate in &mut self.candidates {
            crate::kept::mark(candidate, &standing);
            if !candidate.kept_inside.is_empty() {
                crate::safety::assess::settle(candidate, self.ctx.now_unix);
            }
        }
    }

    fn list(&mut self, mut candidate: CleanupCandidate) {
        // 6. One object, one pile. When two detectors claim the same path the
        //    better-evidenced account wins, so a file is not shown twice.
        if let Some(existing) = self.same_as(&candidate) {
            let incumbent = &self.candidates[existing];
            // Knowing what made something beats any amount of circumstance.
            let known = |c: &CleanupCandidate| c.details.facts.is_some();
            let better = match (known(&candidate), known(incumbent)) {
                (true, false) => true,
                (false, true) => false,
                _ => {
                    candidate.evidence.len() > incumbent.evidence.len()
                        || (candidate.evidence.len() == incumbent.evidence.len()
                            && candidate.confidence > incumbent.confidence)
                }
            };
            if better {
                // The replacement answers to the id already announced for this
                // path, so nothing that heard of it is left holding an id that
                // names nothing — or names something else.
                candidate.id = incumbent.id.clone();
                self.candidates[existing] = candidate;
            }
            return;
        }

        self.seen
            .entry(candidate.path.clone())
            .or_default()
            .push(self.candidates.len());
        self.observer.candidate(&candidate);
        self.candidates.push(candidate);
        // Often enough to watch, seldom enough that thousands of findings do
        // not each add up all the others.
        let count = self.candidates.len();
        if count < 64 || count.is_multiple_of(64) {
            self.tally_up();
        }
    }
}

/// What a detector noticed, as something a person can be asked about. The
/// arithmetic happens here; detectors do not get a vote. `looked_ns` is when
/// the look it comes from began: whatever changes after that is news.
pub(crate) fn judged(
    id: String,
    finding: Finding,
    now_unix: i64,
    looked_ns: i64,
) -> CleanupCandidate {
    let verdict = evidence::weigh(&finding.evidence, finding.base_risk);
    let fingerprint = crate::safety::observe(&finding.path).unwrap_or(StateFingerprint {
        size: finding.size,
        modified_unix: finding.modified_unix,
        is_dir: finding.target_kind == TargetKind::Directory,
        ..Default::default()
    });
    let fingerprint = StateFingerprint {
        taken_ns: Some(looked_ns),
        ..fingerprint
    };
    let mut candidate = CleanupCandidate {
        id,
        detector: finding.detector.to_string(),
        category: finding.category,
        target_kind: finding.target_kind,
        path: finding.path,
        display_name: finding.display_name,
        associated_app: finding.associated_app,
        size: finding.size,
        confidence: verdict.confidence,
        risk: verdict.risk,
        recommended_action: verdict.action,
        evidence: finding.evidence,
        remark: finding.remark,
        modified_unix: finding.modified_unix,
        accessed_unix: finding.accessed_unix,
        created_unix: finding.created_unix,
        group_bytes: crate::model::group_footprint(&finding.group, finding.size),
        group: finding.group,
        fingerprint,
        assessment: Default::default(),
        details: finding.details,
        within: None,
        kept_inside: Vec::new(),
    };
    crate::safety::assess::settle(&mut candidate, now_unix);
    candidate
}

/// What is left to say about something once part of it is not so any more.
pub(crate) fn weighed_again(candidate: &mut CleanupCandidate, now_unix: i64) {
    let verdict = evidence::weigh(&candidate.evidence, candidate.risk);
    candidate.confidence = verdict.confidence;
    candidate.risk = verdict.risk;
    candidate.recommended_action = verdict.action;
    crate::safety::assess::settle(candidate, now_unix);
}

/// Everything a finished scan produced.
pub struct ScanOutcome {
    pub summary: ScanSummary,
    pub candidates: Vec<CleanupCandidate>,
    /// Places outside the scanned folders that findings were made in; see
    /// [`ScanContext::note_outlying`].
    pub outlying: Vec<PathBuf>,
    pub build_folders: Vec<PathBuf>,
    /// Every project that was gone through, whether or not anything in it can
    /// go.
    pub projects: Vec<Project>,
    /// Decisions to keep something that news about it has overtaken.
    pub moot: Vec<String>,
}

/// How many findings there are so far, and what they add up to. Shared with the
/// thread that reports progress, which cannot look into the sink.
type Tally = std::sync::Mutex<(u64, u64)>;

/// Keep the progress line honest while a detector works on its own: show what
/// it is looking at and how many files it has been through.
fn with_progress(
    ctx: &ScanContext,
    observer: &dyn ScanObserver,
    progress: &mut Progress,
    tally: &Tally,
    work: impl FnOnce(&mut Progress),
) {
    let done = AtomicBool::new(false);
    let began = std::time::Instant::now();
    let before = progress.clone();
    std::thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            let mut last = (0, None);
            while !done.load(Ordering::Relaxed) {
                std::thread::park_timeout(PROGRESS_INTERVAL * 2);
                let area = ctx.notes().area.clone();
                let files = ctx.measurements.seen.files.load(Ordering::Relaxed);
                let (found, bytes) = *tally.lock().unwrap_or_else(|e| e.into_inner());
                if done.load(Ordering::Relaxed) || last == (files, area.clone()) {
                    continue;
                }
                observer.progress(&Progress {
                    files_seen: before.files_seen + files,
                    bytes_seen: before.bytes_seen
                        + ctx.measurements.seen.bytes.load(Ordering::Relaxed),
                    candidates_found: found,
                    reclaimable_bytes: bytes,
                    projects_found: ctx.projects_found.load(Ordering::Relaxed),
                    elapsed_ms: before.elapsed_ms + began.elapsed().as_millis() as u64,
                    current_area: area.clone().unwrap_or_else(|| before.current_area.clone()),
                });
                last = (files, area);
            }
        });
        work(progress);
        done.store(true, Ordering::Relaxed);
        watcher.thread().unpark();
    });
}

/// Run a scan to completion, or until cancelled.
///
/// This is synchronous by design: it is called on a blocking worker, and the
/// observer is what makes results incremental. Making it `async` would add
/// ceremony without making any of the underlying filesystem calls yield.
pub fn run(
    scan_id: &str,
    ctx: &ScanContext,
    mut detectors: Vec<Box<dyn Detector>>,
    observer: &dyn ScanObserver,
) -> ScanOutcome {
    let started = std::time::Instant::now();
    let mut hiccups = HiccupSummary::default();
    let mut progress = Progress {
        files_seen: 0,
        bytes_seen: 0,
        candidates_found: 0,
        reclaimable_bytes: 0,
        projects_found: 0,
        elapsed_ms: 0,
        current_area: String::new(),
    };
    let tally = Tally::default();

    observer.phase(Phase::Preparing);
    detectors.retain(|d| d.enabled(ctx));

    let mut sink = GuardedSink::new(ctx, observer, scan_id, &tally);
    let mut cancelled = false;
    let mut directories = DirectoryIndex::with_walk_depth(ctx.options.max_depth);
    let walk_started = std::time::Instant::now();

    // ---- one streaming pass per root -------------------------------------
    //
    // Only the general roots. Project folders are gone through once, by the
    // detector that understands them.
    for why in &ctx.options.left_out {
        ctx.note_incomplete(why.clone());
    }
    for root in ctx.options.roots.iter().chain(&ctx.options.developer_roots) {
        if std::fs::symlink_metadata(root).is_err() {
            ctx.note_incomplete(format!("{} is not there right now", root.display()));
        }
    }
    for root in &roots::deduplicate(ctx.options.roots.clone()) {
        if ctx.cancelled() {
            cancelled = true;
            break;
        }
        let area = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        progress.current_area = area.clone();
        observer.phase(Phase::Rummaging { area: area.clone() });

        let mut last_report = std::time::Instant::now();
        walk::walk(
            root,
            &ctx.protected,
            &WalkOptions {
                max_depth: ctx.options.max_depth,
                report_dirs: true,
            },
            |entry| {
                progress.files_seen += 1;
                progress.bytes_seen += entry.on_disk;

                directories.observe(&entry);
                // Nothing is gained from a file a cloud drive has put away, and
                // no detector may look inside one: that would fetch it.
                if !entry.is_put_away() {
                    for detector in detectors.iter_mut() {
                        detector.observe(&entry, ctx);
                    }
                }

                // Time-based rather than count-based: a progress line that
                // updates fifty times a second is not more informative than
                // one that updates eight times a second, and every update
                // re-renders the window.
                if last_report.elapsed() >= PROGRESS_INTERVAL {
                    last_report = std::time::Instant::now();
                    progress.elapsed_ms = started.elapsed().as_millis() as u64;
                    observer.progress(&progress);
                    if ctx.cancelled() {
                        return Step::Stop;
                    }
                }
                Step::Continue
            },
            |hiccup| hiccups.record(&hiccup),
        );

        observer.progress(&progress);
        if ctx.cancelled() {
            cancelled = true;
            break;
        }
    }

    let walk_ms = walk_started.elapsed().as_millis() as u64;

    // Everything the walk learned about directories, handed to the detectors
    // so none of them has to walk the same tree a second time.
    tracing::debug!(directories = directories.len(), "directory index built");
    ctx.publish_directories(directories);

    // ---- targeted probes --------------------------------------------------
    let probe_started = std::time::Instant::now();
    if !cancelled {
        for detector in detectors.iter_mut() {
            if ctx.cancelled() {
                cancelled = true;
                break;
            }
            observer.phase(Phase::Examining {
                note: detector.rummaging_note().to_string(),
            });
            progress.elapsed_ms = started.elapsed().as_millis() as u64;
            with_progress(ctx, observer, &mut progress, &tally, |progress| {
                detector.probe(ctx, &mut sink);
                sink.count_into(progress);
            });
        }
    }

    let probe_ms = probe_started.elapsed().as_millis() as u64;

    // ---- deferred work and emission ---------------------------------------
    let finish_started = std::time::Instant::now();
    if !cancelled {
        for detector in detectors.iter_mut() {
            if ctx.cancelled() {
                cancelled = true;
                break;
            }
            observer.phase(Phase::Considering {
                note: detector.rummaging_note().to_string(),
            });
            progress.elapsed_ms = started.elapsed().as_millis() as u64;
            with_progress(ctx, observer, &mut progress, &tally, |progress| {
                detector.finish(ctx, &mut sink);
                sink.count_into(progress);
            });
        }
    }

    let finish_ms = finish_started.elapsed().as_millis() as u64;
    sink.settle_decisions();
    let moot = std::mem::take(&mut sink.moot);
    let candidates = sink.candidates;
    progress.candidates_found = candidates.len() as u64;
    if sink.rejected_protected > 0 {
        tracing::debug!(
            rejected = sink.rejected_protected,
            "findings refused by the safety net"
        );
    }

    let reclaimable_bytes = crate::accounting::union_bytes(
        candidates
            .iter()
            .filter(|c| c.assessment.eligibility != crate::safety::assess::Eligibility::Blocked),
    );
    let notes = std::mem::take(&mut *ctx.notes());
    hiccups.add(&notes.hiccups);
    let mut incomplete = notes.incomplete;
    if cancelled {
        incomplete.insert(0, "The scan was stopped before it finished".into());
    }

    let summary = ScanSummary {
        scan_id: scan_id.to_string(),
        files_seen: progress.files_seen + ctx.measurements.seen.files.load(Ordering::Relaxed),
        bytes_seen: progress.bytes_seen + ctx.measurements.seen.bytes.load(Ordering::Relaxed),
        candidates_found: candidates.len() as u64,
        reclaimable_bytes,
        duration_ms: started.elapsed().as_millis() as u64,
        walk_ms,
        probe_ms,
        finish_ms,
        cancelled,
        hiccups,
        incomplete,
    };

    observer.phase(Phase::Finished);
    observer.finished(&summary);

    ScanOutcome {
        summary,
        candidates,
        outlying: roots::deduplicate(notes.outlying),
        build_folders: roots::deduplicate(notes.build_folders),
        projects: notes.projects,
        moot,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Confidence, RecommendedAction};
    use std::sync::Mutex;

    /// Collects everything a scan emitted.
    #[derive(Default)]
    pub struct Recorder {
        pub phases: Mutex<Vec<String>>,
        pub candidates: Mutex<Vec<CleanupCandidate>>,
        pub progress_reports: Mutex<u32>,
    }

    impl ScanObserver for Recorder {
        fn phase(&self, phase: Phase) {
            self.phases.lock().unwrap().push(format!("{phase:?}"));
        }
        fn progress(&self, _p: &Progress) {
            *self.progress_reports.lock().unwrap() += 1;
        }
        fn candidate(&self, c: &CleanupCandidate) {
            self.candidates.lock().unwrap().push(c.clone());
        }
        fn finished(&self, _s: &ScanSummary) {}
    }

    /// A detector that emits whatever it is told to, including things it
    /// should not be allowed to emit.
    struct Puppet {
        findings: Vec<Finding>,
    }

    impl Detector for Puppet {
        fn id(&self) -> &'static str {
            "puppet"
        }
        fn category(&self) -> Category {
            Category::Oddments
        }
        fn rummaging_note(&self) -> &'static str {
            "Doing as it is told"
        }
        fn finish(&mut self, _ctx: &ScanContext, sink: &mut dyn CandidateSink) {
            for finding in self.findings.drain(..) {
                sink.emit(finding);
            }
        }
    }

    fn entry(path: &std::path::Path, size: u64) -> FileEntry {
        FileEntry {
            name: crate::safety::paths::file_name_lower(path),
            ext: crate::safety::paths::extension(path).unwrap_or_default(),
            path: path.to_path_buf(),
            size,
            on_disk: size,
            modified_unix: Some(1_700_000_000),
            accessed_unix: Some(1_700_000_000),
            created_unix: None,
            is_dir: false,
            depth: 2,
            opaque: false,
        }
    }

    struct Harness {
        _tmp: tempfile::TempDir,
        home: PathBuf,
        ctx: ScanContext,
    }

    fn harness_with(ignores: IgnoreSet) -> Harness {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        std::fs::create_dir_all(home.join(".ssh")).unwrap();

        let platform = crate::platform::current();
        let mut ctx = ScanContext::new(
            ScanOptions {
                roots: vec![home.clone()],
                ..Default::default()
            },
            platform,
            ignores,
            Arc::new(AtomicBool::new(false)),
        );
        // Point the safety table at the fixture home rather than the real one.
        ctx.protected = Arc::new(ProtectedPaths::for_home(&home));
        Harness {
            _tmp: tmp,
            home,
            ctx,
        }
    }

    fn harness() -> Harness {
        harness_with(IgnoreSet::default())
    }

    fn run_puppet(h: &Harness, findings: Vec<Finding>) -> (Vec<CleanupCandidate>, Recorder) {
        let recorder = Recorder::default();
        let outcome = run(
            "scan1",
            &h.ctx,
            vec![Box::new(Puppet { findings })],
            &recorder,
        );
        (outcome.candidates, recorder)
    }

    fn large(path: &std::path::Path, because: Vec<EvidenceKind>) -> Finding {
        because.into_iter().fold(
            Finding::new("puppet", Category::Oddments, &entry(path, 100), "it"),
            Finding::with,
        )
    }

    #[test]
    fn a_kept_thing_and_its_parts_come_back_only_with_news() {
        let mut h = harness();
        let whole = h.home.join("Downloads/whole");
        let part = whole.join("part");
        std::fs::create_dir_all(&part).unwrap();
        let old = || vec![EvidenceKind::LargeSize { bytes: 100 }];
        let (first, _) = run_puppet(&h, vec![large(&whole, old())]);
        h.ctx.ignores.kept = vec![Kept::of(&first[0], 1)];

        let around = h.home.join("Downloads");
        let everything = |why: Vec<EvidenceKind>| {
            vec![
                large(&part, old()),
                large(&whole, why),
                large(&around.join("other"), old()),
            ]
        };
        let outcome = |h: &Harness, findings| {
            run(
                "scan2",
                &h.ctx,
                vec![Box::new(Puppet { findings })],
                &SilentObserver,
            )
        };
        let quiet = outcome(&h, everything(old()));
        assert_eq!(quiet.candidates.len(), 1, "{:#?}", quiet.candidates);
        assert!(quiet.moot.is_empty());

        let mut news = old();
        news.push(EvidenceKind::OriginGone {
            what: "its project".into(),
        });
        let loud = outcome(&h, everything(news));
        assert_eq!(loud.candidates.len(), 3);
        assert_eq!(loud.moot.len(), 1, "the decision is asked about again");
    }

    #[test]
    fn what_would_take_a_kept_thing_along_says_so() {
        let mut h = harness();
        let around = h.home.join("Downloads/around");
        let kept = around.join("kept");
        std::fs::create_dir_all(&kept).unwrap();
        let old = || vec![EvidenceKind::LargeSize { bytes: 100 }];
        let (first, _) = run_puppet(&h, vec![large(&kept, old())]);
        h.ctx.ignores.kept = vec![Kept::of(&first[0], 1)];
        let (found, _) = run_puppet(&h, vec![large(&around, old())]);
        assert_eq!(found[0].kept_inside, ["it"]);
        assert!(found[0]
            .assessment
            .cautions
            .iter()
            .any(|c| c.kind == crate::safety::assess::CautionKind::HoldsKept));
    }

    #[test]
    fn the_safety_net_drops_a_protected_path_a_detector_tried_to_emit() {
        let h = harness();
        let key = h.home.join(".ssh/id_ed25519");
        std::fs::write(&key, "PRIVATE").unwrap();

        let finding = Finding::new(
            "puppet",
            Category::Oddments,
            &entry(&key, 100),
            "id_ed25519",
        )
        .with(EvidenceKind::UntouchedFor { days: 900 })
        .risk(Risk::Low);

        let (candidates, _) = run_puppet(&h, vec![finding]);
        assert!(
            candidates.is_empty(),
            "a buggy detector must not be able to surface a protected path"
        );
    }

    #[test]
    fn the_safety_net_drops_structural_folders() {
        let h = harness();
        let finding = Finding::new(
            "puppet",
            Category::Oddments,
            &entry(&h.home.join("Downloads"), 0),
            "Downloads",
        )
        .with(EvidenceKind::UntouchedFor { days: 900 });
        let (candidates, _) = run_puppet(&h, vec![finding]);
        assert!(candidates.is_empty());
    }

    #[test]
    fn detectors_cannot_choose_their_own_confidence_or_action() {
        let h = harness();
        let file = h.home.join("Downloads/thing.dmg");
        std::fs::write(&file, "x").unwrap();

        // Weak evidence, but the detector claims minimal risk.
        let finding = Finding::new(
            "puppet",
            Category::Installers,
            &entry(&file, 1),
            "thing.dmg",
        )
        .with(EvidenceKind::UntouchedFor { days: 10 })
        .risk(Risk::Low);

        let (candidates, _) = run_puppet(&h, vec![finding]);
        let c = &candidates[0];
        assert_eq!(c.confidence, Confidence::Low);
        assert_eq!(c.recommended_action, RecommendedAction::InspectOnly);
    }

    #[test]
    fn a_finding_with_no_evidence_is_not_a_finding() {
        let h = harness();
        let file = h.home.join("Downloads/thing.dmg");
        std::fs::write(&file, "x").unwrap();
        let finding = Finding::new("puppet", Category::Oddments, &entry(&file, 1), "thing.dmg");
        let (candidates, _) = run_puppet(&h, vec![finding]);
        assert!(candidates.is_empty());
    }

    #[test]
    fn ignored_paths_are_never_raised_again() {
        // An ancestor of the finding, rather than the filesystem root: "/" is
        // not an ancestor of anything on Windows, where an absolute path
        // carries a drive prefix, so the ignore silently failed to match
        // there and the finding came through.
        let mut h = harness();
        h.ctx.ignores = IgnoreSet {
            paths: vec![h.home.clone()],
            ..Default::default()
        };
        let file = h.home.join("Downloads/thing.dmg");
        std::fs::write(&file, "x").unwrap();
        let finding = Finding::new(
            "puppet",
            Category::Installers,
            &entry(&file, 1),
            "thing.dmg",
        )
        .with(EvidenceKind::InstallerFormat { ext: "dmg".into() });
        let (candidates, _) = run_puppet(&h, vec![finding]);
        assert!(candidates.is_empty());
    }

    #[test]
    fn an_ignored_category_is_skipped_wholesale() {
        let h = harness_with(IgnoreSet {
            categories: vec![Category::Installers],
            ..Default::default()
        });
        let file = h.home.join("Downloads/thing.dmg");
        std::fs::write(&file, "x").unwrap();
        let finding = Finding::new(
            "puppet",
            Category::Installers,
            &entry(&file, 1),
            "thing.dmg",
        )
        .with(EvidenceKind::InstallerFormat { ext: "dmg".into() });
        let (candidates, _) = run_puppet(&h, vec![finding]);
        assert!(candidates.is_empty());
    }

    #[test]
    fn the_same_path_is_only_ever_in_one_pile() {
        let h = harness();
        let file = h.home.join("Downloads/thing.dmg");
        std::fs::write(&file, "x").unwrap();

        let thin = Finding::new(
            "puppet",
            Category::HeavyStrays,
            &entry(&file, 1),
            "thing.dmg",
        )
        .with(EvidenceKind::LargeSize { bytes: 1 });
        let rich = Finding::new(
            "puppet",
            Category::Installers,
            &entry(&file, 1),
            "thing.dmg",
        )
        .with(EvidenceKind::InstallerFormat { ext: "dmg".into() })
        .with(EvidenceKind::InstalledAppSupersedes {
            app: "Thing".into(),
        })
        .with(EvidenceKind::UntouchedFor { days: 200 });

        let (candidates, _) = run_puppet(&h, vec![thin, rich]);
        assert_eq!(candidates.len(), 1);
        assert_eq!(
            candidates[0].category,
            Category::Installers,
            "the better-evidenced account should win"
        );
    }

    #[test]
    fn findings_in_user_territory_gain_that_as_evidence() {
        let h = harness();
        let desktop = h.home.join("Desktop");
        std::fs::create_dir_all(&desktop).unwrap();
        let file = desktop.join("Screenshot.png");
        std::fs::write(&file, "x").unwrap();

        let finding = Finding::new(
            "puppet",
            Category::Screenshots,
            &entry(&file, 1),
            "Screenshot.png",
        )
        .with(EvidenceKind::ScreenshotNamePattern {
            pattern: "Screenshot".into(),
        })
        .risk(Risk::Low);

        let (candidates, _) = run_puppet(&h, vec![finding]);
        let c = &candidates[0];
        assert!(
            c.evidence
                .iter()
                .any(|e| matches!(e.kind, EvidenceKind::UserContentDetected { .. })),
            "a file on the Desktop should carry that fact as evidence"
        );
        assert_eq!(c.risk, Risk::High);
        assert_eq!(c.recommended_action, RecommendedAction::InspectOnly);
    }

    #[test]
    fn a_cancelled_scan_says_so_and_stops() {
        let h = harness();
        h.ctx.request_cancel();
        let recorder = Recorder::default();
        let outcome = run("scan1", &h.ctx, vec![], &recorder);
        assert!(outcome.summary.cancelled);
        assert!(outcome.candidates.is_empty());
    }

    #[test]
    fn reclaimable_bytes_exclude_inspect_only_findings() {
        let h = harness();
        std::fs::write(h.home.join("Downloads/a.dmg"), "x").unwrap();
        std::fs::write(h.home.join("Downloads/b.zip"), "x").unwrap();

        let actionable = Finding::new(
            "puppet",
            Category::Installers,
            &entry(&h.home.join("Downloads/a.dmg"), 1000),
            "a.dmg",
        )
        .size(1000)
        .risk(Risk::Low)
        .with(EvidenceKind::InstallerFormat { ext: "dmg".into() })
        .with(EvidenceKind::KnownCachePath {
            owner: "Thing".into(),
        })
        .with(EvidenceKind::NoProcessUsingIt);

        let inspect_only = Finding::new(
            "puppet",
            Category::HeavyStrays,
            &entry(&h.home.join("Downloads/b.zip"), 9000),
            "b.zip",
        )
        .size(9000)
        .risk(Risk::High)
        .with(EvidenceKind::LargeSize { bytes: 9000 });

        let (candidates, _) = run_puppet(&h, vec![actionable, inspect_only]);
        assert_eq!(candidates.len(), 2);
        let outcome_bytes: u64 = candidates
            .iter()
            .filter(|c| c.recommended_action != RecommendedAction::InspectOnly)
            .map(|c| c.size)
            .sum();
        assert_eq!(outcome_bytes, 1000);
    }

    #[test]
    fn the_scan_reports_its_phases_in_order() {
        let h = harness();
        let (_, recorder) = run_puppet(&h, vec![]);
        let phases = recorder.phases.lock().unwrap().clone();
        assert!(phases.first().unwrap().contains("Preparing"));
        assert!(phases.last().unwrap().contains("Finished"));
        assert!(phases.iter().any(|p| p.contains("Rummaging")));
    }

    #[test]
    fn an_ignored_app_shields_all_of_its_findings() {
        let h = harness_with(IgnoreSet {
            apps: vec!["old game".into()],
            ..Default::default()
        });
        let file = h.home.join("Downloads/cache.bin");
        std::fs::write(&file, "x").unwrap();
        let finding = Finding::new("puppet", Category::Ghosts, &entry(&file, 1), "cache.bin")
            .app("Old Game")
            .with(EvidenceKind::ApplicationNotInstalled {
                app: "Old Game".into(),
            });
        let (candidates, _) = run_puppet(&h, vec![finding]);
        assert!(candidates.is_empty());
    }
}
