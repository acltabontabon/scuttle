//! Evidence, and the arithmetic that turns it into a verdict.
//!
//! Two rules govern this module:
//!
//! 1. Every user-visible sentence about *why* a finding exists is generated
//!    here, from structured data. Detection logic never hides inside a UI
//!    string.
//! 2. Confidence and risk are computed from the same evidence list the user
//!    can read. There is no second, secret score.

use serde::{Deserialize, Serialize};

use crate::model::{human_bytes, Confidence, RecommendedAction, Risk};

/// The specific observations Scuttle is allowed to make. Adding a detector
/// usually means adding a variant here rather than inventing prose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EvidenceKind {
    /// The owning application could not be found on this machine.
    ApplicationNotInstalled { app: String },
    /// The owning application *is* installed — a strong argument to leave
    /// its data alone. Used for application data, never for installers.
    ApplicationInstalled { app: String },
    /// The thing this installer installs is already installed. The same
    /// observation as [`EvidenceKind::ApplicationInstalled`], but pointing the
    /// opposite way: here it argues *for* cleanup, and carries no risk floor,
    /// because throwing away a used installer costs a download at worst.
    InstalledAppSupersedes { app: String },
    /// A game library (Steam, Epic, ...) has no manifest for this title.
    GameNotInLibrary { app: String, library: String },
    /// Nothing has read or written this in a while.
    UntouchedFor { days: u32 },
    /// Something touched this recently. Negative signal.
    RecentlyTouched { days: u32 },
    /// The path matches a cache location Scuttle has a specific rule for.
    KnownCachePath { owner: String },
    /// The directory name or bundle id matches a known application id.
    MatchesApplicationId { id: String },
    /// Content that looks authored rather than generated. Strong negative.
    UserContentDetected { reason: String },
    /// Save games, profiles or mods live in here. Strong negative.
    SaveDataDetected { reason: String },
    /// Byte-identical copies exist elsewhere.
    ExactDuplicate { copies: u32 },
    /// Visually near-identical images in the same burst.
    NearDuplicateImage { group_size: u32 },
    /// A newer installer for the same product is sitting next to it.
    NewerInstallerPresent { newer: String },
    /// Every file in an archive is also right beside it, unpacked.
    AlreadyUnpacked { files: u32 },
    /// The file extension is an installer format on this platform.
    InstallerFormat { ext: String },
    /// Filename matches a platform screenshot convention.
    ScreenshotNamePattern { pattern: String },
    /// The file sits in a folder the screenshot tool actually writes to.
    InKnownScreenshotFolder { folder: String },
    /// Dimensions match a known display size.
    ScreenshotDimensions { width: u32, height: u32 },
    /// Big enough to be worth mentioning on its own.
    LargeSize { bytes: u64 },
    /// The owning tool recreates this on next use.
    RegeneratedOnDemand { owner: String },
    /// Contents look machine-generated (shader caches, blobs, logs).
    GeneratedContent { reason: String },
    /// A build directory with a project manifest beside it.
    BuildOutputOfProject { manifest: String },
    /// How Scuttle 0.2 and earlier recorded build folders. Still readable so
    /// old findings and Drawer records load; it no longer proves anything.
    DeveloperArtifact { state: serde_json::Value },
    /// A build tool or engine left proof that it made this.
    GeneratedBy { tool: String, proof: String },
    /// What it was made from is still there, so it can be made again.
    RebuildableFrom { source: String },
    /// Version control has been told to leave this out.
    IgnoredByGit,
    /// It is inside a repository that does not mention it either way.
    NotIgnoredByGit,
    /// There is a repository around it that Scuttle could not read.
    RepositoryUnreadable,
    /// Something in here is under version control.
    TrackedFiles,
    /// Whole days since anything in it was written.
    NotWrittenFor { days: u32 },
    /// Still part of current work.
    WrittenRecently { days: u32 },
    /// Something newer has taken its place.
    Superseded { by: String },
    /// What it belonged to no longer exists.
    OriginGone { what: String },
    /// The project is in active use; its output is judged on its own.
    ProjectActive { days: u32 },
    /// The project is in active use and needs this to run at all.
    NeededByProject { days: u32 },
    /// Nobody has worked on the project for a while.
    ProjectQuiet { days: u32 },
    /// Whether a tool is using it could not be established.
    ActivityUnknown,
    /// An editor has the project open and will rebuild what it misses.
    OpenIn { by: String },
    /// It can be made again, at a price worth knowing beforehand.
    ExpensiveToRemake { what: String },
    /// Things beside it that Scuttle did not recognise and is leaving alone.
    LeftAlone { what: String },
    /// Finished work, not scaffolding: installers, packages, exported games.
    FinishedOutput { what: String },
    /// A document or database among the output.
    HoldsWork { what: String },
    /// It is in a folder that exists for files nobody keeps.
    MeantToBeTemporary { place: String },
    /// Getting it back needs the internet.
    NeedsDownload { what: String },
    /// Its contents may not be possible to fetch again.
    MayNotDownload { why: String },
    /// Interrupted work nothing will pick up again.
    Interrupted { what: String },
    /// Shown so a person knows it is there; Scuttle never moves it.
    ForYouToDecide { why: String },
    /// The project was worked on recently. Negative for developer debris.
    ProjectRecentlyActive { days: u32 },
    /// A version control directory is at or above this path.
    InsideRepository,
    /// A rule in the protected-path table matched.
    ProtectedByRule { rule: String },
    /// Scuttle could not work out what this is.
    Unclassified { reason: String },
    /// A running process holds this open, or its owner is running.
    InUse { by: String },
    /// Nothing appears to reference it.
    NoProcessUsingIt,
    /// Part of an installed or portable application, recognised by its
    /// structure. Moving it breaks the application; it is never a leftover.
    PartOfInstalledApplication { app: String, how: String },
    /// Inside a folder an application keeps for itself (`%LOCALAPPDATA%`,
    /// `~/Library/Application Support`). Not proof of anything either way,
    /// but a reason not to presume it is the user's to discard.
    InsideApplicationData,
    /// The operating system recorded that this arrived from the internet.
    DownloadedFromInternet,
    /// The file name reads like an installer ("Setup", "Installer").
    NamedLikeInstaller,
}

impl EvidenceKind {
    /// What it is filed under: `ORIGIN_GONE`.
    pub fn name(&self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| Some(v.get("kind")?.as_str()?.to_string()))
            .unwrap_or_default()
    }

    /// True for observations that come true by themselves if nobody does
    /// anything, and for plain size. Neither is news about a thing.
    pub fn is_about_time(&self) -> bool {
        matches!(
            self,
            EvidenceKind::UntouchedFor { .. }
                | EvidenceKind::NotWrittenFor { .. }
                | EvidenceKind::ProjectQuiet { .. }
                | EvidenceKind::LargeSize { .. }
                | EvidenceKind::NoProcessUsingIt
        )
    }
}

/// A single observation, with its arithmetic already resolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub kind: EvidenceKind,
    /// The sentence the UI shows. Generated here.
    pub summary: String,
    /// Positive argues for cleanup, negative argues against.
    pub weight: i32,
    /// True when this evidence argues *against* acting. The UI marks these
    /// differently instead of hiding them.
    pub negative: bool,
    /// Evidence can raise risk but never lower it.
    pub risk_floor: Option<Risk>,
}

impl Evidence {
    pub fn new(kind: EvidenceKind) -> Evidence {
        let (summary, weight, risk_floor) = describe(&kind);
        Evidence {
            kind,
            summary,
            weight,
            negative: weight < 0,
            risk_floor,
        }
    }
}

/// The single place where an observation becomes a sentence, a weight and a
/// risk floor. Keeping this exhaustive means a new variant cannot ship without
/// someone deciding what it is worth.
fn describe(kind: &EvidenceKind) -> (String, i32, Option<Risk>) {
    use EvidenceKind::*;
    match kind {
        // Worded as what was checked, not as a fact about the world: missing
        // uninstall metadata is not proof an application is gone.
        ApplicationNotInstalled { app } => (
            format!("Scuttle found no installed application called {app}"),
            35,
            None,
        ),
        ApplicationInstalled { app } => (
            format!("{app} is still installed"),
            -60,
            Some(Risk::Moderate),
        ),
        // One signal, not a verdict: it takes a second one (a newer copy, a
        // download record, long disuse) to make an installer a confident find.
        InstalledAppSupersedes { app } => (format!("{app} is already installed"), 30, None),
        GameNotInLibrary { app, library } => {
            (format!("{library} has no installation of {app}"), 35, None)
        }
        UntouchedFor { days } => (
            format!("Untouched for {days} days"),
            // Age alone is weak evidence and stops counting for much past a
            // year — a file is not junk because it is old.
            (*days as i32 / 20).clamp(0, 25),
            None,
        ),
        RecentlyTouched { days } => (
            if *days <= 1 {
                "Touched today".to_string()
            } else {
                format!("Touched {days} days ago")
            },
            -45,
            Some(Risk::Moderate),
        ),
        KnownCachePath { owner } => (format!("A known cache location for {owner}"), 55, None),
        MatchesApplicationId { id } => (format!("Named for the application id {id}"), 25, None),
        UserContentDetected { reason } => (
            format!("May contain files you made — {reason}"),
            -70,
            Some(Risk::High),
        ),
        SaveDataDetected { reason } => (
            format!("Looks like save data — {reason}"),
            -80,
            Some(Risk::High),
        ),
        ExactDuplicate { copies } => (
            if *copies == 1 {
                "One other byte-identical copy exists".to_string()
            } else {
                format!("{copies} other byte-identical copies exist")
            },
            50,
            None,
        ),
        NearDuplicateImage { group_size } => (
            format!("{group_size} images here look nearly identical"),
            30,
            Some(Risk::Moderate),
        ),
        NewerInstallerPresent { newer } => (format!("A newer copy exists: {newer}"), 35, None),
        AlreadyUnpacked { files } => (
            if *files == 1 {
                "The one file in it is already unpacked beside it".to_string()
            } else {
                format!("All {files} files in it are already unpacked beside it")
            },
            70,
            Some(Risk::Moderate),
        ),
        InstallerFormat { ext } => (format!("A .{ext} installer package"), 30, None),
        ScreenshotNamePattern { pattern } => (
            format!("Named like a screenshot ({pattern})"),
            25,
            Some(Risk::Moderate),
        ),
        InKnownScreenshotFolder { folder } => (
            format!("Sitting in {folder}, where captures land"),
            20,
            None,
        ),
        ScreenshotDimensions { width, height } => (
            format!("{width}x{height} — matches a display, not a camera"),
            10,
            None,
        ),
        LargeSize { bytes } => (format!("{} on disk", human_bytes(*bytes)), 10, None),
        RegeneratedOnDemand { owner } => {
            (format!("{owner} rebuilds this when it needs it"), 30, None)
        }
        GeneratedContent { reason } => (format!("Contents look generated — {reason}"), 25, None),
        DeveloperArtifact { .. } => (
            "Found by an earlier version of Scuttle. Rummage again to check it properly"
                .to_string(),
            0,
            Some(Risk::Moderate),
        ),
        GeneratedBy { tool, proof } => (format!("Made by {tool}: {proof}"), 55, None),
        RebuildableFrom { source } => (
            format!("Can be made again: {source} is still there"),
            25,
            None,
        ),
        IgnoredByGit => (
            "Git ignores it, so it is not part of the project's history".to_string(),
            15,
            None,
        ),
        NotIgnoredByGit => (
            "Git does not ignore it, so somebody may have meant to keep it".to_string(),
            -10,
            Some(Risk::Moderate),
        ),
        RepositoryUnreadable => (
            "Scuttle could not read the repository around it, so it cannot tell what is tracked"
                .to_string(),
            -20,
            Some(Risk::Moderate),
        ),
        TrackedFiles => (
            "Holds files that are under version control".to_string(),
            -1000,
            Some(Risk::Protected),
        ),
        NotWrittenFor { days } => (
            format!("Nothing in it has been written for {}", in_days(*days)),
            10,
            None,
        ),
        WrittenRecently { days } => (
            format!(
                "Part of current work: last written {}",
                if *days == 0 {
                    "today".to_string()
                } else {
                    format!("{} ago", in_days(*days))
                }
            ),
            -20,
            Some(Risk::Moderate),
        ),
        Superseded { by } => (format!("Out of date: {by}"), 30, None),
        OriginGone { what } => (format!("{what} no longer exists"), 30, None),
        ProjectActive { days } => (
            if *days == 0 {
                "The project was worked on today, but not with this".to_string()
            } else {
                format!(
                    "The project was worked on {} ago, but not with this",
                    in_days(*days)
                )
            },
            0,
            None,
        ),
        NeededByProject { days } => (
            format!(
                "The project was worked on {} and needs this to run",
                if *days == 0 {
                    "today".to_string()
                } else {
                    format!("{} ago", in_days(*days))
                }
            ),
            -20,
            Some(Risk::Moderate),
        ),
        ProjectQuiet { days } => (
            format!("Nobody has worked on the project for {}", in_days(*days)),
            10,
            None,
        ),
        ActivityUnknown => (
            "Scuttle could not tell whether something is using it".to_string(),
            -20,
            Some(Risk::Moderate),
        ),
        OpenIn { by } => (
            format!("{by} has the project open and will rebuild what it needs"),
            0,
            None,
        ),
        ExpensiveToRemake { what } => (what.clone(), 0, Some(Risk::Moderate)),
        LeftAlone { what } => (
            format!("Left where it is, because Scuttle does not recognise it: {what}"),
            0,
            None,
        ),
        FinishedOutput { what } => (
            format!("Holds finished work you may have meant to keep: {what}"),
            -10,
            Some(Risk::Moderate),
        ),
        HoldsWork { what } => (
            format!("Something in here may be somebody's work: {what}"),
            -20,
            Some(Risk::Moderate),
        ),
        MeantToBeTemporary { place } => (
            format!("In {place}, which is meant for things nobody keeps"),
            60,
            None,
        ),
        NeedsDownload { what } => (format!("Getting it back downloads {what} again"), 0, None),
        MayNotDownload { why } => (
            format!("Some of it may not be possible to download again: {why}"),
            -15,
            Some(Risk::Moderate),
        ),
        Interrupted { what } => (format!("Left by unfinished work: {what}"), 35, None),
        ForYouToDecide { why } => (why.clone(), -1000, Some(Risk::Protected)),
        BuildOutputOfProject { manifest } => (
            format!("Build output for the project described by {manifest}"),
            30,
            Some(Risk::Moderate),
        ),
        ProjectRecentlyActive { days } => (
            format!("The project was worked on {days} days ago"),
            -55,
            Some(Risk::Moderate),
        ),
        InsideRepository => (
            "Sits inside a version-controlled repository".to_string(),
            -30,
            Some(Risk::Moderate),
        ),
        ProtectedByRule { rule } => (format!("Protected: {rule}"), -1000, Some(Risk::Protected)),
        Unclassified { reason } => (
            format!("Scuttle is not sure what this is — {reason}"),
            0,
            Some(Risk::Moderate),
        ),
        InUse { by } => (format!("In use by {by}"), -70, Some(Risk::High)),
        // Shown, but worth nothing: an application that is closed right now
        // is still installed, and "not running" was how Scuttle once argued
        // itself into moving one.
        NoProcessUsingIt => (
            "Nothing appears to be using it right now".to_string(),
            0,
            None,
        ),
        PartOfInstalledApplication { app, how } => (
            format!("Part of {app} — {how}. Moving it would likely stop {app} working"),
            -200,
            Some(Risk::High),
        ),
        InsideApplicationData => (
            "Inside a folder applications keep their own data in".to_string(),
            -10,
            Some(Risk::Moderate),
        ),
        DownloadedFromInternet => (
            "Your computer recorded that this was downloaded".to_string(),
            15,
            None,
        ),
        NamedLikeInstaller => ("Named like an installer".to_string(), 10, None),
    }
}

fn in_days(days: u32) -> String {
    match days {
        1 => "1 day".to_string(),
        d => format!("{d} days"),
    }
}

/// The conclusion drawn from a pile of evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict {
    pub confidence: Confidence,
    pub risk: Risk,
    pub action: RecommendedAction,
    /// Kept for debugging and the dry-run report; never shown as a number.
    pub score: i32,
}

/// Weigh the evidence.
///
/// `base_risk` is the detector's own starting position — a duplicate photo
/// starts riskier than a shader cache no matter what the evidence says.
pub fn weigh(evidence: &[Evidence], base_risk: Risk) -> Verdict {
    let score: i32 = evidence.iter().map(|e| e.weight).sum();

    let mut risk = base_risk;
    for e in evidence {
        if let Some(floor) = e.risk_floor {
            risk.raise_to(floor);
        }
    }

    let confidence = Confidence::from_score(score);

    // The action ladder. Note that high confidence never by itself unlocks
    // quarantine: being *sure* about something dangerous is not permission.
    let action = match risk {
        Risk::Protected => RecommendedAction::InspectOnly,
        Risk::High => RecommendedAction::InspectOnly,
        Risk::Moderate => {
            if confidence == Confidence::High {
                RecommendedAction::Review
            } else {
                RecommendedAction::InspectOnly
            }
        }
        Risk::Low => match confidence {
            Confidence::High => RecommendedAction::Quarantine,
            Confidence::Medium => RecommendedAction::Review,
            Confidence::Low => RecommendedAction::InspectOnly,
        },
    };

    Verdict {
        confidence,
        risk,
        action,
        score,
    }
}

/// Convenience for detectors: build an evidence list without ceremony.
pub fn ev(kind: EvidenceKind) -> Evidence {
    Evidence::new(kind)
}

#[cfg(test)]
mod tests {
    use super::EvidenceKind::*;
    use super::*;

    #[test]
    fn a_protected_rule_overwhelms_everything_else() {
        let e = vec![
            ev(ApplicationNotInstalled {
                app: "Whatever".into(),
            }),
            ev(KnownCachePath {
                owner: "Whatever".into(),
            }),
            ev(UntouchedFor { days: 900 }),
            ev(ProtectedByRule {
                rule: "SSH keys".into(),
            }),
        ];
        let v = weigh(&e, Risk::Low);
        assert_eq!(v.risk, Risk::Protected);
        assert_eq!(v.action, RecommendedAction::InspectOnly);
        assert_eq!(v.confidence, Confidence::Low);
    }

    #[test]
    fn certainty_about_a_risky_thing_is_not_permission() {
        // Highly confident this is an old duplicate photo. Still not ours to
        // suggest deleting.
        let e = vec![
            ev(ExactDuplicate { copies: 4 }),
            ev(UntouchedFor { days: 700 }),
            ev(UserContentDetected {
                reason: "in Pictures".into(),
            }),
            ev(LargeSize { bytes: 900_000_000 }),
        ];
        let v = weigh(&e, Risk::Low);
        assert_eq!(v.risk, Risk::High);
        assert_eq!(v.action, RecommendedAction::InspectOnly);
    }

    #[test]
    fn a_known_cache_of_a_dead_app_is_quarantinable() {
        let e = vec![
            ev(ApplicationNotInstalled {
                app: "Old Game".into(),
            }),
            ev(KnownCachePath {
                owner: "Old Game".into(),
            }),
            ev(GeneratedContent {
                reason: "shader blobs".into(),
            }),
            ev(NoProcessUsingIt),
        ];
        let v = weigh(&e, Risk::Low);
        assert_eq!(v.confidence, Confidence::High);
        assert_eq!(v.risk, Risk::Low);
        assert_eq!(v.action, RecommendedAction::Quarantine);
    }

    #[test]
    fn the_same_observation_can_point_both_ways() {
        // Figma being installed protects Figma's cache...
        let protect = weigh(
            &[
                ev(KnownCachePath {
                    owner: "Figma".into(),
                }),
                ev(ApplicationInstalled {
                    app: "Figma".into(),
                }),
            ],
            Risk::Low,
        );
        assert_ne!(protect.action, RecommendedAction::Quarantine);

        // ...but condemns the Figma installer sitting in Downloads.
        let condemn = weigh(
            &[
                ev(InstallerFormat { ext: "dmg".into() }),
                ev(InstalledAppSupersedes {
                    app: "Figma".into(),
                }),
                ev(UntouchedFor { days: 200 }),
            ],
            Risk::Low,
        );
        assert_eq!(condemn.confidence, Confidence::High);
        assert_eq!(condemn.risk, Risk::Low);
        assert_eq!(condemn.action, RecommendedAction::Quarantine);
    }

    #[test]
    fn an_installed_app_protects_its_own_data() {
        let e = vec![
            ev(KnownCachePath {
                owner: "Figma".into(),
            }),
            ev(ApplicationInstalled {
                app: "Figma".into(),
            }),
            ev(UntouchedFor { days: 200 }),
        ];
        let v = weigh(&e, Risk::Low);
        assert!(v.score < 35, "score was {}", v.score);
        assert_eq!(v.confidence, Confidence::Low);
        assert_ne!(v.action, RecommendedAction::Quarantine);
    }

    #[test]
    fn age_alone_never_reaches_high_confidence() {
        for days in [200u32, 400, 900, 5000] {
            let v = weigh(&[ev(UntouchedFor { days })], Risk::Low);
            assert_ne!(
                v.confidence,
                Confidence::High,
                "{days} days of age should not be enough on its own"
            );
        }
    }

    #[test]
    fn save_data_always_forces_high_risk() {
        let e = vec![
            ev(GameNotInLibrary {
                app: "X".into(),
                library: "Steam".into(),
            }),
            ev(ApplicationNotInstalled { app: "X".into() }),
            ev(UntouchedFor { days: 500 }),
            ev(SaveDataDetected {
                reason: "contains profile.sav".into(),
            }),
        ];
        let v = weigh(&e, Risk::Low);
        assert_eq!(v.risk, Risk::High);
        assert_eq!(v.action, RecommendedAction::InspectOnly);
    }

    #[test]
    fn every_evidence_kind_produces_a_non_empty_sentence() {
        let all = vec![
            ApplicationNotInstalled { app: "A".into() },
            ApplicationInstalled { app: "A".into() },
            InstalledAppSupersedes { app: "A".into() },
            GameNotInLibrary {
                app: "A".into(),
                library: "Steam".into(),
            },
            UntouchedFor { days: 3 },
            HoldsWork {
                what: "a.sqlite".into(),
            },
            MeantToBeTemporary { place: "A".into() },
            RecentlyTouched { days: 1 },
            RecentlyTouched { days: 4 },
            KnownCachePath { owner: "A".into() },
            MatchesApplicationId { id: "com.a".into() },
            UserContentDetected { reason: "r".into() },
            SaveDataDetected { reason: "r".into() },
            ExactDuplicate { copies: 1 },
            ExactDuplicate { copies: 5 },
            NearDuplicateImage { group_size: 3 },
            NewerInstallerPresent { newer: "n".into() },
            AlreadyUnpacked { files: 1 },
            AlreadyUnpacked { files: 7 },
            InstallerFormat { ext: "dmg".into() },
            ScreenshotNamePattern {
                pattern: "p".into(),
            },
            InKnownScreenshotFolder {
                folder: "Desktop".into(),
            },
            ScreenshotDimensions {
                width: 1,
                height: 2,
            },
            LargeSize { bytes: 5 },
            RegeneratedOnDemand { owner: "A".into() },
            GeneratedContent { reason: "r".into() },
            BuildOutputOfProject {
                manifest: "Cargo.toml".into(),
            },
            ProjectRecentlyActive { days: 2 },
            InsideRepository,
            ProtectedByRule { rule: "r".into() },
            Unclassified { reason: "r".into() },
            InUse { by: "p".into() },
            NoProcessUsingIt,
        ];
        for kind in all {
            let e = Evidence::new(kind.clone());
            assert!(!e.summary.trim().is_empty(), "{kind:?} had no sentence");
            assert!(
                e.summary.chars().next().unwrap().is_uppercase()
                    || e.summary.starts_with(|c: char| c.is_numeric()),
                "{kind:?} sentence should read like a sentence: {}",
                e.summary
            );
        }
    }

    #[test]
    fn negative_flag_tracks_the_sign_of_the_weight() {
        assert!(ev(ApplicationInstalled { app: "A".into() }).negative);
        assert!(ev(InUse { by: "p".into() }).negative);
        assert!(!ev(KnownCachePath { owner: "A".into() }).negative);
    }
}
