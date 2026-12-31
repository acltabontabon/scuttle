//! Where things are is not always where they seem to be.
//!
//! People move folders to other drives and leave links behind, launchers keep
//! games among the installed applications, and one place can have two names.
//! None of that may stop a scan, hide something from it, or get anything
//! around the rules.

mod fixtures;

use std::path::Path;
use std::sync::Arc;

use fixtures::*;
use scuttle_core::commands::AppState;
use scuttle_core::model::{Category, CleanupCandidate};
use scuttle_core::platform::testing::FixedPlatform;
use scuttle_core::platform::{KnownLocation, PlatformService};
use scuttle_core::scanning::{roots, ScanOptions, SilentObserver};
use scuttle_core::storage::Settings;

fn started(platform: &FixedPlatform) -> AppState {
    let platform: Arc<dyn PlatformService> = Arc::new(platform.clone());
    AppState::new(platform).expect("app state")
}

/// Scan the way the window does: wherever Settings comes down to.
fn rummage(state: &AppState) -> Vec<CleanupCandidate> {
    let settings = state.store().settings().unwrap();
    let options = roots::resolve(state.platform().as_ref(), &settings);
    let id = state.start_scan(&options).expect("start");
    state
        .run_scan_with(&id, options, &SilentObserver)
        .expect("scan");
    state.store().candidates_for_scan(&id).unwrap()
}

fn looks_in(world: &mut World, places: &[&str]) {
    world.platform.usual_places = places
        .iter()
        .map(|rel| KnownLocation::new(rel, world.home.join(rel)))
        .collect();
}

#[test]
fn a_game_library_among_the_applications_is_open_and_nothing_around_it_is() {
    // `C:\Program Files (x86)\Steam`, on every computer the tests run on.
    let mut world = abandoned_game_in("Applications/Steam");
    world.platform = world
        .platform
        .clone()
        .with_install_container("Applications");
    world.dir("Downloads");
    looks_in(&mut world, &["Downloads"]);
    for n in 0..8 {
        for around in ["Steam/appcache/shadercache", "Editor/shadercache"] {
            world.file(&format!("Applications/{around}/{n}.bin"), 300, 5 * MB);
        }
    }

    let state = started(&world.platform);
    let found = rummage(&state);
    let library = world.path("Applications/Steam/steamapps/common");
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found.iter().all(|c| c.path.starts_with(&library)));
    assert!(found.iter().all(|c| c.category == Category::Games));

    let ids: Vec<String> = found.iter().map(|c| c.id.clone()).collect();
    let done = moved(&state, chosen(&ids));
    assert_eq!(done.held.len(), 2, "{done:#?}");
    assert!(!library.join("Cyberpunk 2077").exists());
    assert!(library.join("Old RPG/saves/slot1.sav").exists());
    assert!(library.join("Hades/game.pak").exists());

    // Steam goes too. What came out of its library can still go back there.
    let mut platform = world.platform.clone();
    platform.libraries.clear();
    let state = started(&platform);
    let records: Vec<String> = done.held.iter().map(|r| r.id.clone()).collect();
    for back in state.restore(&records).unwrap() {
        assert!(back.refusal.is_none(), "{back:?}");
    }
    assert!(library.join("Cyberpunk 2077/logs/run.log").exists());
    assert!(library.join("Old RPG/shadercache/0.bin").exists());
}

#[test]
fn a_folder_that_moved_to_another_drive_is_cleaned_where_it_is_now() {
    let mut world = World::new();
    world.platform = world
        .platform
        .clone()
        .with_app("Google Chrome", Some("com.google.Chrome"));
    let bigger = world.root().join("bigger/Downloads");
    std::fs::create_dir_all(&bigger).unwrap();
    let installer = bigger.join("Google Chrome.dmg");
    std::fs::write(&installer, vec![7; 12 * MB as usize]).unwrap();
    age(&installer, 200);
    let link = world.symlink("Downloads", &bigger);
    looks_in(&mut world, &["Downloads"]);

    let state = started(&world.platform);
    let found = rummage(&state);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0]
        .path
        .ends_with("bigger/Downloads/Google Chrome.dmg"));
    let done = moved(&state, chosen(std::slice::from_ref(&found[0].id)));
    assert_eq!(done.held.len(), 1, "{done:#?}");
    assert!(!installer.exists());
    state.restore(&[done.held[0].id.clone()]).unwrap();
    assert!(installer.exists());
    assert!(link.is_symlink(), "the link itself is nobody's business");
}

#[test]
fn one_folder_that_cannot_be_looked_at_does_not_stop_the_others() {
    let mut world = old_installers();
    world.dir("Desktop");
    world.symlink("Pictures/Screenshots", Path::new("/nowhere/at/all"));
    looks_in(
        &mut world,
        &["Downloads", "Desktop", "Pictures/Screenshots"],
    );
    let state = started(&world.platform);
    state
        .store()
        .save_settings(&Settings {
            added_roots: vec![world.dir("Dropbox/Installers")],
            ..Default::default()
        })
        .unwrap();
    assert!(!rummage(&state).is_empty());
    let said = state.findings().unwrap().incomplete;
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].contains("leads to a folder that is not there"));
    assert!(said[1].contains("is protected (Cloud sync folder)"));
}

#[test]
fn a_second_name_for_a_place_does_not_get_anything_around_the_rules() {
    let mut world = old_installers();
    let home = world.root().join("home");
    let startup_drive = world.root().join("start-up drive");
    let link = || {
        #[cfg(unix)]
        std::os::unix::fs::symlink(&home, &startup_drive).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(&home, &startup_drive).unwrap();
    };
    looks_in(&mut world, &[]);
    link();
    let named = startup_drive.join("rummager/Downloads");
    let options = |root: &Path| ScanOptions {
        roots: vec![root.to_path_buf()],
        ..world.options.clone()
    };
    let scan = |state: &AppState, options: ScanOptions| {
        let id = state.start_scan(&options).unwrap();
        state.run_scan_with(&id, options, &SilentObserver).unwrap();
        state.store().candidates_for_scan(&id).unwrap()
    };
    // Settings turns such a name into the usual one. A scan that is sent
    // there all the same lists nothing under it.
    let state = started(&world.platform);
    assert!(scan(&state, options(&named)).is_empty());

    // The name may also come to mean something else once the scan is over.
    remove_link(&startup_drive);
    let copy = named.join("Google Chrome.dmg");
    std::fs::create_dir_all(&named).unwrap();
    std::fs::copy(world.path("Downloads/Google Chrome.dmg"), &copy).unwrap();
    age(&copy, 200);
    let found = scan(&state, options(&named));
    assert_eq!(found.len(), 1, "{found:#?}");
    std::fs::rename(&startup_drive, world.root().join("aside")).unwrap();
    link();
    let refused = at_the_gate(&state, &found[0]).unwrap_err().to_string();
    assert!(refused.contains("passes through a link"), "{refused}");
    assert!(world.path("Downloads/Google Chrome.dmg").exists());
}

fn remove_link(link: &Path) {
    #[cfg(unix)]
    std::fs::remove_file(link).unwrap();
    #[cfg(windows)]
    std::fs::remove_dir(link).unwrap();
}
