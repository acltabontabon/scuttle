//! One careful look at a folder, shared by everything that needs to know
//! about it.
//!
//! A build folder can hold a million files. Asking "how big is it", "when was
//! it last written", "is anything in here protected" and "is it still what I
//! saw before" used to be four walks; here they are one, spread over a few
//! threads, and its answer is kept for every folder near the top of the tree.
//! A detector that wants to talk about `target/debug/incremental` separately
//! from `target` asks the same [`Tree`] twice.
//!
//! Three different sizes come out of it, because they answer different
//! questions:
//!
//! * **logical** — what the files say their length is;
//! * **allocated** — what the disk has set aside for them, which is less for
//!   sparse, compressed and cloud-only files;
//! * **reclaimable** — what removing this folder would give back. A file with
//!   another name somewhere else keeps its space, so it counts here only when
//!   every one of its names is inside.
//!
//! Links are never followed and other filesystems are never entered.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::error::{Hiccup, HiccupKind};
use crate::quarantine::fsx::{self, EntryKind, Shared, Stat};
use crate::safety::ProtectedPaths;

/// Folders this close to the root keep totals of their own.
pub const DETAIL_DEPTH: usize = 6;
/// Beyond this a tree is reported as measured in part.
const MAX_ENTRIES: u64 = 20_000_000;
const MAX_DEPTH: usize = 128;
/// Names worth keeping when something protected is found inside.
const MAX_GUARDED: usize = 12;
/// A file and the folder it lands in are dated one after the other, and some
/// drives only count in steps of two seconds.
const LITTERING_NS: i64 = 2_000_000_000;

/// Is this one of the files an operating system drops into any folder a person
/// looks at, or, as `._name`, beside every file on a drive that cannot keep
/// what macOS wants to note about it? Nobody put them there, so opening a
/// build folder in Finder must not make the build look recent or lived in.
pub fn is_bystander(name_lower: &str) -> bool {
    matches!(
        name_lower,
        ".ds_store" | ".localized" | "thumbs.db" | "desktop.ini" | "icon\r"
    ) || name_lower.starts_with("._")
}

pub type Cancel<'a> = &'a (dyn Fn() -> bool + Sync);

/// How hard to look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    /// A person is waiting.
    Foreground,
    /// Nobody is; stay out of the way.
    Background,
}

/// Something the protected table names, found inside a measured folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guarded {
    pub rule: String,
    pub rel: String,
}

/// What one folder holds, everything beneath it included.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    pub files: u64,
    pub dirs: u64,
    pub logical: u64,
    pub allocated: u64,
    pub reclaimable: u64,
    /// The most recent change to any file inside.
    pub newest_unix: Option<i64>,
    /// When anything inside was last written, added or taken away. What the
    /// system leaves in a folder somebody looks at is none of that.
    pub changed_ns: Option<i64>,
    /// Names, sizes and times of everything inside, folded into one value.
    /// Two readings that agree mean nothing was added, removed or rewritten.
    pub digest: String,
    /// Files whose contents are only in the cloud.
    pub placeholders: u64,
    /// False when some of it could not be read, so every figure is a floor.
    pub complete: bool,
}

impl Totals {
    /// Whole days since anything inside was written.
    pub fn idle_days(&self, now_unix: i64) -> Option<i64> {
        self.newest_unix
            .filter(|newest| *newest <= now_unix)
            .map(|newest| (now_unix - newest) / crate::clock::DAY)
    }
}

/// A measured folder and the folders near the top of it.
#[derive(Debug, Clone)]
pub struct Tree {
    pub root: PathBuf,
    nodes: BTreeMap<String, Totals>,
    guarded: Vec<Guarded>,
    /// Files that hold somebody's work by the look of their names.
    work: Vec<String>,
    /// Whatever could not be read.
    pub trouble: Vec<Hiccup>,
    /// It ended before everything was seen: told to stop, too deep, or far too
    /// much of it.
    pub cut_short: bool,
}

/// What is reported as guarded where another drive is mounted in a folder.
#[cfg(unix)]
const MOUNTED: &str = "a mounted drive";

/// Local databases, and the documents people make in applications. No build
/// tool writes these, so one in a build folder is worth a second look.
pub fn may_be_work(name_lower: &str) -> bool {
    const ENDINGS: [&str; 33] = [
        "sqlite", "sqlite3", "db3", "duckdb", "realm", "doc", "docx", "odt", "pages", "xls",
        "xlsx", "numbers", "ppt", "pptx", "psd", "psb", "ai", "sketch", "fig", "indd", "aep",
        "prproj", "blend", "blend1", "kra", "xcf", "max", "ma", "mb", "c4d", "logicx", "als",
        "flp",
    ];
    name_lower
        .rsplit_once('.')
        .is_some_and(|(_, ending)| ENDINGS.contains(&ending))
}

impl Tree {
    /// Totals for the whole tree.
    pub fn total(&self) -> &Totals {
        // The root node always exists.
        &self.nodes[""]
    }

    /// Totals for one folder inside, given as `debug/incremental`.
    pub fn at(&self, rel: &str) -> Option<&Totals> {
        self.nodes.get(rel)
    }

    /// The direct child folders of `rel`, with their totals.
    pub fn children<'a>(&'a self, rel: &'a str) -> impl Iterator<Item = (&'a str, &'a Totals)> {
        let prefix = if rel.is_empty() {
            String::new()
        } else {
            format!("{rel}/")
        };
        self.nodes
            .range(prefix.clone()..)
            .take_while({
                let prefix = prefix.clone();
                move |(name, _)| name.starts_with(&prefix)
            })
            .filter(move |(name, _)| {
                !name.is_empty() && name.len() > prefix.len() && !name[prefix.len()..].contains('/')
            })
            .map(|(name, totals)| (name.as_str(), totals))
    }

    /// The first file inside `rel` that may be somebody's work.
    pub fn work(&self, rel: &str) -> Option<&str> {
        self.work
            .iter()
            .find(|found| rel.is_empty() || crate::safety::paths::is_rel_within(found, rel))
            .map(String::as_str)
    }

    /// Protected things found inside `rel`.
    pub fn guarded(&self, rel: &str) -> impl Iterator<Item = &Guarded> {
        let rel = rel.to_string();
        self.guarded
            .iter()
            .filter(move |g| rel.is_empty() || crate::safety::paths::is_rel_within(&g.rel, &rel))
    }
}

/// Totals for a single file, so it can stand beside folders.
pub fn file_totals(path: &Path, meta: &std::fs::Metadata) -> Totals {
    let logical = meta.logical();
    let allocated = fsx::allocated(path, meta);
    let shared = fsx::shared(path, meta).is_some();
    let mtime = meta.modified_ns();
    Totals {
        files: 1,
        dirs: 0,
        logical,
        allocated,
        reclaimable: if shared { 0 } else { allocated },
        newest_unix: mtime.map(whole_seconds),
        changed_ns: mtime,
        digest: format!(
            "{:032x}",
            fold(
                b"",
                path.file_name().unwrap_or_default().as_encoded_bytes(),
                logical,
                mtime.unwrap_or(0)
            )
        ),
        placeholders: u64::from(meta.is_placeholder()),
        complete: true,
    }
}

/// Folders measured during one scan or one check, each of them once.
#[derive(Default)]
pub struct Measurements {
    trees: Mutex<HashMap<PathBuf, Arc<Tree>>>,
    /// Rises while a folder is being measured, so a long one can be seen to
    /// make progress.
    pub seen: Seen,
}

/// Files looked at so far and what they add up to.
#[derive(Debug, Default)]
pub struct Seen {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
}

impl Measurements {
    pub fn tree(
        &self,
        root: &Path,
        protected: &ProtectedPaths,
        effort: Effort,
        cancel: Cancel<'_>,
    ) -> Arc<Tree> {
        if let Some(known) = self.trees.lock().ok().and_then(|t| t.get(root).cloned()) {
            return known;
        }
        let reading = Reading {
            effort,
            seen: Some(&self.seen),
            cancel,
            without: None,
        };
        let tree = Arc::new(measure_with(root, protected, reading));
        if let Ok(mut trees) = self.trees.lock() {
            trees.insert(root.to_path_buf(), tree.clone());
        }
        tree
    }
}

/// What a folder holds directly, before anything is added up.
///
/// None of this is kept for the next scan. A file that is written over does not
/// change the date of the folder it is in, so an old record of a folder that
/// looks untouched could call a build idle that ran this morning.
struct DirRecord {
    rel: String,
    files: u64,
    logical: u64,
    allocated: u64,
    newest_unix: Option<i64>,
    changed_ns: Option<i64>,
    digest: u128,
    placeholders: u64,
    /// Files here whose data other files, or other names, stand for as well,
    /// and what it occupies.
    shared: Vec<(Shared, u64)>,
    complete: bool,
}

/// How to go about one reading.
struct Reading<'a> {
    effort: Effort,
    seen: Option<&'a Seen>,
    cancel: Cancel<'a>,
    /// Left out: somebody measured these already, or they are not part of it.
    without: Option<&'a HashSet<PathBuf>>,
}

struct Walk<'a> {
    protected: &'a ProtectedPaths,
    reading: Reading<'a>,
    #[cfg(unix)]
    device: u64,
    entries: AtomicU64,
    stopped: AtomicBool,
    records: Mutex<Vec<DirRecord>>,
    guarded: Mutex<Vec<Guarded>>,
    work: Mutex<Vec<String>>,
    trouble: Mutex<Vec<Hiccup>>,
}

/// Measure `root`. Never fails: whatever could not be read is reported as
/// incomplete.
pub fn measure(
    root: &Path,
    protected: &ProtectedPaths,
    effort: Effort,
    cancel: Cancel<'_>,
) -> Tree {
    let reading = Reading {
        effort,
        seen: None,
        cancel,
        without: None,
    };
    measure_with(root, protected, reading)
}

/// What a folder holds besides `without`. Only for adding up: what is in there
/// is not looked at for anything that has to stay, so nothing may be moved on
/// the strength of it.
pub fn measure_the_rest(
    root: &Path,
    without: &HashSet<PathBuf>,
    effort: Effort,
    cancel: Cancel<'_>,
) -> Totals {
    let reading = Reading {
        effort,
        seen: None,
        cancel,
        without: Some(without),
    };
    measure_with(root, &ProtectedPaths::without_rules(), reading)
        .total()
        .clone()
}

fn measure_with(root: &Path, protected: &ProtectedPaths, reading: Reading<'_>) -> Tree {
    let root_meta = std::fs::symlink_metadata(root);
    let readable = root_meta
        .as_ref()
        .is_ok_and(|meta| meta.kind() == EntryKind::Dir);
    let walk = Walk {
        protected,
        reading,
        #[cfg(unix)]
        device: root_meta.as_ref().map(|m| m.device_inode().0).unwrap_or(0),
        entries: AtomicU64::new(0),
        stopped: AtomicBool::new(false),
        records: Mutex::new(Vec::new()),
        guarded: Mutex::new(Vec::new()),
        work: Mutex::new(Vec::new()),
        trouble: Mutex::new(Vec::new()),
    };
    if readable {
        pool(walk.reading.effort).scope(|scope| {
            let dated = root_meta.as_ref().ok().and_then(Stat::modified_ns);
            walk.visit(scope, root.to_path_buf(), String::new(), dated, 0)
        });
    } else {
        walk.note(HiccupKind::Unreadable, root);
    }

    let stopped = walk.stopped.load(Ordering::Relaxed) || !readable;
    let records = walk.records.into_inner().unwrap_or_default();
    let mut guarded = walk.guarded.into_inner().unwrap_or_default();
    guarded.extend(
        protected
            .places_inside(root)
            .into_iter()
            .map(|(rule, rel)| Guarded {
                rule: rule.to_string(),
                rel,
            }),
    );
    guarded.sort_by(|a, b| a.rel.cmp(&b.rel));
    let mut work = walk.work.into_inner().unwrap_or_default();
    work.sort_unstable();
    Tree {
        root: root.to_path_buf(),
        nodes: roll_up(&records, stopped),
        guarded,
        work,
        trouble: walk.trouble.into_inner().unwrap_or_default(),
        cut_short: stopped,
    }
}

/// Threads for reading directories. Metadata reads overlap well up to a
/// handful and then only add contention, and a background look has no business
/// using more than one.
pub(crate) fn pool(effort: Effort) -> &'static rayon::ThreadPool {
    static FOREGROUND: OnceLock<rayon::ThreadPool> = OnceLock::new();
    static BACKGROUND: OnceLock<rayon::ThreadPool> = OnceLock::new();
    let build = |threads: usize, name: &'static str| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(move |i| format!("{name}-{i}"))
            .build()
            .expect("a thread pool for reading folders")
    };
    match effort {
        Effort::Foreground => FOREGROUND.get_or_init(|| {
            let cores = std::thread::available_parallelism().map_or(4, usize::from);
            build(cores.clamp(2, 8), "scuttle-measure")
        }),
        Effort::Background => BACKGROUND.get_or_init(|| build(1, "scuttle-measure-quiet")),
    }
}

impl<'a> Walk<'a> {
    fn note(&self, kind: HiccupKind, path: &Path) {
        if let Ok(mut trouble) = self.trouble.lock() {
            trouble.push(Hiccup::new(kind, path));
        }
    }

    fn note_work(&self, rel: &str, name: &str) {
        if let Ok(mut work) = self.work.lock() {
            if work.len() < MAX_GUARDED {
                work.push(if rel.is_empty() {
                    name.to_string()
                } else {
                    format!("{rel}/{name}")
                });
            }
        }
    }

    fn should_stop(&self) -> bool {
        if self.stopped.load(Ordering::Relaxed) {
            return true;
        }
        let stop = (self.reading.cancel)() || self.entries.load(Ordering::Relaxed) >= MAX_ENTRIES;
        if stop {
            self.stopped.store(true, Ordering::Relaxed);
        }
        stop
    }

    /// Read one folder. `dated` is when a name in it last came or went.
    fn visit<'s>(
        &'s self,
        scope: &rayon::Scope<'s>,
        path: PathBuf,
        rel: String,
        dated: Option<i64>,
        depth: usize,
    ) {
        if self.should_stop() {
            return;
        }
        // On Windows the date came from the listing of the folder around this
        // one, which hears late that something was taken out of here.
        #[cfg(windows)]
        let dated = std::fs::symlink_metadata(&path)
            .ok()
            .and_then(|meta| meta.modified_ns())
            .or(dated);
        let mut record = DirRecord {
            files: 0,
            logical: 0,
            allocated: 0,
            newest_unix: None,
            changed_ns: None,
            digest: fold(rel.as_bytes(), b"/", 0, 0),
            placeholders: 0,
            shared: Vec::new(),
            complete: true,
            rel,
        };
        let entries = match std::fs::read_dir(&path) {
            Ok(entries) => entries,
            Err(error) => {
                self.note(hiccup_kind(&error), &path);
                record.complete = false;
                if let Ok(mut records) = self.records.lock() {
                    records.push(record);
                }
                return;
            }
        };

        // A date far ahead comes from a wrong clock, not from what happened
        // here.
        let latest = crate::clock::now_ns().saturating_add(crate::clock::DAY * 1_000_000_000);
        let plausible = |ns: &i64| *ns <= latest;
        let mut littered = None;
        let mut arrived = None;
        let mut seen = 0u64;
        for entry in entries {
            seen += 1;
            if seen.is_multiple_of(512) && self.should_stop() {
                record.complete = false;
                break;
            }
            let Ok(entry) = entry else {
                record.complete = false;
                continue;
            };
            if let Some(without) = self.reading.without {
                if without.contains(&entry.path()) {
                    continue;
                }
            }
            let name = entry.file_name();
            // Does not follow a link at the end of the path.
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                // Deleted while we were looking: not trouble, just gone.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    self.note(hiccup_kind(&error), &entry.path());
                    record.complete = false;
                    continue;
                }
            };
            let lower = name.to_string_lossy().to_lowercase();
            if !is_bystander(&lower) {
                // New contents set both dates; a new name or place, only one.
                let noted = meta.noted_ns();
                arrived = arrived.max(noted.filter(|at| Some(*at) > meta.modified_ns()));
            } else if !lower.starts_with("._") {
                // Those come with a file that has a name of its own.
                littered = littered.max(meta.modified_ns());
            }
            if let Some(rule) = self.protected.name_rule(&lower) {
                self.guard(rule, &record.rel, &name.to_string_lossy());
                // Whatever a protected folder holds is not ours to add up.
                if meta.kind() == EntryKind::Dir {
                    record.complete = false;
                    continue;
                }
            }
            match meta.kind() {
                EntryKind::Dir => {
                    #[cfg(unix)]
                    if meta.device_inode().0 != self.device {
                        // Not part of this folder, yet it would go wherever
                        // the folder goes.
                        self.guard(MOUNTED, &record.rel, &name.to_string_lossy());
                        record.complete = false;
                        continue;
                    }
                    self.enter(scope, &path, &record.rel, &name, meta.modified_ns(), depth);
                }
                EntryKind::File => {
                    if may_be_work(&lower) {
                        self.note_work(&record.rel, &name.to_string_lossy());
                    }
                    let logical = meta.logical();
                    let at = entry.path();
                    let allocated = fsx::allocated(&at, &meta);
                    record.files += 1;
                    record.logical += logical;
                    record.placeholders += u64::from(meta.is_placeholder());
                    match fsx::shared(&at, &meta) {
                        Some(shared) => record.shared.push((shared, allocated)),
                        None => record.allocated += allocated,
                    }
                    if !is_bystander(&lower) {
                        let mtime = meta.modified_ns();
                        record.newest_unix = record.newest_unix.max(mtime.map(whole_seconds));
                        record.changed_ns = record.changed_ns.max(mtime.filter(plausible));
                        record.digest = record.digest.wrapping_add(fold(
                            record.rel.as_bytes(),
                            name.as_encoded_bytes(),
                            logical,
                            mtime.unwrap_or(0),
                        ));
                    }
                }
                EntryKind::Link | EntryKind::Other => {
                    record.digest = record.digest.wrapping_add(fold(
                        record.rel.as_bytes(),
                        name.as_encoded_bytes(),
                        u64::MAX,
                        0,
                    ));
                }
            }
        }
        // When the folder's own date may say no more than that the system put a
        // file of its own here, everything else is asked when it came.
        let by_the_system = littered
            .zip(dated)
            .is_some_and(|(left, dated)| left.saturating_add(LITTERING_NS) >= dated);
        let dated = if by_the_system { arrived } else { dated };
        record.changed_ns = record.changed_ns.max(dated.filter(plausible));

        self.entries.fetch_add(seen, Ordering::Relaxed);
        if let Some(seen) = self.reading.seen {
            seen.files.fetch_add(record.files, Ordering::Relaxed);
            seen.bytes.fetch_add(record.logical, Ordering::Relaxed);
        }
        if let Ok(mut records) = self.records.lock() {
            records.push(record);
        }
    }

    /// Queue a child folder.
    fn enter<'s>(
        &'s self,
        scope: &rayon::Scope<'s>,
        parent: &Path,
        parent_rel: &str,
        name: &OsStr,
        dated: Option<i64>,
        depth: usize,
    ) {
        let path = parent.join(name);
        let label = name.to_string_lossy();
        let rel = if parent_rel.is_empty() {
            label.into_owned()
        } else {
            format!("{parent_rel}/{label}")
        };
        if depth + 1 >= MAX_DEPTH {
            self.note(HiccupKind::TooDeep, &path);
            self.stopped.store(true, Ordering::Relaxed);
            return;
        }
        scope.spawn(move |scope| self.visit(scope, path, rel, dated, depth + 1));
    }

    fn guard(&self, rule: &str, dir: &str, name: &str) {
        let Ok(mut guarded) = self.guarded.lock() else {
            return;
        };
        if guarded.len() < MAX_GUARDED {
            guarded.push(Guarded {
                rule: rule.to_string(),
                rel: if dir.is_empty() {
                    name.to_string()
                } else {
                    format!("{dir}/{name}")
                },
            });
        }
    }
}

fn hiccup_kind(error: &std::io::Error) -> HiccupKind {
    match error.kind() {
        std::io::ErrorKind::PermissionDenied => HiccupKind::PermissionDenied,
        std::io::ErrorKind::NotFound => HiccupKind::Vanished,
        _ => HiccupKind::Unreadable,
    }
}

fn whole_seconds(ns: i64) -> i64 {
    ns.div_euclid(1_000_000_000)
}

/// One entry's contribution to a digest. Contributions are added together, so
/// the order threads finish in does not matter.
fn fold(dir: &[u8], name: &[u8], size: u64, mtime_ns: i64) -> u128 {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&(dir.len() as u64).to_le_bytes());
    hasher.update(dir);
    hasher.update(name);
    hasher.update(&size.to_le_bytes());
    hasher.update(&mtime_ns.to_le_bytes());
    let mut first = [0u8; 16];
    first.copy_from_slice(&hasher.finalize().as_bytes()[..16]);
    u128::from_le_bytes(first)
}

/// The part of `rel` that has totals of its own.
fn detail_of(rel: &str) -> &str {
    match rel.match_indices('/').nth(DETAIL_DEPTH - 1) {
        Some((at, _)) => &rel[..at],
        None => rel,
    }
}

fn parent_of(rel: &str) -> Option<&str> {
    if rel.is_empty() {
        None
    } else {
        Some(rel.rsplit_once('/').map_or("", |(parent, _)| parent))
    }
}

/// The deepest folder containing both.
fn common<'r>(a: &'r str, b: &str) -> &'r str {
    let mut end = 0;
    let mut position = 0;
    let mut others = b.split('/');
    for part in a.split('/') {
        if others.next() != Some(part) {
            break;
        }
        position += part.len();
        end = position;
        position += 1;
    }
    &a[..end]
}

#[derive(Default)]
struct Sum {
    files: u64,
    dirs: u64,
    logical: u64,
    /// Space nothing else shares.
    own: u64,
    /// Space shared between files, credited to the folder holding them all.
    credited: u64,
    /// Space shared between files that are not all inside.
    elsewhere: u64,
    newest_unix: Option<i64>,
    changed_ns: Option<i64>,
    digest: u128,
    placeholders: u64,
    complete: bool,
}

fn roll_up(records: &[DirRecord], stopped: bool) -> BTreeMap<String, Totals> {
    let mut sums: BTreeMap<String, Sum> = BTreeMap::new();
    let whole = || Sum {
        complete: true,
        ..Default::default()
    };
    sums.insert(String::new(), whole());

    struct Data {
        among: u64,
        seen: u64,
        allocated: u64,
        at: String,
    }
    let mut data: HashMap<(u64, u64), Data> = HashMap::new();

    for record in records {
        let node = detail_of(&record.rel);
        let sum = sums.entry(node.to_string()).or_insert_with(whole);
        sum.files += record.files;
        sum.dirs += 1;
        sum.logical += record.logical;
        sum.own += record.allocated;
        sum.newest_unix = sum.newest_unix.max(record.newest_unix);
        sum.changed_ns = sum.changed_ns.max(record.changed_ns);
        sum.digest = sum.digest.wrapping_add(record.digest);
        sum.placeholders += record.placeholders;
        sum.complete &= record.complete;
        for (shared, allocated) in &record.shared {
            data.entry((shared.volume, shared.data))
                .and_modify(|d| {
                    d.seen += 1;
                    d.at = common(&d.at, node).to_string();
                })
                .or_insert_with(|| Data {
                    among: shared.among,
                    seen: 1,
                    allocated: *allocated,
                    at: node.to_string(),
                });
        }
    }
    for data in data.into_values() {
        let sum = sums.entry(data.at).or_insert_with(whole);
        if data.seen >= data.among {
            sum.credited += data.allocated;
        } else {
            sum.elsewhere += data.allocated;
        }
    }

    // Deepest first, so a parent has heard from all of its children before it
    // reports to its own.
    let mut order: Vec<String> = sums.keys().cloned().collect();
    order.sort_by_key(|rel| {
        std::cmp::Reverse(if rel.is_empty() {
            0
        } else {
            rel.matches('/').count() + 1
        })
    });
    let mut totals = BTreeMap::new();
    for rel in order {
        let Some(sum) = sums.remove(&rel) else {
            continue;
        };
        if let Some(parent) = parent_of(&rel) {
            let above = sums.entry(parent.to_string()).or_insert_with(whole);
            above.files += sum.files;
            above.dirs += sum.dirs;
            above.logical += sum.logical;
            above.own += sum.own;
            above.credited += sum.credited;
            above.elsewhere += sum.elsewhere;
            above.newest_unix = above.newest_unix.max(sum.newest_unix);
            above.changed_ns = above.changed_ns.max(sum.changed_ns);
            above.digest = above.digest.wrapping_add(sum.digest);
            above.placeholders += sum.placeholders;
            above.complete &= sum.complete;
        }
        let reclaimable = sum.own + sum.credited;
        totals.insert(
            rel,
            Totals {
                files: sum.files,
                dirs: sum.dirs,
                logical: sum.logical,
                allocated: reclaimable + sum.elsewhere,
                reclaimable,
                newest_unix: sum.newest_unix,
                changed_ns: sum.changed_ns,
                digest: format!("{:032x}", sum.digest),
                placeholders: sum.placeholders,
                complete: sum.complete && !stopped,
            },
        );
    }
    totals
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::test_support::{a_moment, set_mtime};
    use std::fs;
    use std::time::{Duration, SystemTime};

    fn table() -> ProtectedPaths {
        ProtectedPaths::for_home("/nobody-lives-here")
    }

    fn write(root: &Path, rel: &str, bytes: usize) -> PathBuf {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![b'x'; bytes]).unwrap();
        path
    }

    fn look(root: &Path) -> Tree {
        measure(root, &table(), Effort::Foreground, &|| false)
    }

    #[test]
    fn folders_near_the_top_keep_totals_of_their_own() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "debug/incremental/app-1/s-1/a.o", 9_000);
        write(tmp.path(), "debug/incremental/app-2/s-1/a.o", 5_000);
        write(tmp.path(), "debug/app", 1_000);
        write(tmp.path(), "release/app", 2_000);

        let tree = look(tmp.path());
        assert_eq!(tree.total().logical, 17_000);
        assert_eq!(tree.at("debug").unwrap().logical, 15_000);
        assert_eq!(tree.at("debug/incremental").unwrap().logical, 14_000);
        assert_eq!(tree.at("debug/incremental/app-2").unwrap().files, 1);
        let children: Vec<&str> = tree.children("debug/incremental").map(|c| c.0).collect();
        assert_eq!(
            children,
            ["debug/incremental/app-1", "debug/incremental/app-2"]
        );
        let top: Vec<&str> = tree.children("").map(|c| c.0).collect();
        assert_eq!(top, ["debug", "release"]);
        assert!(tree.total().complete);
    }

    #[test]
    fn anything_below_the_detail_limit_is_counted_in_its_nearest_folder() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "1/2/3/4/5/6/7/8/deep", 4_000);
        let tree = look(tmp.path());
        assert_eq!(tree.at("1/2/3/4/5/6").unwrap().logical, 4_000);
        assert!(tree.at("1/2/3/4/5/6/7").is_none());
        assert_eq!(tree.total().logical, 4_000);
    }

    #[cfg(unix)]
    #[test]
    fn a_hard_linked_file_is_counted_once_and_only_where_all_its_names_are() {
        let tmp = tempfile::tempdir().unwrap();
        let first = write(tmp.path(), "target/debug/deps/app-1", 64 * 1024);
        fs::hard_link(&first, tmp.path().join("target/debug/app")).unwrap();
        let tree = look(&tmp.path().join("target"));
        let debug = tree.at("debug").unwrap();
        assert_eq!(debug.logical, 128 * 1024, "both names have a length");
        assert_eq!(debug.reclaimable, 64 * 1024, "but there is one file");
        assert_eq!(
            tree.at("debug/deps").unwrap().reclaimable,
            0,
            "removing one name alone frees nothing"
        );
        assert_eq!(tree.total().allocated, 64 * 1024);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_with_a_name_outside_the_folder_frees_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let store = write(tmp.path(), "store/pkg.js", 64 * 1024);
        fs::create_dir_all(tmp.path().join("app/node_modules")).unwrap();
        fs::hard_link(&store, tmp.path().join("app/node_modules/pkg.js")).unwrap();
        let tree = look(&tmp.path().join("app/node_modules"));
        assert_eq!(tree.total().logical, 64 * 1024);
        assert_eq!(tree.total().allocated, 64 * 1024);
        assert_eq!(tree.total().reclaimable, 0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_clone_is_counted_once_and_frees_nothing_while_another_is_left() {
        let tmp = tempfile::tempdir().unwrap();
        // The standard library clones on macOS. So does Cargo when it puts a
        // finished program where people look for it, and so do pnpm, Bun and uv
        // when they fill a project's folder from their stores.
        let program = write(tmp.path(), "target/debug/deps/app-1", 64 * 1024);
        fs::copy(&program, tmp.path().join("target/debug/app")).unwrap();
        let tree = look(&tmp.path().join("target"));
        let debug = tree.at("debug").unwrap();
        assert_eq!(debug.logical, 128 * 1024);
        assert_eq!(debug.reclaimable, 64 * 1024);
        assert_eq!(tree.at("debug/deps").unwrap().reclaimable, 0);

        let stored = write(tmp.path(), "store/pkg.js", 64 * 1024);
        fs::create_dir_all(tmp.path().join("app/node_modules")).unwrap();
        let installed = tmp.path().join("app/node_modules/pkg.js");
        fs::copy(&stored, &installed).unwrap();
        let tree = look(&tmp.path().join("app/node_modules"));
        assert_eq!(tree.total().allocated, 64 * 1024);
        assert_eq!(tree.total().reclaimable, 0);

        fs::remove_file(&stored).unwrap();
        let tree = look(&tmp.path().join("app/node_modules"));
        assert_eq!(tree.total().reclaimable, 64 * 1024, "the last one left");
    }

    #[cfg(unix)]
    #[test]
    fn a_sparse_file_is_worth_what_it_occupies() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("disk.img");
        fs::File::create(&path)
            .unwrap()
            .set_len(256 * 1024 * 1024)
            .unwrap();
        let tree = look(tmp.path());
        assert_eq!(tree.total().logical, 256 * 1024 * 1024);
        assert!(tree.total().reclaimable < 1024 * 1024);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_neither_followed_nor_measured() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "outside/precious.bin", 50_000);
        write(tmp.path(), "build/out.o", 1_000);
        std::os::unix::fs::symlink(tmp.path().join("outside"), tmp.path().join("build/link"))
            .unwrap();
        let tree = look(&tmp.path().join("build"));
        assert_eq!(tree.total().logical, 1_000);
        assert!(tree.at("link").is_none());

        // Pointed at a link, it does not look through it either.
        let tree = look(&tmp.path().join("build/link"));
        assert_eq!(tree.total().logical, 0);
        assert!(!tree.total().complete);
    }

    #[test]
    fn any_change_inside_changes_the_digest_and_browsing_does_not() {
        let tmp = tempfile::tempdir().unwrap();
        let file = write(tmp.path(), "a/b/c.o", 1_000);
        let before = look(tmp.path()).total().digest.clone();
        assert_eq!(look(tmp.path()).total().digest, before);

        write(tmp.path(), "a/.DS_Store", 6_000);
        // What macOS writes beside a file on a drive formatted for Windows.
        write(tmp.path(), "a/b/._c.o", 4_096);
        assert_eq!(look(tmp.path()).total().digest, before, "Finder was here");

        let later = SystemTime::now() + Duration::from_secs(5);
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let touched = look(tmp.path()).total().digest.clone();
        assert_ne!(touched, before, "same size, different time");

        write(tmp.path(), "a/new.o", 0);
        assert_ne!(look(tmp.path()).total().digest, touched);
    }

    #[test]
    fn protected_names_inside_are_reported_with_where_they_are() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "debug/build/ssl/out/server.pem", 10);
        write(tmp.path(), "vendor/thing/.git/config", 10);
        let tree = look(tmp.path());
        let all: Vec<&str> = tree.guarded("").map(|g| g.rel.as_str()).collect();
        assert_eq!(all, ["debug/build/ssl/out/server.pem", "vendor/thing/.git"]);
        assert_eq!(tree.guarded("debug").count(), 1);
        assert!(tree.at("debug").unwrap().complete);
        assert!(
            !tree.at("vendor").unwrap().complete,
            "a repository is not read"
        );
    }

    #[test]
    fn stopping_leaves_a_floor_rather_than_a_total() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "a/b.o", 1_000);
        let tree = measure(tmp.path(), &table(), Effort::Background, &|| true);
        assert!(!tree.total().complete && tree.cut_short);
        let missing = look(&tmp.path().join("not-there"));
        assert!(!missing.total().complete && missing.cut_short);
        assert_eq!(missing.total().files, 0);
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_corner_only_makes_its_own_branch_partial() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "open/a.o", 1_000);
        write(tmp.path(), "shut/inner/b.o", 1_000);
        let shut = tmp.path().join("shut/inner");
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap();
        let tree = look(tmp.path());
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).unwrap();
        // Root can read anything, so there is nothing to assert there.
        if tree.trouble.is_empty() {
            return;
        }
        assert!(tree.at("open").unwrap().complete);
        assert!(!tree.at("shut").unwrap().complete);
        assert!(!tree.total().complete);
    }

    /// Whether anything happened in here since then.
    fn changed_since(root: &Path, then: i64) -> bool {
        look(root).total().changed_ns.is_some_and(|at| at > then)
    }

    /// A folder nobody touched for a long time, and the moment it was seen.
    fn an_old_folder(root: &Path) -> i64 {
        write(root, "a/b/c.o", 1_000);
        write(root, "a/b/d.o", 1_000);
        write(root, "e.o", 1_000);
        for rel in ["a/b/c.o", "a/b/d.o", "e.o", "a/b", "a", ""] {
            set_mtime(&root.join(rel), 1_600_000_000);
        }
        a_moment();
        let then = crate::clock::now_ns();
        assert!(!changed_since(root, then), "nothing happened yet");
        a_moment();
        then
    }

    #[test]
    fn whatever_comes_goes_or_is_written_deep_inside_shows() {
        type Change = fn(&Path);
        let changes: [(&str, Change); 6] = [
            ("written over", |root| {
                fs::write(root.join("a/b/c.o"), "new").unwrap();
            }),
            ("added", |root| {
                fs::write(root.join("a/b/new.o"), "new").unwrap();
            }),
            ("an empty folder", |root| {
                fs::create_dir(root.join("a/b/new")).unwrap();
            }),
            ("taken away", |root| {
                fs::remove_file(root.join("a/b/d.o")).unwrap();
            }),
            ("renamed", |root| {
                fs::rename(root.join("a/b/d.o"), root.join("a/b/z.o")).unwrap();
            }),
            ("moved in with its old date", |root| {
                let old = root.with_extension("letter");
                fs::write(&old, "dear").unwrap();
                set_mtime(&old, 1_500_000_000);
                fs::rename(&old, root.join("a/b/letter")).unwrap();
            }),
        ];
        for (what, change) in changes {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("folder");
            let then = an_old_folder(&root);
            change(&root);
            assert!(changed_since(&root, then), "{what}");
        }
    }

    #[test]
    fn browsing_a_folder_does_not_change_it() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("folder");
        let then = an_old_folder(&root);
        write(&root, ".DS_Store", 6_000);
        write(&root, "a/b/.DS_Store", 6_000);
        assert!(!changed_since(&root, then));

        // Nor does it hide what else happened there.
        #[cfg(unix)]
        {
            let old = write(tmp.path(), "letter", 10);
            set_mtime(&old, 1_500_000_000);
            fs::rename(&old, root.join("a/b/letter")).unwrap();
            assert!(changed_since(&root, then));
        }
    }

    #[test]
    fn a_date_from_a_wrong_clock_is_no_news() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("folder");
        write(&root, "a/late.o", 1_000);
        set_mtime(&root.join("a/late.o"), 4_000_000_000);
        an_old_folder(&root);
    }

    #[test]
    fn the_common_folder_is_found_by_component() {
        assert_eq!(common("debug/deps", "debug"), "debug");
        assert_eq!(common("debug/deps", "debug/dep"), "debug");
        assert_eq!(common("a/b", "c/d"), "");
        assert_eq!(common("", "a"), "");
        assert_eq!(common("a/b", "a/b"), "a/b");
    }
}
