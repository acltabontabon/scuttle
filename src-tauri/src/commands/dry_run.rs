//! Dry run: what Scuttle *would* do, and why.
//!
//! Nothing here modifies anything. It exists so detector authors and anyone
//! debugging a surprising result can see the classification, the verdict and
//! the evidence behind it without having to trust a screenshot. Settings and
//! the terminal show the same report, sorted the way the findings screen is.

use serde::Serialize;

use crate::model::{Category, CleanupCandidate, Confidence, Risk};
use crate::results::{level_of, Level};
use crate::scanning::{ScanContext, ScanOptions, ScanOutcome};

#[derive(Debug, Clone, Serialize)]
pub struct DryRunRow {
    pub detector: String,
    pub category: Category,
    /// Full paths are shown in requested dry-run and cache-preview reports,
    /// because the user explicitly asked for them.
    pub path: String,
    pub display_name: String,
    pub size_human: String,
    pub confidence: Confidence,
    pub risk: Risk,
    /// What it would cost to have it back.
    pub cost: Option<String>,
    pub evidence: Vec<String>,
    pub negative_evidence: Vec<String>,
}

impl DryRunRow {
    fn of(candidate: &CleanupCandidate) -> DryRunRow {
        let reasons = |negative: bool| {
            candidate
                .evidence
                .iter()
                .filter(|e| e.negative == negative)
                .map(|e| e.summary.clone())
                .collect()
        };
        DryRunRow {
            detector: candidate.detector.clone(),
            category: candidate.category,
            path: candidate.path.display().to_string(),
            display_name: candidate.display_name.clone(),
            size_human: candidate.size_human(),
            confidence: candidate.confidence,
            risk: candidate.risk,
            cost: candidate.details.cost.clone(),
            evidence: reasons(false),
            negative_evidence: reasons(true),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DryRunReport {
    pub dependency_caches: Option<crate::dependency_cache::CacheReport>,
    pub roots: Vec<String>,
    pub files_seen: u64,
    pub duration_ms: u64,
    /// The findings under each of the screen's three headings, largest first.
    pub recommended: Vec<DryRunRow>,
    pub review: Vec<DryRunRow>,
    pub protected: Vec<DryRunRow>,
    pub detectors_run: Vec<String>,
    /// What was not looked at, and what could not be told.
    pub notes: Vec<String>,
}

pub(crate) fn build(
    options: &ScanOptions,
    outcome: &ScanOutcome,
    ctx: &ScanContext,
) -> DryRunReport {
    let mut largest_first: Vec<&CleanupCandidate> = outcome.candidates.iter().collect();
    largest_first.sort_by_key(|c| std::cmp::Reverse(c.size));
    let at = |level: Level| {
        largest_first
            .iter()
            .filter(|c| level_of(c) == level)
            .map(|c| DryRunRow::of(c))
            .collect()
    };

    let summary = &outcome.summary;
    let mut notes: Vec<String> = summary
        .incomplete
        .iter()
        .map(|what| format!("Not a complete look. {what}."))
        .collect();
    let hiccups = &summary.hiccups;
    if hiccups.total() > 0 {
        notes.push(format!(
            "{} places could not be read ({} not permitted, {} gone, {} unreadable).",
            hiccups.total(),
            hiccups.permission_denied,
            hiccups.vanished,
            hiccups.unreadable
        ));
    }
    if !ctx.processes.known() {
        notes.push(
            "Could not read the process list, so no finding claims that nothing is using it."
                .into(),
        );
    }

    DryRunReport {
        dependency_caches: None,
        roots: options
            .all_roots()
            .iter()
            .map(|r| r.display().to_string())
            .collect(),
        files_seen: summary.files_seen,
        duration_ms: summary.duration_ms,
        recommended: at(Level::Recommended),
        review: at(Level::Review),
        protected: at(Level::Protected),
        detectors_run: crate::detectors::default_set(options)
            .iter()
            .map(|d| d.id().to_string())
            .collect(),
        notes,
    }
}
