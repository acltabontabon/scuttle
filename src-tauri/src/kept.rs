//! What a person chose to keep.
//!
//! "Keep" is an answer: here is a thing, and here is why it might go. The
//! answer stands for as long as the question is the same. When something new
//! speaks for clearing it away (its project was deleted, a newer copy took its
//! place, it grew to twice the size) that is a new question, and it may be
//! asked once more. Time going by is not one.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::CleanupCandidate;
use crate::safety::assess::Eligibility;
use crate::safety::paths;

/// Growth below this is never a reason to bring something up again.
const WORTH_ASKING_AGAIN: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub key: String,
    pub path: PathBuf,
    pub display_name: String,
    pub size: u64,
    pub kept_unix: i64,
    pub why: Why,
}

/// What was true when the person decided.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Why {
    /// Scuttle was recommending it.
    pub suggested: bool,
    /// The kinds of evidence that spoke for clearing it away.
    pub because: Vec<String>,
    /// What would have moved.
    pub moves: Vec<PathBuf>,
}

/// The same thing in the next scan. A folder can hold several findings, so
/// for those it takes more than a path.
pub fn key_of(candidate: &CleanupCandidate) -> String {
    let path = paths::normalize(&candidate.path);
    match &candidate.details.facts {
        Some(facts) => format!("{}|{}|{}", path.display(), facts.recogniser, facts.unit),
        None => path.display().to_string(),
    }
}

fn because(candidate: &CleanupCandidate) -> Vec<String> {
    let mut kinds: Vec<String> = candidate
        .evidence
        .iter()
        .filter(|e| e.weight > 0 && !e.kind.is_about_time())
        .map(|e| e.kind.name())
        .collect();
    kinds.sort();
    kinds.dedup();
    kinds
}

fn is_suggested(candidate: &CleanupCandidate) -> bool {
    candidate.assessment.eligibility == Eligibility::Suggested
}

impl Kept {
    pub fn of(candidate: &CleanupCandidate, now_unix: i64) -> Kept {
        Kept {
            key: key_of(candidate),
            path: candidate.path.clone(),
            display_name: candidate.display_name.clone(),
            size: candidate.size,
            kept_unix: now_unix,
            why: Why {
                suggested: is_suggested(candidate),
                because: because(candidate),
                moves: candidate.moving_paths(),
            },
        }
    }

    /// Does this decision already answer what the finding is asking?
    pub fn answers(&self, candidate: &CleanupCandidate) -> bool {
        let grown = candidate.size >= self.size.saturating_mul(2)
            && candidate.size.saturating_sub(self.size) >= WORTH_ASKING_AGAIN;
        let newly_suggested = is_suggested(candidate) && !self.why.suggested;
        let news = because(candidate)
            .iter()
            .any(|kind| !self.why.because.contains(kind));
        !grown && !newly_suggested && !news
    }

    /// Is all of this part of what was kept?
    pub fn covers(&self, moving: &[PathBuf]) -> bool {
        !moving.is_empty() && moving.iter().all(|path| self.has(path))
    }

    /// Would moving this take along something that was kept?
    pub fn is_inside(&self, moving: &[PathBuf]) -> bool {
        self.why
            .moves
            .iter()
            .any(|kept| moving.iter().any(|path| paths::is_within(kept, path)))
    }

    fn has(&self, path: &Path) -> bool {
        self.why
            .moves
            .iter()
            .any(|kept| paths::is_within(path, kept))
    }
}

/// Tell a finding which kept things it would take along, so that nobody moves
/// them by picking the folder around them.
pub fn mark(candidate: &mut CleanupCandidate, kept: &[Kept]) {
    if kept.is_empty() {
        return;
    }
    let moving = candidate.moving_paths();
    candidate.kept_inside = kept
        .iter()
        .filter(|k| k.is_inside(&moving))
        .map(|k| k.display_name.clone())
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evidence::{Evidence, EvidenceKind};
    use crate::model::Category;

    fn candidate(path: &str, size: u64, because: Vec<EvidenceKind>) -> CleanupCandidate {
        let mut c = crate::model::testing::candidate("id", path);
        c.size = size;
        c.category = Category::HeavyStrays;
        c.evidence = because.into_iter().map(Evidence::new).collect();
        c
    }

    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn the_same_question_is_not_asked_twice() {
        let old = candidate("/x/big", GB, vec![EvidenceKind::UntouchedFor { days: 60 }]);
        let kept = Kept::of(&old, 1);
        // A year goes by, and it grows a little.
        let later = candidate(
            "/x/big",
            GB + GB / 2,
            vec![
                EvidenceKind::UntouchedFor { days: 425 },
                EvidenceKind::LargeSize { bytes: GB },
            ],
        );
        assert_eq!(key_of(&later), kept.key);
        assert!(kept.answers(&later));
    }

    #[test]
    fn news_makes_it_a_new_question() {
        let old = candidate("/x/big", GB, vec![EvidenceKind::UntouchedFor { days: 60 }]);
        let kept = Kept::of(&old, 1);
        let mut newer = old.clone();
        newer.evidence.push(Evidence::new(EvidenceKind::OriginGone {
            what: "the project".into(),
        }));
        assert!(!kept.answers(&newer));

        let mut larger = old.clone();
        larger.size = 3 * GB;
        assert!(!kept.answers(&larger));

        let mut clearer = old.clone();
        clearer.assessment.eligibility = Eligibility::Suggested;
        assert!(!kept.answers(&clearer));
        // Somebody who kept it when it was recommended has heard that one.
        assert!(Kept::of(&clearer, 1).answers(&old));
        assert!(Kept::of(&clearer, 1).answers(&clearer));
    }

    #[test]
    fn a_kept_thing_is_known_from_inside_and_from_outside() {
        let kept = Kept::of(&candidate("/p/target/debug", GB, vec![]), 1);
        assert!(kept.covers(&["/p/target/debug/incremental".into()]));
        assert!(!kept.covers(&["/p/target".into()]));
        assert!(!kept.covers(&["/p/target/debug-other".into()]));
        assert!(kept.is_inside(&["/p/target".into()]));
        assert!(!kept.is_inside(&["/p/target/release".into()]));

        let mut around = candidate("/p/target", 2 * GB, vec![]);
        mark(&mut around, &[kept]);
        assert_eq!(around.kept_inside, ["debug"]);
    }
}
