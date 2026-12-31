//! Scuttle's own notes are files too, and files get damaged. When that
//! happens nothing may be moved on the strength of what is left of them, and
//! nothing that is held may be lost.

#[path = "support/developer_home.rs"]
mod developer_home;
mod fixtures;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use developer_home::DeveloperHome;
use fixtures::{chosen, moved, sweep};
use scuttle_core::commands::AppState;
use scuttle_core::platform::caches::{CacheRule, CacheSafety};
use scuttle_core::platform::testing::FixedPlatform;
use scuttle_core::platform::PlatformService;
use scuttle_core::results::{level_of, Level};
use scuttle_core::scanning::{ScanOptions, SilentObserver};
use scuttle_core::storage::{QuarantineRecord, RecordMode};

struct Notes {
    home: DeveloperHome,
    platform: Arc<dyn PlatformService>,
    options: ScanOptions,
    _tmp: tempfile::TempDir,
}

impl Notes {
    fn new() -> Notes {
        #[cfg(target_os = "macos")]
        let tmp = tempfile::tempdir_in("/private/tmp").unwrap();
        #[cfg(not(target_os = "macos"))]
        let tmp = tempfile::tempdir().unwrap();
        let home = DeveloperHome::new(tmp.path().join("home/me"), 128 * 1024, 0);
        home.furnish();
        std::fs::create_dir_all(home.at("Library/Caches")).unwrap();
        let platform: Arc<dyn PlatformService> = Arc::new(
            FixedPlatform::new(&home.root)
                .with_app("Calculator", Some("org.example.calculator"))
                .with_process("finder")
                .with_cache_rule(CacheRule {
                    owner: "Owner",
                    label: "Owner cache",
                    path: home.at("Library/Caches/owner"),
                    safety: CacheSafety::Regenerates,
                    owner_process: None,
                    developer_only: false,
                }),
        );
        Notes {
            options: ScanOptions {
                roots: vec![home.at("Documents"), home.at("Library/Caches")],
                developer_roots: vec![home.at("Code")],
                include_developer_debris: true,
                everywhere: true,
                worth_mentioning: 64 * 1024,
                ..Default::default()
            },
            platform,
            home,
            _tmp: tmp,
        }
    }

    fn start(&self) -> AppState {
        AppState::new(self.platform.clone()).expect("Scuttle starts")
    }

    fn scan(&self, state: &AppState) {
        let id = state.start_scan(&self.options).expect("start");
        state
            .run_scan_with(&id, self.options.clone(), &SilentObserver)
            .expect("scan");
    }

    fn database(&self) -> PathBuf {
        self.home.at(".scuttle/scuttle.db")
    }

    fn files(&self) -> BTreeMap<PathBuf, blake3::Hash> {
        walkdir::WalkDir::new(&self.home.root)
            .into_iter()
            .filter_entry(|e| e.file_name() != ".scuttle")
            .map(|e| e.unwrap())
            .filter(|e| e.file_type().is_file())
            .map(|e| {
                let bytes = std::fs::read(e.path()).unwrap();
                (e.into_path(), blake3::hash(&bytes))
            })
            .collect()
    }
}

fn set_aside(database: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(database.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "db") && p != database)
        .collect()
}

#[test]
fn a_damaged_database_is_put_aside_and_everything_held_can_still_be_put_back() {
    let notes = Notes::new();
    // Something of every kind: whole folders, pieces of folders, and the files
    // of a cache whose folder stays.
    for n in 0..450 {
        let file = format!("Library/Caches/owner/d{}/{n}.bin", n % 5);
        notes.home.piece(&file, 40);
    }
    let before = notes.files();
    let state = notes.start();
    assert!(!state.started_over());
    notes.scan(&state);
    let done = moved(&state, sweep(None));
    assert!(done.refused.is_empty(), "{:#?}", done.refused);
    for mode in [RecordMode::Whole, RecordMode::Parts, RecordMode::Contents] {
        assert!(done.held.iter().any(|r| r.mode == mode), "{mode:?}");
    }
    let after = notes.files();
    drop(state);

    // First the file is no database at all; then one with a torn middle.
    for tear in [false, true] {
        let mut bytes = std::fs::read(notes.database()).unwrap();
        let end = if tear { bytes.len() } else { 4096 };
        let start = if tear { bytes.len() / 3 } else { 0 };
        bytes[start..end].fill(0x5a);
        for name in ["scuttle.db-wal", "scuttle.db-shm"] {
            let _ = std::fs::remove_file(notes.database().with_file_name(name));
        }
        std::fs::write(notes.database(), &bytes).unwrap();

        let earlier = set_aside(&notes.database());
        let state = notes.start();
        assert!(state.started_over());
        let mut aside = set_aside(&notes.database());
        aside.retain(|p| !earlier.contains(p));
        assert_eq!(aside.len(), 1, "{aside:?}");
        assert_eq!(std::fs::read(&aside[0]).unwrap(), bytes);

        let records = state.store().held_quarantine().unwrap();
        assert_eq!(records.len(), done.held.len());
        for record in &done.held {
            let now = records.iter().find(|r| r.id == record.id).unwrap();
            let told = |r: &QuarantineRecord| (r.size, r.item_count, r.mode, r.status);
            assert_eq!(told(now), told(record), "{}", record.display_name);
        }
        // What had been agreed about them is lost, so only a person decides.
        assert!(records.iter().all(|r| r.keep));
        let drawer = state.quarantine().unwrap();
        assert_eq!(drawer.sweep_expired(i64::MAX, || Some(())).unwrap(), 0);
        assert_eq!(notes.files(), after, "starting over moved something");
    }

    let state = notes.start();
    assert!(!state.started_over(), "the new database is a sound one");
    for record in state.store().held_quarantine().unwrap() {
        let back = state.quarantine().unwrap().restore(&record.id, 0).unwrap();
        assert_eq!((back.renamed, back.remaining), (false, 0), "{record:?}");
    }
    assert_eq!(notes.files(), before);
    notes.scan(&state);
    assert_eq!(moved(&state, sweep(None)).held.len(), done.held.len());
}

/// What a finding says about itself is never enough. Whatever can still be
/// recognised for what it was may go; nothing else, and nothing in its place.
#[test]
fn a_damaged_finding_moves_nothing_it_was_not_about() {
    let nothing_goes = [
        ("details", "'{\"facts\": {\"ver'"),
        ("details", "'null'"),
        ("target_kind", "'constellation'"),
        ("path", "'../../../etc'"),
        ("path", "''"),
        ("size", "'enormous'"),
        ("size", "-5"),
    ];
    // What something is called, or when the folder itself was last written,
    // matters less than what is in it, and that is looked at again.
    let checked_anyway = [
        ("fingerprint", "'?'"),
        ("category", "'treasure'"),
        ("detector", "''"),
        ("display_name", "''"),
    ];
    let notes = Notes::new();
    let before = notes.files();
    let state = notes.start();
    let edit = rusqlite::Connection::open(notes.database()).unwrap();
    for (n, (column, value)) in nothing_goes.into_iter().chain(checked_anyway).enumerate() {
        notes.scan(&state);
        let sound = state.findings().unwrap();
        assert!(sound.incomplete.is_empty(), "{:?}", sound.incomplete);
        let scan = sound.scan_id.unwrap();
        let good = state.store().candidates_for_scan(&scan).unwrap();
        let recommended = good.iter().filter(|c| level_of(c) == Level::Recommended);
        let (ids, places): (Vec<String>, Vec<Vec<PathBuf>>) = recommended
            .map(|c| (c.id.clone(), c.moving_paths()))
            .unzip();
        assert!(ids.len() > 10);
        edit.execute(
            &format!("UPDATE findings SET {column} = {value} WHERE scan_id = ?1"),
            [&scan],
        )
        .unwrap();

        let now = state.findings().unwrap();
        let shown: u64 = now.results.groups.iter().map(|g| g.count).sum();
        assert!(
            shown as usize == good.len() || !now.incomplete.is_empty(),
            "{column} = {value}: only {shown} shown, and nothing said about it"
        );

        let mut held = moved(&state, sweep(None)).held;
        held.extend(moved(&state, chosen(&ids)).held);
        if n < nothing_goes.len() {
            assert!(held.is_empty(), "{column} = {value}: {held:#?}");
        }
        for gone in before.keys().filter(|path| !path.exists()) {
            assert!(
                places.iter().flatten().any(|place| gone.starts_with(place)),
                "{column} = {value} took {}",
                gone.display()
            );
        }
        for record in held {
            state.quarantine().unwrap().restore(&record.id, 0).unwrap();
        }
        assert_eq!(notes.files(), before, "{column} = {value}");
    }
}
