//! What a person decides about a finding has to outlive the scan it was made
//! in, reach everything it covers, and hold at the gate as well as on screen.

mod fixtures;

use std::sync::Arc;

use fixtures::*;
use scuttle_core::commands::{AppState, IgnoreScope};
use scuttle_core::model::CleanupCandidate;
use scuttle_core::platform::PlatformService;
use scuttle_core::safety::assess::Eligibility;
use scuttle_core::scanning::{ScanOptions, SilentObserver};

struct Bench {
    world: World,
    state: AppState,
    options: ScanOptions,
}

impl Bench {
    fn new() -> Bench {
        let world = developer_project();
        let platform: Arc<dyn PlatformService> = Arc::new(world.platform.clone());
        let mut options = world.options.clone();
        options.include_developer_debris = true;
        options.worth_mentioning = 1024 * 1024;
        Bench {
            state: AppState::new(platform).expect("app state"),
            options,
            world,
        }
    }

    fn scan(&self) -> Vec<CleanupCandidate> {
        let id = self.state.start_scan(&self.options).expect("start");
        self.state
            .run_scan_with(&id, self.options.clone(), &SilentObserver)
            .expect("scan");
        self.listed()
    }

    fn listed(&self) -> Vec<CleanupCandidate> {
        let scan = self.state.latest_scan_id().expect("a scan");
        self.state.store().candidates_for_scan(&scan).unwrap()
    }
}

fn of_project(found: &[CleanupCandidate], name: &str) -> Vec<CleanupCandidate> {
    found
        .iter()
        .filter(|c| c.details.origin.as_ref().is_some_and(|o| o.name == name))
        .cloned()
        .collect()
}

#[test]
fn a_kept_build_is_not_brought_up_again() {
    let bench = Bench::new();
    let found = of_project(&bench.scan(), "thing");
    let build = found
        .iter()
        .find(|c| c.path.ends_with("target/debug") || c.path.ends_with("target"))
        .expect("the build");
    assert_eq!(build.assessment.eligibility, Eligibility::Suggested);
    let others = bench.listed().len();

    bench.state.keep(&build.id).expect("keep");
    assert!(bench.listed().len() < others);
    let again = of_project(&bench.scan(), "thing");
    assert!(again.iter().all(|c| c.path != build.path), "{again:#?}");
    // A sweep has nothing left to take from it.
    let swept = moved(&bench.state, sweep(None));
    assert!(swept
        .held
        .iter()
        .all(|r| !r.original_path.starts_with(&build.path)));
    assert!(build.path.is_dir());

    // Settings lists it, and forgetting the decision brings it back.
    let kept = bench.state.store().kept().unwrap();
    assert_eq!(kept.len(), 1);
    bench.state.store().clear_ignores().unwrap();
    assert!(of_project(&bench.scan(), "thing")
        .iter()
        .any(|c| c.path == build.path));
}

#[test]
fn ignoring_a_project_covers_everything_in_it_at_once() {
    let bench = Bench::new();
    let found = of_project(&bench.scan(), "thing");
    assert!(!found.is_empty());
    bench
        .state
        .ignore(&found[0].id, IgnoreScope::Origin)
        .expect("ignore");
    assert!(of_project(&bench.listed(), "thing").is_empty());

    // Neither a sweep nor a finding somebody still has open gets past it.
    let swept = moved(&bench.state, sweep(None));
    assert!(swept.held.is_empty() && swept.refused.is_empty());
    for old in &found {
        let refused = at_the_gate(&bench.state, old).expect_err("it was ignored");
        assert_eq!(refused.code(), "refused", "{refused}");
        assert!(refused.to_string().contains("leave it alone"), "{refused}");
    }
    assert!(of_project(&bench.scan(), "thing").is_empty());
}

#[test]
fn nothing_moves_around_a_folder_that_is_to_be_left_alone() {
    let bench = Bench::new();
    let found = of_project(&bench.scan(), "thing");
    let build = found
        .iter()
        .find(|c| c.path.ends_with("target/debug") || c.path.ends_with("target"))
        .unwrap()
        .clone();
    // One file deep inside it, ignored from some other list.
    let inside = bench.world.home.join("code/thing/target/debug/thing");
    bench.state.store().ignore_path(&inside, 1).unwrap();
    let refused = at_the_gate(&bench.state, &build);
    assert!(refused.is_err());
    assert!(inside.is_file());
    // It may be shown, as something Scuttle refuses to move.
    let moving: Vec<_> = of_project(&bench.scan(), "thing")
        .iter()
        .filter(|c| c.assessment.eligibility != Eligibility::Blocked)
        .flat_map(CleanupCandidate::moving_paths)
        .collect();
    assert!(moving.iter().all(|p| !inside.starts_with(p)), "{moving:?}");
}

#[test]
fn a_build_that_changed_can_be_looked_at_again_without_a_whole_scan() {
    let bench = Bench::new();
    let found = of_project(&bench.scan(), "thing");
    let build = found
        .iter()
        .find(|c| c.path.ends_with("target/debug") || c.path.ends_with("target"))
        .unwrap()
        .clone();
    assert_eq!(build.assessment.eligibility, Eligibility::Suggested);
    // Something was built meanwhile.
    let deps = bench.world.home.join("code/thing/target/debug/deps");
    let extra = deps.join("libextra-4d.rlib");
    std::fs::write(&extra, vec![1u8; 4 * 1024 * 1024]).unwrap();
    let stale = at_the_gate(&bench.state, &build).unwrap_err();
    assert_eq!(stale.code(), "stale", "{stale}");

    let ids = [build.id.clone()];
    let fresh = bench.state.refresh_findings(&ids).expect("look again");
    let with_extra: Vec<_> = fresh
        .iter()
        .filter(|c| c.moving_paths().iter().any(|p| extra.starts_with(p)))
        .collect();
    assert!(!with_extra.is_empty(), "{fresh:#?}");
    // It is part of the work again, and says so instead of moving anyway.
    for c in &with_extra {
        assert_ne!(c.assessment.eligibility, Eligibility::Suggested);
    }
    assert!(extra.is_file());
    // The list shows the new account of it, and only that.
    let mut listed: Vec<_> = of_project(&bench.listed(), "thing")
        .iter()
        .map(|c| c.id.clone())
        .collect();
    let mut answered: Vec<_> = fresh.iter().map(|c| c.id.clone()).collect();
    listed.sort();
    answered.sort();
    assert_eq!(listed, answered);
    let chosen = moved(&bench.state, chosen(&[with_extra[0].id.clone()]));
    assert!(chosen.refused.is_empty(), "{chosen:?}");
    assert!(!extra.exists());
}
