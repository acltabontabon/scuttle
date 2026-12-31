//! The Drawer on real drives other than the one home is on.
//!
//! What a filesystem can do differs: most sticks and external drives cannot
//! rename without replacing, and have neither permissions nor file numbers
//! that mean much. `scripts/test-volumes.sh` makes small disk images of
//! several kinds and runs this on each of them.

mod fixtures;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fixtures::*;
use scuttle_core::commands::AppState;
use scuttle_core::model::TargetKind;
use scuttle_core::platform::PlatformService;
use scuttle_core::quarantine::drawers::FOLDER;
use scuttle_core::scanning::SilentObserver;
use scuttle_core::space::volume_usage;

fn volumes() -> Vec<PathBuf> {
    std::env::var_os("SCUTTLE_TEST_VOLUMES")
        .map(|all| std::env::split_paths(&all).collect())
        .unwrap_or_default()
}

fn everything(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .map(|e| e.unwrap().path().to_path_buf())
        // What macOS keeps beside files on drives that cannot hold it.
        .filter(|p| !p.file_name().unwrap().to_string_lossy().starts_with("._"))
        .map(|p| {
            let bytes = p.is_file().then(|| std::fs::read(&p).unwrap());
            (p, bytes)
        })
        .collect()
}

#[test]
#[ignore = "needs volumes to work on; run scripts/test-volumes.sh"]
fn builds_on_another_drive_are_held_there_put_back_and_removed() {
    let volumes = volumes();
    assert!(!volumes.is_empty(), "SCUTTLE_TEST_VOLUMES names none");
    for volume in volumes {
        eprintln!("on {}", volume.display());
        let mut world = developer_project();
        let code = volume.join("Code");
        let app = code.join("app");
        let file = |rel: &str, days: i64, size: u64| {
            world.file(app.join(rel).to_str().unwrap(), days, size)
        };
        file("src/main.rs", 0, 20);
        for profile in ["debug", "release"] {
            let days = if profile == "debug" { 0 } else { 60 };
            file(&format!("target/{profile}/.cargo-lock"), days, 0);
            file(
                &format!("target/{profile}/deps/libapp-1a.rlib"),
                days,
                2 * MB,
            );
            file(
                &format!("target/{profile}/incremental/app-3c/s-x/work.bin"),
                days,
                MB,
            );
            file(
                &format!("target/{profile}/incremental/old-3c/s-x/work.bin"),
                60,
                MB,
            );
            file(&format!("target/{profile}/app"), days, MB);
            file(&format!("target/{profile}/app.d"), days, 0);
        }
        std::fs::write(app.join("Cargo.toml"), "[package]\nname = \"app\"\n").unwrap();
        std::fs::write(app.join("Cargo.lock"), "version = 4\n").unwrap();
        std::fs::write(
            app.join("target/CACHEDIR.TAG"),
            "Signature: 8a477f597d28d172789f06886806bc55\n# created by cargo\n",
        )
        .unwrap();
        std::fs::write(app.join("target/.rustc_info.json"), "{}").unwrap();

        world.options.roots = vec![code.clone()];
        world.options.include_developer_debris = true;
        world.options.worth_mentioning = 512 * 1024;
        let platform: Arc<dyn PlatformService> = Arc::new(world.platform.clone());
        let state = AppState::new(platform).unwrap();
        let scan = || {
            let id = state.start_scan(&world.options).unwrap();
            state
                .run_scan_with(&id, world.options.clone(), &SilentObserver)
                .unwrap();
            state.store().candidates_for_scan(&id).unwrap()
        };

        let before = everything(&app);
        let found = scan();
        assert!(
            found.iter().any(|c| c.target_kind == TargetKind::Set),
            "{found:#?}"
        );
        let swept = moved(&state, sweep(None));
        assert!(swept.refused.is_empty(), "{swept:#?}");
        assert!(swept.held.len() >= 2, "{swept:#?}");
        let drawer = volume.join(FOLDER);
        for record in &swept.held {
            assert!(record.stored_path.starts_with(&drawer), "{record:#?}");
            state.quarantine().unwrap().restore(&record.id, 0).unwrap();
        }
        assert_eq!(everything(&app), before);

        scan();
        let swept = moved(&state, sweep(None));
        let ids: Vec<String> = swept.held.iter().map(|r| r.id.clone()).collect();
        let free = || volume_usage(&volume).unwrap().1;
        let full = free();
        let removed = state.remove_permanently(&ids, &|_| {}).unwrap();
        assert!(removed.failed.is_empty(), "{removed:#?}");
        assert!(removed.bytes >= 5 * MB, "{removed:#?}");
        // Drives need a moment, and give back a little more or less than the
        // files said they took.
        let mut gained = 0;
        for _ in 0..50 {
            gained = free().saturating_sub(full);
            if gained + MB >= removed.bytes {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        eprintln!("said {} bytes, the drive gained {gained}", removed.bytes);
        assert!(gained + MB >= removed.bytes);
        assert!(app.join("target/debug/app").is_file());
        assert!(app.join("src/main.rs").is_file());
    }
}

/// A small drive of its own, mounted where a test wants it.
#[cfg(target_os = "macos")]
struct Mounted(PathBuf);

#[cfg(target_os = "macos")]
impl Mounted {
    fn at(image: &Path, place: PathBuf) -> Mounted {
        hdiutil(&["attach", "-nobrowse", "-mountpoint"], &[&place, image]);
        Mounted(place)
    }
}

#[cfg(target_os = "macos")]
impl Drop for Mounted {
    fn drop(&mut self) {
        hdiutil(&["detach", "-force"], &[&self.0]);
    }
}

#[cfg(target_os = "macos")]
fn hdiutil(what: &[&str], places: &[&Path]) {
    let done = (0..3).any(|attempt| {
        // On a busy machine the first attempt can fail with "Resource busy".
        std::thread::sleep(std::time::Duration::from_secs(attempt));
        std::process::Command::new("hdiutil")
            .args(what)
            .args(places)
            .arg("-quiet")
            .status()
            .unwrap()
            .success()
    });
    assert!(done, "hdiutil {what:?} {places:?}");
}

/// Moving a folder would take the drive along, and deleting the folder would
/// empty the drive.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "mounts a disk image; run scripts/test-volumes.sh"]
fn a_drive_mounted_inside_a_folder_is_not_part_of_it() {
    let mut world = World::new();
    for n in 0..5 {
        world.file(&format!("Movies/renders/day-{n}/a.mov"), 400, 5 * MB);
    }
    let place = world.dir("Movies/renders/day-1/drive");
    let image = world.root().join("inner.dmg");
    hdiutil(
        &["create", "-size", "12m", "-fs", "APFS", "-volname", "Inner"],
        &[&image],
    );
    let drive = Mounted::at(&image, place.clone());
    std::fs::write(place.join("precious.txt"), "on another drive").unwrap();
    drop(drive);

    world.options.heavy_threshold = 20 * MB;
    let platform: Arc<dyn PlatformService> = Arc::new(world.platform.clone());
    let state = AppState::new(platform).unwrap();
    let id = state.start_scan(&world.options).unwrap();
    state
        .run_scan_with(&id, world.options.clone(), &SilentObserver)
        .unwrap();
    let found = state.store().candidates_for_scan(&id).unwrap();
    let folder = found
        .iter()
        .find(|c| c.path.is_dir() && place.starts_with(&c.path))
        .unwrap_or_else(|| panic!("{found:#?}"));
    let choice = || chosen(std::slice::from_ref(&folder.id));

    let drive = Mounted::at(&image, place.clone());
    let outcome = moved(&state, choice());
    assert!(outcome.held.is_empty(), "{outcome:#?}");
    assert_eq!(outcome.refused[0].code, "refused");
    assert!(outcome.refused[0].reason.contains("a mounted drive"));
    assert!(place.join("precious.txt").is_file());
    drop(drive);

    // Mounted in what is in the Drawer already.
    let held = moved(&state, choice()).held.remove(0);
    let below = place.strip_prefix(&folder.path).unwrap();
    let place = held.stored_path.join(below);
    let drive = Mounted::at(&image, place.clone());
    let ids = std::slice::from_ref(&held.id);
    let removed = state.remove_permanently(ids, &|_| {}).unwrap();
    assert_eq!(removed.removed, 0, "{removed:#?}");
    assert!(removed.failed[0].reason.contains("Eject it first"));
    assert!(place.join("precious.txt").is_file());
    drop(drive);
    let removed = state.remove_permanently(ids, &|_| {}).unwrap();
    assert_eq!(removed.removed, 1, "{removed:#?}");
    assert!(!held.stored_path.exists());
}
