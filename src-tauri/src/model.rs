//! The vocabulary Scuttle thinks in.
//!
//! Everything the UI renders about a finding originates here. The frontend
//! never decides what a thing *is*, only how it looks.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::evidence::Evidence;
use crate::safety::assess::Assessment;

/// The piles Scuttle empties its pockets into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// Files belonging to software that is no longer installed.
    Ghosts,
    /// Screenshots, especially the twenty near-identical ones.
    Screenshots,
    /// Installers whose job is finished.
    Installers,
    /// Large files worth a look. Not junk. Just large.
    HeavyStrays,
    /// Byte-identical duplicates.
    Copies,
    /// Caches Scuttle actually knows the owner of.
    Caches,
    /// What compilers and bundlers wrote for a project.
    DeveloperDebris,
    /// Installed dependencies, package caches and tool caches.
    DevCaches,
    /// What coding agents leave behind.
    AgentLeftovers,
    /// Generated output of game projects and engines.
    GameDev,
    /// What launchers and games left after a game was removed.
    Games,
    /// Logs, crash dumps, half-finished downloads and unpacking folders.
    Temporary,
    /// Things Scuttle noticed but cannot confidently name.
    Oddments,
}

impl Category {
    pub const ALL: [Category; 13] = [
        Category::Ghosts,
        Category::Screenshots,
        Category::Installers,
        Category::HeavyStrays,
        Category::Copies,
        Category::Caches,
        Category::DeveloperDebris,
        Category::DevCaches,
        Category::AgentLeftovers,
        Category::GameDev,
        Category::Games,
        Category::Temporary,
        Category::Oddments,
    ];

    pub fn slug(&self) -> &'static str {
        match self {
            Category::Ghosts => "ghosts",
            Category::Screenshots => "screenshots",
            Category::Installers => "installers",
            Category::HeavyStrays => "heavy_strays",
            Category::Copies => "copies",
            Category::Caches => "caches",
            Category::DeveloperDebris => "developer_debris",
            Category::DevCaches => "dev_caches",
            Category::AgentLeftovers => "agent_leftovers",
            Category::GameDev => "game_dev",
            Category::Games => "games",
            Category::Temporary => "temporary",
            Category::Oddments => "oddments",
        }
    }

    pub fn from_slug(s: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.slug() == s)
    }

    /// Display name. Lives in the core so every surface agrees.
    pub fn title(&self) -> &'static str {
        match self {
            Category::Ghosts => "Application leftovers",
            Category::Screenshots => "Screenshots",
            Category::Installers => "Installers and archives",
            Category::HeavyStrays => "Large files",
            Category::Copies => "Duplicates",
            Category::Caches => "Application caches",
            Category::DeveloperDebris => "Developer artifacts",
            Category::DevCaches => "Development caches",
            Category::AgentLeftovers => "AI agent leftovers",
            Category::GameDev => "Game development",
            Category::Games => "Uninstalled games",
            Category::Temporary => "Temporary files",
            Category::Oddments => "Unclassified files",
        }
    }
}

/// How sure Scuttle is about its *classification*. Deliberately coarse: fake
/// precision ("83.742%") is a tell of software that is guessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

impl Confidence {
    /// Internal weighted scoring is fine; it just never reaches the user as a
    /// number.
    pub fn from_score(score: i32) -> Confidence {
        if score >= 70 {
            Confidence::High
        } else if score >= 35 {
            Confidence::Medium
        } else {
            Confidence::Low
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Confidence::Low => "Low",
            Confidence::Medium => "Medium",
            Confidence::High => "High",
        }
    }
}

/// What it would cost the user if Scuttle were wrong. Orthogonal to
/// confidence: Scuttle can be *certain* a 40 GB archive is old and still have
/// no business recommending its removal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// Regenerated automatically, or provably disposable.
    Low,
    /// Costs a download or a re-export to get back.
    Moderate,
    /// May be irreplaceable user content.
    High,
    /// Scuttle will not act on this at all.
    Protected,
}

impl Risk {
    pub fn label(&self) -> &'static str {
        match self {
            Risk::Low => "Low",
            Risk::Moderate => "Moderate",
            Risk::High => "High",
            Risk::Protected => "Protected",
        }
    }

    pub fn raise_to(&mut self, other: Risk) {
        if other > *self {
            *self = other;
        }
    }
}

/// What Scuttle suggests. Never what Scuttle does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecommendedAction {
    /// Confident and cheap to be wrong about.
    Quarantine,
    /// Worth your eyes. Scuttle has no opinion strong enough to act on.
    Review,
    /// Surfaced for awareness only. Cleanup is not suggested.
    InspectOnly,
}

/// Whether the candidate points at a file or a whole directory. Directories
/// get materially more caution everywhere downstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    File,
    Directory,
    /// Several things below one folder, listed in [`Details::parts`]. The
    /// folder itself holds more than Scuttle recognised and never moves.
    Set,
}

/// One piece of a [`TargetKind::Set`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    /// Below the candidate's path, with `/` between names.
    pub rel: String,
    pub is_dir: bool,
    pub size: u64,
}

/// What a thing costs once it is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cleanup {
    /// Nothing uses it any more.
    Obsolete,
    /// It only makes later work faster, and fills up again by itself.
    Cache,
    /// The next build starts from the beginning.
    Rebuild,
    /// It has to be fetched from the internet again.
    Download,
}

/// Three sizes that are easy to confuse; see `scanning::measure`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disk {
    pub logical: u64,
    pub allocated: u64,
    pub reclaimable: u64,
    /// Some of it could not be read, so each figure is a floor.
    pub partial: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OriginKind {
    Project,
    Worktree,
    Application,
    Game,
    Tool,
    Folder,
}

/// The project, game, application or tool a finding belongs to, so related
/// findings can be shown, sorted and set aside together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub kind: OriginKind,
    pub name: String,
    pub path: Option<PathBuf>,
    /// "Rust and Bevy project", "Worktree of silakbo, on fix-audio".
    pub detail: Option<String>,
    /// Is it still being worked on? `None` when that means nothing here.
    pub active: Option<bool>,
    pub last_active_unix: Option<i64>,
}

/// What newer detectors know beyond the basics. Kept together so a finding
/// from an older version simply has none of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Details {
    /// Its name within its origin: "Debug build" rather than "silakbo debug
    /// build".
    pub label: Option<String>,
    pub origin: Option<Origin>,
    pub disk: Option<Disk>,
    pub cleanup: Option<Cleanup>,
    /// What happens next time, in one sentence.
    pub cost: Option<String>,
    pub parts: Vec<Part>,
    /// What has to be true again before a build folder may move.
    pub facts: Option<Box<crate::workshop::Facts>>,
    /// The newer copy that makes this one unnecessary, for as long as it is
    /// there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newer: Option<Box<GroupMember>>,
}

/// One more file in a group finding (duplicates, screenshot bursts). Members
/// are siblings, not children: Scuttle never presumes which copy is the
/// disposable one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupMember {
    pub path: PathBuf,
    pub size: u64,
    pub modified_unix: Option<i64>,
    /// Set by the core when it has a defensible opinion about which member is
    /// the obvious keeper (e.g. the newest of an identical set). Advisory.
    pub suggested_keep: bool,
}

/// A thing Scuttle dragged out from under the filesystem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupCandidate {
    /// Stable within a scan. The frontend addresses findings by this and never
    /// by path.
    pub id: String,
    pub detector: String,
    pub category: Category,
    pub target_kind: TargetKind,
    pub path: PathBuf,
    /// Human-facing name. Often the file name; sometimes the application it
    /// belonged to.
    pub display_name: String,
    /// The application, game or tool this appears to belong to, if known.
    pub associated_app: Option<String>,
    /// Bytes Scuttle believes would be reclaimed. For groups this is the sum
    /// of the redundant members, not the whole group — five identical files
    /// report four of them.
    pub size: u64,
    /// The whole footprint this finding covers: every member of a group, or
    /// simply `size` for a single thing.
    ///
    /// Kept apart from `size` because the two answer different questions, and
    /// showing either one for both is how a screen ends up claiming you can
    /// free space you cannot. Derived from `group` rather than stored, so it
    /// cannot drift out of step with it.
    #[serde(default)]
    pub group_bytes: u64,
    pub confidence: Confidence,
    pub risk: Risk,
    pub recommended_action: RecommendedAction,
    pub evidence: Vec<Evidence>,
    /// One restrained line of Scuttle. Generated by the core from the same
    /// evidence the user can read.
    pub remark: Option<String>,
    pub modified_unix: Option<i64>,
    pub accessed_unix: Option<i64>,
    pub created_unix: Option<i64>,
    /// Sibling files for group findings. Empty for singular findings.
    pub group: Vec<GroupMember>,
    /// Snapshot of file state at scan time, used to detect staleness later.
    pub fingerprint: StateFingerprint,
    /// Confidence, impact and eligibility, kept apart. Derived from the
    /// evidence whenever a candidate is built or loaded; the gate derives it
    /// again rather than trusting this copy.
    #[serde(default)]
    pub assessment: Assessment,
    #[serde(default)]
    pub details: Details,
    /// Another finding that already includes all of this one. Worked out from
    /// the paths whenever findings are listed together, never stored.
    #[serde(default)]
    pub within: Option<String>,
    /// Things a person chose to keep that would move along with this one.
    /// Filled in from their decisions whenever a finding is read.
    #[serde(default)]
    pub kept_inside: Vec<String>,
}

/// The whole footprint a finding covers.
///
/// One rule, applied wherever a candidate is built — from a scan or from the
/// database — so the two can never disagree. A group is worth the sum of its
/// members; anything else is worth its own size.
pub fn group_footprint(group: &[GroupMember], size: u64) -> u64 {
    if group.len() > 1 {
        group.iter().map(|m| m.size).sum()
    } else {
        size
    }
}

/// Enough of the file's state to notice if the world moved underneath us.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateFingerprint {
    pub size: u64,
    pub modified_unix: Option<i64>,
    pub is_dir: bool,
    /// When this was noted. Anything written, added or taken away inside a
    /// folder after that is news. `None` for what an earlier version found.
    #[serde(default)]
    pub taken_ns: Option<i64>,
}

impl CleanupCandidate {
    pub fn size_human(&self) -> String {
        format!(
            "{}{}",
            if self.size_is_floor() {
                "at least "
            } else {
                ""
            },
            human_bytes(self.size)
        )
    }

    /// Could only part of it be measured?
    pub fn size_is_floor(&self) -> bool {
        self.details.disk.is_some_and(|d| d.partial)
    }

    /// The folders and files that would actually move. For anything but a
    /// set, that is the candidate's own path.
    pub fn moving_paths(&self) -> Vec<PathBuf> {
        if self.target_kind == TargetKind::Set {
            self.details
                .parts
                .iter()
                .map(|part| self.path.join(&part.rel))
                .collect()
        } else {
            vec![self.path.clone()]
        }
    }

    /// A shared folder whose *contents* are what get cleaned: a cache root
    /// that some other program owns and recreates, like the temp directory or
    /// a graphics shader cache.
    ///
    /// The folder itself is never the thing that moves. It is reviewed as a
    /// set of files, and only those files go — see `scanning::snapshot`.
    pub fn is_shared_contents(&self) -> bool {
        self.category == Category::Caches && self.target_kind == TargetKind::Directory
    }

    /// Found by something that can be asked again: before it moves, the same
    /// rules run over the same place and have to reach the same answer. The
    /// newer categories are always handled this way, so one without the facts
    /// to repeat (an old finding, or a damaged one) is never acted on.
    pub fn is_recognised(&self) -> bool {
        self.details.facts.is_some()
            || matches!(
                self.category,
                Category::DeveloperDebris
                    | Category::DevCaches
                    | Category::AgentLeftovers
                    | Category::GameDev
                    | Category::Games
                    | Category::Temporary
            )
    }
}

/// A finding with nothing remarkable about it, for tests to change.
#[cfg(test)]
pub mod testing {
    use super::*;

    pub fn candidate(id: &str, path: impl Into<PathBuf>) -> CleanupCandidate {
        let path = path.into();
        CleanupCandidate {
            id: id.to_string(),
            detector: "test".into(),
            category: Category::Oddments,
            target_kind: TargetKind::File,
            display_name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path,
            associated_app: None,
            size: 1,
            group_bytes: 1,
            confidence: Confidence::High,
            risk: Risk::Low,
            recommended_action: RecommendedAction::Quarantine,
            evidence: Vec::new(),
            remark: None,
            modified_unix: None,
            accessed_unix: None,
            created_unix: None,
            group: Vec::new(),
            fingerprint: StateFingerprint::default(),
            assessment: Assessment::default(),
            details: Details::default(),
            within: None,
            kept_inside: Vec::new(),
        }
    }
}

/// Bytes, phrased the way a person would say them.
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else if value >= 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confidence_thresholds_are_coarse_on_purpose() {
        assert_eq!(Confidence::from_score(100), Confidence::High);
        assert_eq!(Confidence::from_score(70), Confidence::High);
        assert_eq!(Confidence::from_score(69), Confidence::Medium);
        assert_eq!(Confidence::from_score(35), Confidence::Medium);
        assert_eq!(Confidence::from_score(34), Confidence::Low);
        assert_eq!(Confidence::from_score(-40), Confidence::Low);
    }

    #[test]
    fn risk_only_ever_goes_up() {
        let mut r = Risk::Low;
        r.raise_to(Risk::High);
        assert_eq!(r, Risk::High);
        r.raise_to(Risk::Low);
        assert_eq!(r, Risk::High, "risk must never be quietly downgraded");
        r.raise_to(Risk::Protected);
        assert_eq!(r, Risk::Protected);
    }

    #[test]
    fn bytes_read_like_a_person_wrote_them() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(999), "999 B");
        assert_eq!(human_bytes(1024), "1.00 KB");
        assert_eq!(human_bytes(1024 * 1024 * 6 + 1024 * 200), "6.20 MB");
        assert_eq!(human_bytes(1024u64.pow(3) * 318), "318 GB");
    }

    #[test]
    fn category_slugs_round_trip() {
        for c in Category::ALL {
            assert_eq!(Category::from_slug(c.slug()), Some(c));
        }
        assert_eq!(Category::from_slug("nonsense"), None);
    }
}
