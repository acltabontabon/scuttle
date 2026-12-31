//! A scan is a look at one moment, and what it found may be moved much later.
//!
//! Builds, games and the like are recognised anew before they move. What is
//! tested here is everything else: a leftover is one only while its application
//! is gone, an installer is unnecessary only while what it installs is here,
//! and a folder is what somebody agreed to only while nothing in it changed.

mod fixtures;

use std::path::Path;
use std::sync::Arc;

use fixtures::*;
use scuttle_core::commands::AppState;
use scuttle_core::evidence::EvidenceKind;
use scuttle_core::model::{Category, CleanupCandidate};
use scuttle_core::platform::caches::{CacheRule, CacheSafety};
use scuttle_core::platform::testing::FixedPlatform;
use scuttle_core::platform::PlatformService;
use scuttle_core::safety::assess::{CautionKind, Eligibility};
use scuttle_core::scanning::{ScanOptions, SilentObserver};

struct Bench {
    world: World,
    options: ScanOptions,
    state: AppState,
}

fn started(platform: &FixedPlatform) -> AppState {
    let platform: Arc<dyn PlatformService> = Arc::new(platform.clone());
    AppState::new(platform).expect("app state")
}

impl Bench {
    /// A computer that has just been scanned.
    fn scanned(world: World) -> Bench {
        let options = ScanOptions {
            heavy_threshold: 20 * MB,
            ..world.options.clone()
        };
        let state = started(&world.platform);
        let id = state.start_scan(&options).expect("start");
        state
            .run_scan_with(&id, options.clone(), &SilentObserver)
            .expect("scan");
        Bench {
            world,
            options,
            state,
        }
    }

    /// Something happened to the computer since. Nobody scanned it again.
    fn since(mut self, change: impl FnOnce(&mut FixedPlatform)) -> Bench {
        change(&mut self.world.platform);
        self.state = started(&self.world.platform);
        self
    }

    fn listed(&self) -> Vec<CleanupCandidate> {
        let scan = self.state.latest_scan_id().expect("a scan");
        self.state.store().candidates_for_scan(&scan).unwrap()
    }

    fn at(&self, path: &Path) -> Option<CleanupCandidate> {
        self.listed().into_iter().find(|c| c.path == path)
    }

    fn found(&self, rel: &str) -> CleanupCandidate {
        let path = self.world.path(rel);
        self.at(&path)
            .unwrap_or_else(|| panic!("{rel} is not in {:#?}", self.listed()))
    }

    /// Choose it, with everything there is to know about it accepted.
    fn choose(&self, c: &CleanupCandidate) -> Moved {
        moved(&self.state, chosen(std::slice::from_ref(&c.id)))
    }

    fn refused(&self, c: &CleanupCandidate, code: &str, why: &str) {
        let plan = self
            .state
            .preview_move(chosen(std::slice::from_ref(&c.id)))
            .expect("a review");
        assert_eq!(plan.ready, 0, "{plan:#?}");
        assert!(plan.items[0].note.as_ref().is_some_and(|n| n.contains(why)));
        assert!(plan.items[0].look_again);

        let outcome = self.choose(c);
        assert!(outcome.held.is_empty(), "{outcome:#?}");
        assert_eq!(outcome.refused[0].code, code, "{outcome:#?}");
        assert!(outcome.refused[0].reason.contains(why), "{outcome:#?}");
        assert!(c.path.exists());
    }

    fn look_again(&self, c: &CleanupCandidate) -> Option<CleanupCandidate> {
        let ids = std::slice::from_ref(&c.id);
        let fresh = self.state.refresh_findings(ids).expect("another look");
        let listed = self.at(&c.path);
        assert_eq!(fresh.len(), usize::from(listed.is_some()));
        listed
    }
}

fn says(c: &CleanupCandidate, what: impl Fn(&EvidenceKind) -> bool) -> bool {
    c.evidence.iter().any(|e| what(&e.kind))
}

fn untouched(c: &CleanupCandidate) -> bool {
    says(c, |k| matches!(k, EvidenceKind::UntouchedFor { .. }))
}

const VIEWER: &str = "Library/Application Support/com.oldstudio.viewer";

// ---- leftovers -----------------------------------------------------------------

#[test]
fn a_leftover_stops_being_one_when_its_application_is_back() {
    let bench = Bench::scanned(removed_applications());
    let leftover = bench.found(VIEWER);
    assert_eq!(leftover.category, Category::Ghosts);
    let bench = bench.since(|p| {
        *p = p
            .clone()
            .with_app("Old Studio Viewer", Some("com.oldstudio.viewer"));
    });
    bench.refused(&leftover, "stale", "Old Studio Viewer is installed now");
    assert!(bench.look_again(&leftover).is_none(), "it is no leftover");
    assert!(leftover.path.is_dir());
}

#[test]
fn a_leftover_waits_for_as_long_as_its_application_runs() {
    let bench = Bench::scanned(removed_applications());
    let leftover = bench.found(VIEWER);
    let running = |p: &mut FixedPlatform| *p = p.clone().with_process("com.oldstudio.viewer");
    let bench = bench.since(running);
    bench.refused(&leftover, "in_use", "is running");
    // The list is as it was, and it goes once the application has quit.
    assert!(bench.look_again(&leftover).is_some());
    let bench = bench.since(|p| p.processes.retain(|p| p.name == "finder"));
    assert_eq!(bench.choose(&leftover).held.len(), 1);
}

#[test]
fn nothing_is_a_leftover_while_nobody_knows_what_is_installed() {
    let bench = Bench::scanned(removed_applications());
    let leftover = bench.found(VIEWER);
    let bench = bench.since(|p| p.apps.clear());
    bench.refused(&leftover, "stale", "could not tell which applications");
}

// ---- installers ----------------------------------------------------------------

#[test]
fn an_installer_is_wanted_again_once_its_application_is_gone() {
    let bench = Bench::scanned(old_installers());
    let installer = bench.found("Downloads/Google Chrome.dmg");
    assert_eq!(installer.assessment.eligibility, Eligibility::Suggested);
    let bench = bench.since(|p| {
        p.apps.clear();
        *p = p.clone().with_app("Calculator", None);
    });
    bench.refused(&installer, "stale", "not installed any more");
    let swept = moved(&bench.state, sweep(Some(Category::Installers)));
    assert!(swept.held.iter().all(|r| r.original_path != installer.path));
}

#[test]
fn an_older_installer_only_goes_while_the_newer_one_is_there() {
    let bench = Bench::scanned(old_installers());
    let newest = bench.found("Downloads/Chrome (1).dmg");
    let older = bench.found("Downloads/Chrome (3).dmg");
    assert_eq!(older.assessment.eligibility, Eligibility::Suggested);
    std::fs::write(&newest.path, "half a download").unwrap();
    bench.refused(&older, "stale", "newer copy");
    let swept = moved(&bench.state, sweep(Some(Category::Installers)));
    let kept: Vec<_> = swept.refused.iter().map(|r| &r.display_name).collect();
    assert_eq!(kept.len(), 3, "{swept:#?}");
    assert!(older.path.is_file());
}

#[test]
fn installers_that_are_chosen_together_go_together() {
    let bench = Bench::scanned(old_installers());
    let ids: Vec<String> = (1..=4)
        .map(|n| bench.found(&format!("Downloads/Chrome ({n}).dmg")).id)
        .collect();
    let outcome = moved(&bench.state, chosen(&ids));
    assert_eq!(outcome.held.len(), 4, "{outcome:#?}");
}

#[test]
fn an_older_installer_leaves_the_list_with_the_newer_one_and_comes_back_with_it() {
    let bench = Bench::scanned(old_installers());
    let list = || {
        let mut all: Vec<String> = bench
            .listed()
            .iter()
            .map(|c| format!("{} {:?} {:?}", c.id, c.path, c.evidence))
            .collect();
        all.sort();
        all
    };
    let before = list();
    let newest = bench.found("Downloads/Chrome (1).dmg");
    let record = bench.choose(&newest).held.remove(0);
    for n in 2..=4 {
        let older = bench.world.path(&format!("Downloads/Chrome ({n}).dmg"));
        assert!(bench.at(&older).is_none(), "it may be the last one now");
        assert!(older.is_file());
    }
    bench.state.restore(&[record.id]).unwrap();
    assert_eq!(list(), before);
}

#[test]
fn what_an_installer_installs_is_reason_enough_without_a_newer_copy() {
    let world = old_installers();
    world.file("Downloads/Google Chrome (1).dmg", 300, 9 * MB);
    let bench = Bench::scanned(world);
    let older = bench.found("Downloads/Google Chrome (1).dmg");
    std::fs::remove_file(bench.world.path("Downloads/Google Chrome.dmg")).unwrap();
    assert_eq!(bench.choose(&older).held.len(), 1);
}

// ---- folders nobody recognises -----------------------------------------------------

/// A large folder with a few levels to it.
fn renders() -> World {
    let world = World::new();
    for n in 0..5 {
        world.file(
            &format!("Movies/old-renders/takes/day-{n}/a.mov"),
            400,
            5 * MB,
        );
    }
    world.file("Movies/old-renders/takes/day-1/notes.txt", 400, 100);
    world
}

#[test]
fn a_change_deep_inside_a_folder_is_news() {
    let bench = Bench::scanned(renders());
    let folder = bench
        .listed()
        .into_iter()
        .find(|c| c.category == Category::HeavyStrays && c.path.is_dir())
        .expect("a large folder");
    let deep = folder.path.join("takes/day-1");
    let deep = if deep.is_dir() {
        deep
    } else {
        folder.path.join("day-1")
    };

    // Moved in from somewhere else, with the date it always had.
    let old = bench.world.file("elsewhere/letter.txt", 900, 300);
    a_moment();
    std::fs::rename(&old, deep.join("letter.txt")).unwrap();
    bench.refused(&folder, "stale", "changed since Scuttle looked");
    let folder = bench.look_again(&folder).expect("still large");

    a_moment();
    std::fs::remove_file(deep.join("notes.txt")).unwrap();
    bench.refused(&folder, "stale", "changed since Scuttle looked");
    let folder = bench.look_again(&folder).expect("still large");

    a_moment();
    std::fs::write(deep.join("letter.txt"), "written over").unwrap();
    bench.refused(&folder, "stale", "changed since Scuttle looked");
    let folder = bench.look_again(&folder).expect("still large");

    // What Finder leaves behind when somebody looks inside is no change.
    a_moment();
    std::fs::write(deep.join(".DS_Store"), "view").unwrap();
    std::fs::write(folder.path.join(".DS_Store"), "view").unwrap();
    let outcome = bench.choose(&folder);
    assert_eq!(outcome.held.len(), 1, "{outcome:#?}");
    assert!(!deep.exists());
}

#[test]
fn another_look_says_only_what_still_holds() {
    let bench = Bench::scanned(removed_applications());
    let leftover = bench.found(VIEWER);
    assert!(untouched(&leftover) && leftover.remark.is_some());
    let recent = CautionKind::RecentlyChanged;
    a_moment();
    std::fs::write(leftover.path.join("shadercache/new.bin"), vec![1; 300_000]).unwrap();

    let now = bench.look_again(&leftover).expect("still a leftover");
    assert!(!untouched(&now) && now.remark.is_none(), "{now:#?}");
    assert!(now.assessment.cautions.iter().any(|c| c.kind == recent));
    assert!(now.size > leftover.size);
    assert!(says(&now, |k| matches!(
        k,
        EvidenceKind::ApplicationNotInstalled { .. }
    )));
    assert_eq!(bench.choose(&now).held.len(), 1);
}

#[test]
fn what_scuttle_takes_out_of_a_leftover_does_not_hide_what_others_did_in_it() {
    let bench = Bench::scanned(removed_applications());
    let leftover = bench.found(VIEWER);
    let mut cache = leftover.clone();
    cache.id = format!("{}-cache", leftover.id);
    cache.path = leftover.path.join("shadercache");
    let scan = bench.state.latest_scan_id().unwrap();
    let store = bench.state.store();
    store.save_candidates(&scan, &[cache.clone()]).unwrap();

    let record = bench.choose(&cache).held.remove(0);
    let now = bench.found(VIEWER);
    assert!(now.size < leftover.size);
    assert!(untouched(&now) && now.remark == leftover.remark);
    bench.state.restore(&[record.id]).unwrap();
    assert_eq!(bench.found(VIEWER).size, leftover.size);

    a_moment();
    std::fs::write(leftover.path.join("logs/run.log"), "in use after all").unwrap();
    assert_eq!(bench.choose(&cache).held.len(), 1);
    let now = bench.found(VIEWER);
    assert!(!untouched(&now) && now.remark.is_none(), "{now:#?}");
    let recent = CautionKind::RecentlyChanged;
    assert!(now.assessment.cautions.iter().any(|c| c.kind == recent));
}

#[test]
fn a_folder_an_earlier_version_found_is_looked_at_again_first() {
    let bench = Bench::scanned(removed_applications());
    let mut leftover = bench.found(VIEWER);
    let scan = bench.state.latest_scan_id().unwrap();
    leftover.fingerprint.taken_ns = None;
    bench.state.store().forget_candidate(&leftover.id).unwrap();
    bench
        .state
        .store()
        .save_candidates(&scan, std::slice::from_ref(&leftover))
        .unwrap();
    bench.refused(&leftover, "stale", "cannot tell whether this has changed");
    let now = bench.look_again(&leftover).expect("still a leftover");
    assert!(untouched(&now), "nobody touched it");
    assert_eq!(bench.choose(&now).held.len(), 1);
}

#[test]
fn what_is_not_there_any_more_leaves_the_list() {
    let bench = Bench::scanned(removed_applications());
    let leftover = bench.found(VIEWER);
    std::fs::remove_dir_all(&leftover.path).unwrap();
    let outcome = bench.choose(&leftover);
    assert_eq!(outcome.refused[0].code, "stale", "{outcome:#?}");
    assert!(bench.look_again(&leftover).is_none());

    let mut world = developer_project();
    world.options.include_developer_debris = true;
    world.options.worth_mentioning = MB;
    let bench = Bench::scanned(world);
    let builds: Vec<_> = bench
        .listed()
        .into_iter()
        .filter(|c| c.details.facts.is_some())
        .collect();
    assert!(!builds.is_empty());
    std::fs::remove_dir_all(bench.world.path("code")).unwrap();
    let ids: Vec<String> = builds.iter().map(|c| c.id.clone()).collect();
    assert!(bench.state.refresh_findings(&ids).unwrap().is_empty());
    assert!(builds.iter().all(|c| bench.at(&c.path).is_none()));
}

// ---- shared caches -------------------------------------------------------------------

#[test]
fn a_cache_is_left_alone_once_its_owner_was_started() {
    let mut world = World::new();
    world.file("Library/Caches/owner/big.bin", 40, 60 * MB);
    world.platform = world
        .platform
        .clone()
        .with_process("finder")
        .with_cache_rule(CacheRule {
            owner: "Browser",
            label: "Browser cache",
            path: world.path("Library/Caches/owner"),
            safety: CacheSafety::RegeneratesWhenClosed,
            owner_process: Some("browser"),
            developer_only: false,
        });
    let bench = Bench::scanned(world);
    let cache = bench.found("Library/Caches/owner");
    assert_eq!(cache.assessment.eligibility, Eligibility::Suggested);

    let bench = bench.since(|p| *p = p.clone().with_process("browser helper"));
    bench.refused(&cache, "in_use", "Browser is running");
    assert!(bench.look_again(&cache).is_some(), "it is still a cache");
    let swept = moved(&bench.state, sweep(None));
    assert!(swept.held.is_empty(), "{swept:#?}");
    let bench = bench.since(|p| p.processes.retain(|p| p.name == "finder"));
    assert_eq!(bench.choose(&cache).held.len(), 1);
    assert_eq!(bench.options.roots, bench.world.options.roots);
}
