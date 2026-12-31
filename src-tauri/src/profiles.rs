//! How much of what was found somebody wants to look at.
//!
//! A profile narrows or widens a list. It never changes a verdict: what is
//! recommended, what needs a decision and what stays put is worked out before
//! any profile is asked, and everything chosen through one goes past the same
//! gate as everything else.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::{Category, CleanupCandidate};
use crate::results::{drive_of, level_of, Level};
use crate::workshop::projects::id_of;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    /// Only what there is strong evidence for.
    Recommended,
    /// What projects, toolchains, package managers and coding agents left.
    Developer,
    /// Everything there is anything to say about.
    DeepReview,
    /// What somebody picked in Settings.
    Custom,
}

/// What a custom profile takes in. An empty list means all of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scope {
    pub categories: Vec<Category>,
    /// Projects, by the id they are listed under.
    pub projects: Vec<String>,
    /// Drives, by the name they are listed under. The one the home folder is
    /// on is [`HOME_DRIVE`].
    pub drives: Vec<String>,
    /// Projects left out, whatever else is said.
    pub without_projects: Vec<String>,
}

/// The drive the home folder is on, in a [`Scope`].
pub const HOME_DRIVE: &str = "home";

/// Everything that comes of making software.
pub const DEVELOPER: [Category; 4] = [
    Category::DeveloperDebris,
    Category::DevCaches,
    Category::AgentLeftovers,
    Category::GameDev,
];

/// A profile with all it needs to answer.
pub struct Lens {
    pub profile: Profile,
    pub scope: Scope,
    pub home: PathBuf,
}

impl Lens {
    /// Is this part of what the profile is about?
    pub fn covers(&self, candidate: &CleanupCandidate) -> bool {
        match self.profile {
            Profile::Recommended => level_of(candidate) == Level::Recommended,
            Profile::Developer => DEVELOPER.contains(&candidate.category),
            Profile::DeepReview => true,
            Profile::Custom => self.in_scope(candidate),
        }
    }

    fn in_scope(&self, candidate: &CleanupCandidate) -> bool {
        let scope = &self.scope;
        let project = candidate
            .details
            .origin
            .as_ref()
            .and_then(|origin| origin.path.as_deref())
            .map(id_of);
        let within = |list: &[String]| project.as_ref().is_some_and(|id| list.contains(id));
        let drive = drive_of(&candidate.path, &self.home).unwrap_or_else(|| HOME_DRIVE.into());
        (scope.categories.is_empty() || scope.categories.contains(&candidate.category))
            && (scope.projects.is_empty() || within(&scope.projects))
            && (scope.drives.is_empty() || scope.drives.contains(&drive))
            && !within(&scope.without_projects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Details, Origin, OriginKind};
    use crate::safety::assess::Eligibility;

    fn found(path: &str, category: Category, eligibility: Eligibility) -> CleanupCandidate {
        let mut candidate = crate::model::testing::candidate(path, path);
        candidate.category = category;
        candidate.assessment.eligibility = eligibility;
        candidate.details = Details {
            origin: Some(Origin {
                kind: OriginKind::Project,
                name: "app".into(),
                path: Some("/home/me/app".into()),
                detail: None,
                active: None,
                last_active_unix: None,
            }),
            ..candidate.details
        };
        candidate
    }

    fn lens(profile: Profile, scope: Scope) -> Lens {
        Lens {
            profile,
            scope,
            home: "/home/me".into(),
        }
    }

    #[test]
    fn a_profile_chooses_what_is_shown_and_never_what_is_recommended() {
        let build = found(
            "/home/me/app/target",
            Category::DeveloperDebris,
            Eligibility::Suggested,
        );
        let unsure = found(
            "/home/me/app/out",
            Category::DeveloperDebris,
            Eligibility::ByChoice,
        );
        let photo = found(
            "/home/me/a.png",
            Category::Screenshots,
            Eligibility::Suggested,
        );
        let shown = |profile| {
            let lens = lens(profile, Scope::default());
            [&build, &unsure, &photo].map(|c| lens.covers(c))
        };
        assert_eq!(shown(Profile::Recommended), [true, false, true]);
        assert_eq!(shown(Profile::Developer), [true, true, false]);
        assert_eq!(shown(Profile::DeepReview), [true, true, true]);
        // An empty scope leaves nothing out.
        assert_eq!(shown(Profile::Custom), [true, true, true]);
        assert_eq!(level_of(&unsure), Level::Review);
    }

    #[test]
    fn a_custom_profile_keeps_to_what_was_picked() {
        let build = found(
            "/home/me/app/target",
            Category::DeveloperDebris,
            Eligibility::Suggested,
        );
        let app = id_of(std::path::Path::new("/home/me/app"));
        let covers = |scope| lens(Profile::Custom, scope).covers(&build);
        assert!(covers(Scope {
            categories: vec![Category::DeveloperDebris],
            projects: vec![app.clone()],
            drives: vec![HOME_DRIVE.into()],
            ..Default::default()
        }));
        assert!(!covers(Scope {
            categories: vec![Category::Installers],
            ..Default::default()
        }));
        assert!(!covers(Scope {
            projects: vec!["another".into()],
            ..Default::default()
        }));
        assert!(!covers(Scope {
            drives: vec!["Backup".into()],
            ..Default::default()
        }));
        assert!(!covers(Scope {
            projects: vec![app.clone()],
            without_projects: vec![app],
            ..Default::default()
        }));
    }
}
