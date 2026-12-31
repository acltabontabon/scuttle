//! What has to be true again before a build folder may move.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::clock::DAY;

/// Findings recorded by an older set of rules are never acted on under newer
/// ones; they have to be found again.
pub const VERSION: u32 = 2;

/// Where something stands with the repository around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepositoryState {
    NotRepository,
    Ignored,
    NotIgnored,
    Tracked,
    /// There is a repository, but it could not be read.
    Unknown,
}

/// Recorded with every finding the workshop makes. The move gate runs the same
/// recogniser over the same place again and compares: a finding is only as good
/// as Scuttle's ability to make it a second time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    pub version: u32,
    /// Which recogniser made it, and what it called this piece.
    pub recogniser: String,
    pub unit: String,
    /// The folder the recogniser was looking at.
    pub place: PathBuf,
    /// Everything that would move, folded into one value.
    pub digest: String,
    /// The manifests and markers the identification rests on, likewise.
    pub proof: String,
    pub repository: RepositoryState,
    pub newest_unix: Option<i64>,
    /// Days without a write before it counts as left behind.
    pub settle_days: u32,
    /// The setting everything around it was judged by.
    pub stale_days: u32,
    /// Installed packages are read, not written, so an old write date says
    /// nothing about them. For those the project has to be quiet as well.
    pub quiet_project: bool,
    /// When somebody last worked on the project. Only filled in when it counts.
    pub project_unix: Option<i64>,
    pub complete: bool,
}

impl Facts {
    /// Has everything in it been left alone for long enough?
    pub fn settled(&self, now_unix: i64) -> bool {
        let long_ago = |at: Option<i64>| {
            at.is_some_and(|at| now_unix - at >= i64::from(self.settle_days) * DAY)
        };
        long_ago(self.newest_unix) && (!self.quiet_project || long_ago(self.project_unix))
    }

    /// Is it certain that this is all output, and all of it accounted for?
    pub fn certain(&self) -> bool {
        self.version == VERSION
            && self.complete
            && matches!(
                self.repository,
                RepositoryState::NotRepository | RepositoryState::Ignored
            )
    }

    /// Good enough for Scuttle to propose it without being asked.
    pub fn verified(&self, now_unix: i64) -> bool {
        self.certain() && self.settled(now_unix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            version: VERSION,
            recogniser: "cargo".into(),
            unit: "profile:debug".into(),
            place: "/work/app".into(),
            digest: "d".into(),
            proof: "p".into(),
            repository: RepositoryState::Ignored,
            newest_unix: Some(1_000 * DAY),
            settle_days: 14,
            stale_days: 14,
            quiet_project: false,
            project_unix: None,
            complete: true,
        }
    }

    #[test]
    fn it_takes_every_condition_at_once() {
        let day = |n: i64| n * DAY;
        assert!(facts().verified(day(1_014)));
        assert!(!facts().verified(day(1_014) - 1), "not quite long enough");
        assert!(
            !facts().verified(day(900)),
            "a time in the future proves nothing"
        );
        for broken in [
            Facts {
                version: 1,
                ..facts()
            },
            Facts {
                complete: false,
                ..facts()
            },
            Facts {
                newest_unix: None,
                ..facts()
            },
            Facts {
                repository: RepositoryState::Unknown,
                ..facts()
            },
            Facts {
                repository: RepositoryState::NotIgnored,
                ..facts()
            },
            Facts {
                repository: RepositoryState::Tracked,
                ..facts()
            },
        ] {
            assert!(!broken.verified(day(2_000)), "{broken:?}");
        }
    }

    #[test]
    fn packages_nobody_wrote_to_still_belong_to_a_project_somebody_uses() {
        let now = 2_000 * DAY;
        let packages = |project_unix| Facts {
            quiet_project: true,
            project_unix,
            ..facts()
        };
        assert!(packages(Some(1_000 * DAY)).verified(now));
        assert!(!packages(Some(now - DAY)).verified(now));
        assert!(!packages(None).verified(now), "not knowing is not quiet");
    }
}
