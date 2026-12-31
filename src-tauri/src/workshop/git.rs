//! Reading repositories without running Git.
//!
//! Everything here is read-only and in-process: no `git` binary, no hooks, no
//! configured filters, no network. Before a library is handed a repository its
//! metadata is checked for links and borrowed object stores, so a repository
//! cannot be used to make Scuttle open something elsewhere.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::facts::RepositoryState;
use crate::quarantine::fsx::{self, EntryKind};
use crate::safety::{paths, ProtectedPaths};

/// Manifests and markers are small. Anything bigger is not one.
pub const MARKER_LIMIT: u64 = 8 * 1024 * 1024;
const INDEX_LIMIT: u64 = 256 * 1024 * 1024;
const MAX_TRACKED: usize = 2_000_000;

fn kind_of(path: &Path) -> Option<EntryKind> {
    fsx::identity_of(path).ok().map(|id| id.kind)
}

pub fn real_file(path: &Path) -> bool {
    kind_of(path) == Some(EntryKind::File)
}

pub fn real_dir(path: &Path) -> bool {
    kind_of(path) == Some(EntryKind::Dir)
}

/// Read a small file that is really a file, and really the one that was looked
/// at. `None` for anything else.
pub fn read_marker(path: &Path) -> Option<Vec<u8>> {
    let before = fsx::identity_of(path).ok()?;
    if before.kind != EntryKind::File || before.size > MARKER_LIMIT {
        return None;
    }
    let file = fsx::open_no_follow(path).ok()?;
    if !before.is_same_state(&fsx::identity_of_file(&file, path).ok()?) {
        return None;
    }
    let mut data = Vec::with_capacity(before.size as usize);
    file.take(MARKER_LIMIT + 1).read_to_end(&mut data).ok()?;
    (data.len() as u64 <= MARKER_LIMIT).then_some(data)
}

/// What sits around a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Boundary {
    /// No version control anywhere above it.
    None,
    Git(PathBuf),
    /// Version control Scuttle cannot read, or could not look for.
    Other,
}

/// The nearest repository above `folder`, itself included.
pub fn boundary_of(folder: &Path) -> Boundary {
    for ancestor in folder.ancestors() {
        // Git first: Jujutsu can share a working copy with it, and then Git's
        // index is the readable account of what is tracked.
        for name in [".git", ".jj", ".hg", ".svn"] {
            match std::fs::symlink_metadata(ancestor.join(name)) {
                Ok(_) if name == ".git" => return Boundary::Git(ancestor.to_path_buf()),
                Ok(_) => return Boundary::Other,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotADirectory => {}
                Err(_) => return Boundary::Other,
            }
        }
    }
    Boundary::None
}

/// A linked worktree: a second checkout that shares a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub root: PathBuf,
    /// The checkout the repository lives in.
    pub main: PathBuf,
    /// `.git/worktrees/<name>`.
    pub git_dir: PathBuf,
    pub branch: Option<String>,
    /// Somebody asked Git to keep it.
    pub locked: bool,
}

/// Every linked worktree a repository knows about that is still where it says,
/// and that agrees it belongs to this repository.
pub fn worktrees_of(main: &Path) -> Vec<Worktree> {
    let registry = main.join(".git/worktrees");
    if !real_dir(&main.join(".git")) || !real_dir(&registry) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(&registry) else {
        return Vec::new();
    };
    let mut found: Vec<Worktree> = entries
        .take(4096)
        .flatten()
        .filter_map(|entry| read_worktree(main, &entry.path()))
        .collect();
    found.sort_by(|a, b| a.root.cmp(&b.root));
    found
}

/// The worktree at `root`, if it is one and both sides agree.
pub fn worktree_at(root: &Path) -> Option<Worktree> {
    let git_dir = pointed_git_dir(root)?;
    // `<main>/.git/worktrees/<name>`
    let registry = git_dir.parent()?;
    let dot_git = registry.parent()?;
    if registry.file_name()? != "worktrees" || dot_git.file_name()? != ".git" {
        return None;
    }
    let tree = read_worktree(dot_git.parent()?, &git_dir)?;
    paths::is_within(&tree.root, root).then_some(tree)
}

fn pointed_git_dir(root: &Path) -> Option<PathBuf> {
    let bytes = read_marker(&root.join(".git"))?;
    let text = std::str::from_utf8(&bytes).ok()?.trim();
    let target = Path::new(text.strip_prefix("gitdir:")?.trim());
    Some(paths::normalize(&root.join(target)))
}

fn read_worktree(main: &Path, git_dir: &Path) -> Option<Worktree> {
    if !real_dir(git_dir) {
        return None;
    }
    let bytes = read_marker(&git_dir.join("gitdir"))?;
    let dot_git = Path::new(std::str::from_utf8(&bytes).ok()?.trim());
    let dot_git = paths::normalize(&git_dir.join(dot_git));
    let root = dot_git.parent()?.to_path_buf();
    // It has to point back, or it is a stale record or somebody else's folder.
    let back = pointed_git_dir(&root)?;
    let same =
        paths::folded_components(&resolve(&back)) == paths::folded_components(&resolve(git_dir));
    same.then(|| Worktree {
        branch: branch_in(git_dir),
        locked: std::fs::symlink_metadata(git_dir.join("locked")).is_ok(),
        main: main.to_path_buf(),
        git_dir: git_dir.to_path_buf(),
        root,
    })
}

/// Git writes resolved paths (`/private/var` rather than `/var`), so both
/// sides are compared resolved.
fn resolve(path: &Path) -> PathBuf {
    paths::resolved(path).unwrap_or_else(|| path.to_path_buf())
}

/// The branch checked out, or `None` when no branch is.
pub fn branch_in(git_dir: &Path) -> Option<String> {
    let bytes = read_marker(&git_dir.join("HEAD"))?;
    let text = std::str::from_utf8(&bytes).ok()?.trim();
    text.strip_prefix("ref: refs/heads/").map(str::to_string)
}

/// The folder holding this checkout's own `HEAD` and `index`.
pub fn git_dir_of(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    if real_dir(&dot_git) {
        Some(dot_git)
    } else {
        pointed_git_dir(root).filter(|dir| real_dir(dir))
    }
}

/// When a person or an agent last did something with this checkout: commits,
/// checkouts, resets and merges all leave a line in this log.
pub fn last_activity(root: &Path) -> Option<i64> {
    let log = git_dir_of(root)?.join("logs/HEAD");
    std::fs::symlink_metadata(log)
        .ok()?
        .modified()
        .ok()
        .and_then(crate::clock::unix_seconds)
}

/// A repository opened for questions about what it tracks and ignores.
pub struct Repo {
    root: PathBuf,
    repo: gix::Repository,
    index: gix::worktree::Index,
    /// Folded paths of everything tracked, sorted.
    tracked: Vec<String>,
    /// Folded paths of submodules and of folders left out of a sparse
    /// checkout: whatever is below them is somebody's, but not listed.
    opaque: Vec<String>,
}

impl Repo {
    pub fn open(root: &Path, protected: &ProtectedPaths) -> Option<Repo> {
        if !metadata_is_plain(root, protected) {
            return None;
        }
        let repo = gix::open::Options::isolated()
            .config_overrides(["core.excludesFile=", "core.attributesFile="])
            .open(root)
            .ok()?;
        let workdir = repo.workdir()?.to_path_buf();
        if repo.is_bare() || resolve(&workdir) != resolve(root) {
            return None;
        }
        let index = repo.index_or_empty().ok()?;
        let mut tracked = Vec::new();
        let mut opaque = Vec::new();
        collect(&index, &mut tracked, &mut opaque)?;
        // What the last commit holds counts too: a file removed from the index
        // but still on disk is a deletion nobody has committed yet.
        let unborn = repo.head().ok()?.is_unborn();
        if !unborn {
            let tree = repo.head_tree_id().ok()?;
            let committed = repo.index_from_tree(&tree).ok()?;
            collect(&committed, &mut tracked, &mut opaque)?;
        }
        tracked.sort_unstable();
        tracked.dedup();
        Some(Repo {
            root: root.to_path_buf(),
            repo,
            index,
            tracked,
            opaque,
        })
    }

    /// Does version control hold this, or anything in it?
    pub fn tracks(&self, path: &Path) -> Option<bool> {
        let rel = self.relative(path)?;
        if rel.is_empty() {
            return Some(true);
        }
        let below = format!("{rel}/");
        let at = self.tracked.partition_point(|t| t.as_str() < rel.as_str());
        let direct = self.tracked.get(at).is_some_and(|t| *t == rel);
        let inside = {
            let at = self
                .tracked
                .partition_point(|t| t.as_str() < below.as_str());
            self.tracked.get(at).is_some_and(|t| t.starts_with(&below))
        };
        let covered = self
            .opaque
            .iter()
            .any(|o| paths::is_rel_within(&rel, o) || paths::is_rel_within(o, &rel));
        Some(direct || inside || covered)
    }

    pub fn state_of(&self, path: &Path, is_dir: bool) -> RepositoryState {
        match self.tracks(path) {
            None => return RepositoryState::Unknown,
            Some(true) => return RepositoryState::Tracked,
            Some(false) => {}
        }
        match self.ignores(path, is_dir) {
            None => RepositoryState::Unknown,
            Some(true) => RepositoryState::Ignored,
            Some(false) => RepositoryState::NotIgnored,
        }
    }

    fn ignores(&self, path: &Path, is_dir: bool) -> Option<bool> {
        // An ignore file that is a link could make the library read anything.
        for parent in path
            .ancestors()
            .skip(1)
            .take_while(|p| paths::is_within(p, &self.root))
        {
            match fsx::identity_of(&parent.join(".gitignore")) {
                Ok(id) if id.kind != EntryKind::File || id.size > MARKER_LIMIT => return None,
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return None,
                _ => {}
            }
        }
        let mode = if is_dir {
            gix::index::entry::Mode::DIR
        } else {
            gix::index::entry::Mode::FILE
        };
        let relative = path.strip_prefix(&self.root).ok()?;
        let mut stack = self
            .repo
            .excludes(&self.index, None, Default::default())
            .ok()?;
        let excluded = stack.at_path(relative, Some(mode)).ok()?.is_excluded();
        Some(excluded)
    }

    fn relative(&self, path: &Path) -> Option<String> {
        let rel = path.strip_prefix(&self.root).ok()?;
        Some(fold_rel(rel))
    }

    /// Files that differ from what Git last recorded, or that it has never
    /// heard of. `None` when that could not be worked out.
    ///
    /// Compared by size and time first and by content only when those differ,
    /// using plain bytes: configured filters are programs, and Scuttle does
    /// not run them. A difference that is only line endings therefore counts
    /// as a change, which errs towards somebody's work.
    pub fn unsaved_work(
        &self,
        protected: &ProtectedPaths,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<Unsaved> {
        let mut unsaved = Unsaved::default();
        for (seen, entry) in self.index.entries().iter().enumerate() {
            if seen.is_multiple_of(256) && cancelled() {
                return None;
            }
            if entry.mode == gix::index::entry::Mode::COMMIT
                || entry.mode == gix::index::entry::Mode::DIR
                || entry
                    .flags
                    .contains(gix::index::entry::Flags::SKIP_WORKTREE)
            {
                continue;
            }
            let rel = gix::path::from_bstr(entry.path(&self.index)).ok()?;
            let path = self.root.join(rel);
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                unsaved.changed += 1;
                continue;
            };
            if u64::from(entry.stat.size) == meta.len()
                && meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .is_some_and(|d| d.as_secs() == u64::from(entry.stat.mtime.secs))
            {
                continue;
            }
            if !self.matches_index(&path, &meta, entry)? {
                unsaved.changed += 1;
            }
        }
        let mut walk = walkdir::WalkDir::new(&self.root)
            .follow_links(false)
            .same_file_system(true)
            .into_iter();
        let mut seen = 0usize;
        while let Some(next) = walk.next() {
            seen += 1;
            if seen > MAX_TRACKED || (seen.is_multiple_of(256) && cancelled()) {
                return None;
            }
            let entry = next.ok()?;
            if entry.depth() == 0 {
                continue;
            }
            let path = entry.path();
            let is_dir = entry.file_type().is_dir();
            if entry.file_name() == ".git" {
                if is_dir {
                    walk.skip_current_dir();
                }
                continue;
            }
            if self.tracks(path)? {
                continue;
            }
            if self.ignores(path, is_dir)? {
                if is_dir {
                    walk.skip_current_dir();
                }
                continue;
            }
            if !is_dir {
                let lower = entry.file_name().to_string_lossy().to_lowercase();
                if !crate::scanning::measure::is_bystander(&lower) {
                    unsaved.untracked += 1;
                }
            } else if protected.is_protected(path) {
                return None;
            }
        }
        Some(unsaved)
    }

    fn matches_index(
        &self,
        path: &Path,
        meta: &std::fs::Metadata,
        entry: &gix::index::Entry,
    ) -> Option<bool> {
        let bytes = if meta.is_symlink() {
            let target = std::fs::read_link(path).ok()?;
            gix::path::into_bstr(target).ok()?.into_owned().into()
        } else if meta.len() <= MARKER_LIMIT * 8 {
            std::fs::read(path).ok()?
        } else {
            return Some(false);
        };
        let id = gix::objs::compute_hash(self.repo.object_hash(), gix::objs::Kind::Blob, &bytes);
        Some(id.ok()? == entry.id)
    }
}

/// Work in a checkout that exists nowhere else.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Unsaved {
    pub changed: usize,
    pub untracked: usize,
}

impl Unsaved {
    pub fn any(&self) -> bool {
        self.changed + self.untracked > 0
    }
}

fn fold_rel(rel: &Path) -> String {
    let mut out = String::new();
    for part in rel.components() {
        if let std::path::Component::Normal(name) = part {
            if !out.is_empty() {
                out.push('/');
            }
            out.push_str(&paths::fold(name));
        }
    }
    out
}

fn collect(
    state: &gix::index::State,
    tracked: &mut Vec<String>,
    opaque: &mut Vec<String>,
) -> Option<()> {
    if state.entries().len() > MAX_TRACKED {
        return None;
    }
    for entry in state.entries() {
        // A tracked name this platform cannot spell could be anywhere.
        let name = gix::path::from_bstr(entry.path(state)).ok()?;
        let folded = fold_rel(&name);
        if entry.mode == gix::index::entry::Mode::COMMIT
            || entry.mode == gix::index::entry::Mode::DIR
        {
            opaque.push(folded);
        } else {
            tracked.push(folded);
        }
    }
    Some(())
}

/// Reject repositories whose metadata reaches somewhere else: links, borrowed
/// object stores, or a `.git` file pointing into a protected place.
fn metadata_is_plain(root: &Path, protected: &ProtectedPaths) -> bool {
    fn plain_folder(dir: &Path, protected: &ProtectedPaths) -> bool {
        let base = paths::link_check_base(dir, Some(protected.home()));
        paths::first_link_below(dir, &base).is_none()
            && real_dir(dir)
            && protected
                .rule_for(dir)
                .is_none_or(|rule| rule.name == "Repository internals")
    }
    let Some(git_dir) = git_dir_of(root) else {
        return false;
    };
    let mut common = git_dir.clone();
    match read_marker(&git_dir.join("commondir")) {
        Some(bytes) => {
            let Ok(text) = std::str::from_utf8(&bytes) else {
                return false;
            };
            common = paths::normalize(&git_dir.join(text.trim()));
        }
        None if std::fs::symlink_metadata(git_dir.join("commondir")).is_ok() => return false,
        None => {}
    }
    if !plain_folder(&git_dir, protected) || !plain_folder(&common, protected) {
        return false;
    }
    let small_enough = |path: PathBuf, limit: u64| match fsx::identity_of(&path) {
        Ok(id) => id.kind == EntryKind::File && id.size <= limit,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    if !small_enough(git_dir.join("HEAD"), MARKER_LIMIT)
        || !small_enough(git_dir.join("index"), INDEX_LIMIT)
        || !small_enough(common.join("config"), MARKER_LIMIT)
        || !small_enough(common.join("packed-refs"), INDEX_LIMIT)
        || !small_enough(common.join("info/exclude"), MARKER_LIMIT)
    {
        return false;
    }
    let objects = common.join("objects");
    if !real_dir(&objects)
        || std::fs::symlink_metadata(objects.join("info/alternates")).is_ok()
        || std::fs::symlink_metadata(objects.join("info/http-alternates")).is_ok()
    {
        return false;
    }
    // Folders that hold objects and refs have to be folders. The files in them
    // are checked by their own hashes when they are read.
    [objects, common.join("refs"), common.join("refs/heads")]
        .iter()
        .all(|dir| match std::fs::read_dir(dir) {
            Ok(entries) => entries
                .take(100_000)
                .flatten()
                .all(|e| e.file_type().is_ok_and(|t| !t.is_symlink())),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        })
}

/// Repositories opened so far. Live checks start with an empty one.
#[derive(Default)]
pub struct Repos(HashMap<PathBuf, Option<std::rc::Rc<Repo>>>);

impl Repos {
    pub fn open(&mut self, root: &Path, protected: &ProtectedPaths) -> Option<std::rc::Rc<Repo>> {
        self.0
            .entry(root.to_path_buf())
            .or_insert_with(|| Repo::open(root, protected).map(std::rc::Rc::new))
            .clone()
    }
}
