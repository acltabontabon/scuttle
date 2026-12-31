//! Pieces of a build going into the Drawer and coming back, Drawers on other
//! drives, and removing things for good.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::contents::Unobserved;
use super::drawers::FOLDER;
use super::transfer::{Ctl, FailureKind, Faults, Step};
use super::volume::testing;
use super::*;
use crate::detectors::test_support::set_age;
use crate::model::CleanupCandidate;
use crate::safety::Bidding;
use crate::storage::{journal, QuarantineStatus};
use crate::workshop::tests::{get, parts, World, PIECE};

struct Bench {
    w: World,
    store: Arc<Store>,
    drawer: Quarantine,
}

/// Do something at each step of a move, or fail it.
struct When<F>(F);

impl<F: Fn(Step) -> Option<std::io::Error>> Faults for When<F> {
    fn at(&self, step: Step) -> Option<std::io::Error> {
        (self.0)(step)
    }
}

/// A second drive, as far as this thread is concerned.
struct OtherDrive;

impl OtherDrive {
    fn at(path: &Path) -> OtherDrive {
        testing::OTHER.with(|o| *o.borrow_mut() = Some(path.to_path_buf()));
        OtherDrive
    }
}

impl Drop for OtherDrive {
    fn drop(&mut self) {
        testing::OTHER.with(|o| *o.borrow_mut() = None);
    }
}

const DEBUG: &str = "Code/app/target/debug";

impl Bench {
    /// A project in use every day, with a compiler it has moved on from.
    fn new() -> Bench {
        let w = World::new();
        w.rust("Code/app", 0);
        w.file(&format!("{DEBUG}/.cargo-build-lock"), 0, "");
        w.unit(DEBUG, "serde", "00000000000000aa", 111, 40);
        w.unit(DEBUG, "app", "00000000000000ab", 111, 35);
        w.unit(DEBUG, "app", "00000000000000bb", 222, 0);
        Bench::of(w)
    }

    fn of(w: World) -> Bench {
        let store = Arc::new(Store::in_memory().unwrap());
        let root = w.h.scratch().join("drawer");
        fs::create_dir_all(&root).unwrap();
        Bench {
            drawer: Quarantine::new(root, store.clone(), 14),
            store,
            w,
        }
    }

    fn old_compiler(&self) -> CleanupCandidate {
        get(&self.w.scan(), "Debug output from another Rust version").clone()
    }

    fn hold(
        &self,
        c: &CleanupCandidate,
        ctl: &Ctl<'_>,
    ) -> crate::Result<contents::ContentsOutcome> {
        self.w
            .at_the_gate(Bidding::User, vec!["finder".into()], |ctx| {
                self.drawer.hold_parts(c, ctx, 1000, ctl, &Unobserved)
            })
    }

    fn hold_file(&self, path: &Path) -> crate::Result<QuarantineRecord> {
        let mut c = crate::model::testing::candidate("file", path);
        c.fingerprint = safety::observe(path).unwrap();
        c.size = c.fingerprint.size;
        self.w.at_the_gate(Bidding::User, Vec::new(), |ctx| {
            self.drawer.hold(&c, ctx, 1000)
        })
    }

    fn status(&self, id: &str) -> QuarantineStatus {
        self.store.quarantine_record(id).unwrap().status
    }
}

/// Everything in a folder with its contents, to compare before and after.
fn everything(dir: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut all: Vec<_> = walkdir::WalkDir::new(dir)
        .into_iter()
        .map(|e| e.unwrap().path().to_path_buf())
        .map(|p| {
            let bytes = p.is_file().then(|| fs::read(&p).unwrap());
            (p, bytes)
        })
        .collect();
    all.sort();
    all
}

#[test]
fn pieces_leave_and_come_back_and_their_folder_never_moves() {
    let b = Bench::new();
    let before = everything(&b.w.at("Code/app"));
    let old = b.old_compiler();
    let pieces: Vec<String> = parts(&old).iter().map(|p| p.to_string()).collect();
    assert_eq!(pieces.len(), 2);

    let done = b.hold(&old, &Ctl::none()).unwrap();
    let record = done.record.unwrap();
    assert_eq!((done.tally.moved, done.unmoved), (2, 0));
    assert_eq!(record.mode, RecordMode::Parts);
    assert_eq!((record.item_count, record.size), (2, old.size));
    assert_eq!(record.original_path, b.w.at(DEBUG));
    assert_eq!(record.details.origin.as_ref().unwrap().name, "app");
    for piece in &pieces {
        assert!(!b.w.at(DEBUG).join(piece).exists());
        assert!(record.stored_path.join(piece).is_dir());
    }
    // What the project uses is all still there.
    assert!(b
        .w
        .at(DEBUG)
        .join("build/app/00000000000000bb/out/libapp.rlib")
        .is_file());

    let back = b.drawer.restore(&record.id, 2000).unwrap();
    assert_eq!((back.restored, back.remaining, back.renamed), (2, 0, false));
    assert_eq!(everything(&b.w.at("Code/app")), before);
    assert_eq!(b.status(&record.id), QuarantineStatus::Restored);
    assert!(!b.drawer.root().join(&record.id).exists());
}

#[test]
fn the_folder_around_the_pieces_is_never_moved_whole() {
    let b = Bench::new();
    let old = b.old_compiler();
    let refused =
        b.w.at_the_gate(Bidding::User, vec!["finder".into()], |ctx| {
            b.drawer.hold(&old, ctx, 1000)
        })
        .unwrap_err();
    assert_eq!(refused.code(), "refused", "{refused}");
    assert!(b.w.at(DEBUG).join("build/app/00000000000000bb").is_dir());
}

#[test]
fn a_piece_that_was_built_again_is_not_overwritten_by_the_old_one() {
    let b = Bench::new();
    let old = b.old_compiler();
    let record = b.hold(&old, &Ctl::none()).unwrap().record.unwrap();
    let again = b.w.piece(
        &format!("{DEBUG}/build/serde/00000000000000aa/out/new.rlib"),
        0,
    );

    let back = b.drawer.restore(&record.id, 2000).unwrap();
    assert_eq!((back.restored, back.renamed), (2, true));
    assert!(again.is_file());
    let beside =
        b.w.at(DEBUG)
            .join("build/serde/00000000000000aa (restored)");
    assert!(beside.join("out/libserde.rlib").is_file());
}

#[cfg(unix)]
#[test]
fn a_piece_reached_through_a_link_stays_where_it_is() {
    use std::os::unix::fs::symlink;
    let b = Bench::new();
    let old = b.old_compiler();
    // Between the check and the move, the way to one piece became a link.
    let elsewhere = b.w.at("Documents/serde");
    fs::create_dir_all(b.w.at("Documents")).unwrap();
    let way = b.w.at(DEBUG).join("build/serde");
    let swap = When(|step| {
        if step == Step::Rename && !elsewhere.exists() {
            fs::rename(&way, &elsewhere).unwrap();
            symlink(&elsewhere, &way).unwrap();
        }
        None
    });
    let ctl = Ctl {
        faults: Some(&swap),
        ..Ctl::default()
    };
    // The first piece moves and the swap happens underneath it.
    let done = b.hold(&old, &ctl).unwrap();
    assert_eq!(done.tally.moved + done.unmoved, 2);
    assert_eq!(done.unmoved, 1, "{done:?}");
    assert_eq!(
        done.issues.groups()[0].kind,
        FailureKind::Unsafe,
        "{done:?}"
    );
    assert!(elsewhere
        .join("00000000000000aa/out/libserde.rlib")
        .is_file());
}

#[test]
fn stopping_keeps_what_moved_and_leaves_the_rest() {
    let b = Bench::new();
    let old = b.old_compiler();
    b.store
        .begin_scan("s", crate::storage::ScanKind::Full, &Default::default(), 0)
        .unwrap();
    b.store
        .save_candidates("s", std::slice::from_ref(&old))
        .unwrap();
    let stop = std::sync::atomic::AtomicBool::new(false);
    let after_first = When(|_| {
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        None
    });
    let ctl = Ctl {
        cancel: Some(&stop),
        faults: Some(&after_first),
        ..Ctl::default()
    };
    let done = b.hold(&old, &ctl).unwrap();
    assert!(done.cancelled);
    assert_eq!((done.tally.moved, done.unmoved), (1, 1));
    // Still listed, for what is left of it.
    assert!(b.store.candidate(&old.id).is_ok());
    let record = done.record.unwrap();
    b.drawer.restore(&record.id, 2000).unwrap();
    assert!(b.w.at(DEBUG).join("build/serde/00000000000000aa").is_dir());
    assert!(b.w.at(DEBUG).join("build/app/00000000000000ab").is_dir());
}

#[test]
fn a_crash_between_two_pieces_loses_neither() {
    let b = Bench::new();
    let old = b.old_compiler();
    let record = b.hold(&old, &Ctl::none()).unwrap().record.unwrap();
    // As it would be had Scuttle died after moving one of two pieces: the
    // record says moving, both are pending, one is still in place.
    let first = "build/app/00000000000000ab";
    let stored = record.stored_path.join(first);
    fs::rename(&stored, b.w.at(DEBUG).join(first)).unwrap();
    let pending: Vec<(String, u64)> = old
        .details
        .parts
        .iter()
        .map(|p| (p.rel.clone(), p.size))
        .collect();
    b.store.journal_add(&record.id, &pending).unwrap();
    b.store
        .set_record_status(&record.id, QuarantineStatus::Moving)
        .unwrap();
    assert!(b.store.held_quarantine().unwrap().is_empty());

    let report = b.drawer.reconcile(3000).unwrap();
    assert_eq!((report.settled, report.attention), (1, 0));
    let held = b.store.held_quarantine().unwrap();
    assert_eq!((held[0].item_count, held[0].size), (1, pending[1].1));

    // And had it died while putting the other one back.
    b.store
        .journal_set(
            &record.id,
            &[("build/serde/00000000000000aa".into(), journal::RESTORING)],
        )
        .unwrap();
    b.store
        .set_record_status(&record.id, QuarantineStatus::Restoring)
        .unwrap();
    b.drawer.reconcile(3000).unwrap();
    assert_eq!(b.status(&record.id), QuarantineStatus::Held);
    b.drawer.restore(&record.id, 4000).unwrap();
    assert!(b
        .w
        .at(DEBUG)
        .join("build/serde/00000000000000aa/out/libserde.rlib")
        .is_file());
}

#[test]
fn a_changed_piece_stops_the_whole_finding() {
    let b = Bench::new();
    let old = b.old_compiler();
    b.w.piece(
        &format!("{DEBUG}/build/serde/00000000000000aa/out/late.o"),
        0,
    );
    let refused = b.hold(&old, &Ctl::none()).unwrap_err();
    assert_eq!(refused.code(), "stale", "{refused}");
    assert!(b.store.held_quarantine().unwrap().is_empty());
    assert_eq!(fs::read_dir(b.drawer.root()).unwrap().count(), 0);
}

// ---- other drives -----------------------------------------------------------

#[test]
fn what_is_on_another_drive_is_held_on_that_drive() {
    let b = Bench::new();
    let old = b.old_compiler();
    let drive = b.w.at("Code");
    let _other = OtherDrive::at(&drive);
    // Looking ahead makes nothing.
    assert_eq!(
        b.drawer.planned_drawer(&old.path).unwrap(),
        drive.join(FOLDER)
    );
    assert!(!drive.join(FOLDER).exists());

    let record = b.hold(&old, &Ctl::none()).unwrap().record.unwrap();
    let there = drive.join(FOLDER);
    assert!(
        record.stored_path.starts_with(&there),
        "{:?}",
        record.stored_path
    );
    assert_eq!(fs::read_dir(b.drawer.root()).unwrap().count(), 0);
    assert_eq!(b.store.drawers().unwrap(), std::slice::from_ref(&there));
    // It says what it is, and stays out of repositories and scans.
    assert!(fs::read_to_string(there.join("About this folder.txt"))
        .unwrap()
        .contains("Scuttle"));
    assert_eq!(fs::read_to_string(there.join(".gitignore")).unwrap(), "*\n");
    assert!(b
        .w
        .h
        .context()
        .protected
        .is_protected(&there.join("anything")));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&there).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }

    // A second thing goes to the same place.
    let file = b.w.piece("Code/old.bin", 90);
    let second = b.hold_file(&file).unwrap();
    assert!(second.stored_path.starts_with(&there));

    // Everything works from there, also for a Scuttle that was restarted.
    let later = Quarantine::new(b.drawer.root().to_path_buf(), b.store.clone(), 14);
    later.restore(&record.id, 2000).unwrap();
    assert!(b.w.at(DEBUG).join("build/serde/00000000000000aa").is_dir());
    assert_eq!(later.purge(&second.id, 2000).unwrap(), PIECE as u64);
    assert!(!second.stored_path.exists());
}

#[cfg(unix)]
#[test]
fn a_drawer_on_another_drive_is_found_again_when_the_list_of_them_is_lost() {
    let b = Bench::new();
    let drive = b.w.at("Code");
    let _other = OtherDrive::at(&drive);
    let file = b.w.piece("Code/old.bin", 90);
    let held = b.hold_file(&file).unwrap();

    // A database begun again, and the same two drives.
    let store = Arc::new(Store::in_memory().unwrap());
    let drawer = Quarantine::new(b.drawer.root().to_path_buf(), store.clone(), 14);
    assert_eq!(drawer.readopt(&[]).unwrap(), 0);
    let without_one = b.w.at("Documents");
    assert_eq!(drawer.readopt(&[without_one, drive]).unwrap(), 1);
    let again = store.quarantine_record(&held.id).unwrap();
    assert_eq!(
        (again.status, again.keep),
        (QuarantineStatus::Held, true),
        "only a person decides about it now"
    );
    assert_eq!(drawer.restore(&held.id, 0).unwrap().path, file);
    assert!(file.exists());
}

#[cfg(unix)]
#[test]
fn where_the_top_of_a_drive_is_not_ours_the_next_folder_down_is_used() {
    use std::os::unix::fs::PermissionsExt;
    let b = Bench::new();
    let file = b.w.piece("Code/shared/mine/old.bin", 90);
    let drive = b.w.at("Code");
    let _other = OtherDrive::at(&drive);
    let lock = |mode: u32, dir: &str| {
        fs::set_permissions(b.w.at(dir), fs::Permissions::from_mode(mode)).unwrap()
    };
    lock(0o555, "Code");
    lock(0o555, "Code/shared");
    let planned = b.drawer.planned_drawer(&file).unwrap();
    let record = b.hold_file(&file).unwrap();
    assert_eq!(planned, b.w.at("Code/shared/mine").join(FOLDER));
    assert!(record.stored_path.starts_with(&planned));

    // And if there is no such folder at all, nothing is copied anywhere.
    let stuck = b.w.piece("Code/shared/mine/other.bin", 90);
    lock(0o555, "Code/shared/mine");
    lock(0o555, &format!("Code/shared/mine/{FOLDER}"));
    let refused = b.hold_file(&stuck).unwrap_err();
    for dir in ["Code/shared/mine", "Code/shared", "Code"] {
        lock(0o755, dir);
    }
    lock(0o755, &format!("Code/shared/mine/{FOLDER}"));
    assert_eq!(refused.code(), "refused", "{refused}");
    assert!(stuck.is_file());
    assert_eq!(fs::read_dir(b.drawer.root()).unwrap().count(), 0);
}

#[test]
fn nothing_is_decided_about_a_drive_that_is_not_connected() {
    let b = Bench::new();
    let old = b.old_compiler();
    let drive = b.w.at("Code");
    let _other = OtherDrive::at(&drive);
    let record = b.hold(&old, &Ctl::none()).unwrap().record.unwrap();
    let file = b.w.piece("Code/old.bin", 90);
    let interrupted = b.hold_file(&file).unwrap();
    b.store
        .set_record_status(&interrupted.id, QuarantineStatus::Moving)
        .unwrap();

    let away = b.w.at("unplugged");
    let at_home = b.hold_file(&b.w.piece("Downloads/x.bin", 90)).unwrap();
    fs::rename(&drive, &away).unwrap();
    let listed = b.drawer.listing().unwrap();
    let connected = |id: &str| listed.iter().find(|(r, _)| r.id == id).unwrap().1;
    assert!(connected(&at_home.id) && !connected(&record.id));
    for refused in [
        b.drawer.restore(&record.id, 2000).map(|_| ()).unwrap_err(),
        b.drawer.purge(&record.id, 2000).map(|_| ()).unwrap_err(),
    ] {
        assert!(refused.to_string().contains("not connected"), "{refused}");
    }
    let long_after = 1000 + 400 * 86_400;
    assert_eq!(b.drawer.sweep_expired(long_after, || Some(())).unwrap(), 0);
    assert_eq!(b.drawer.reconcile(2000).unwrap().settled, 0);
    assert_eq!(b.status(&interrupted.id), QuarantineStatus::Moving);
    assert_eq!(b.status(&record.id), QuarantineStatus::Held);

    fs::rename(&away, &drive).unwrap();
    assert_eq!(b.drawer.reconcile(2000).unwrap().settled, 1);
    assert_eq!(b.status(&interrupted.id), QuarantineStatus::Held);
    assert_eq!(b.drawer.restore(&record.id, 2000).unwrap().restored, 2);
}

#[test]
fn a_drawer_somebody_deleted_by_hand_can_be_let_go_of() {
    let b = Bench::new();
    let old = b.old_compiler();
    let drive = b.w.at("Code");
    let _other = OtherDrive::at(&drive);
    let record = b.hold(&old, &Ctl::none()).unwrap().record.unwrap();
    fs::remove_dir_all(drive.join(FOLDER)).unwrap();
    let refused = b.drawer.restore(&record.id, 2000).unwrap_err();
    assert_eq!(refused.code(), "stale", "{refused}");
    assert_eq!(b.drawer.purge(&record.id, 2000).unwrap(), 0);
    assert!(b.store.held_quarantine().unwrap().is_empty());
}

#[test]
fn a_copy_that_would_not_fit_is_never_started() {
    let b = Bench::new();
    let file = b.w.piece("Downloads/old.bin", 90);
    testing::DIFFERENT.with(|d| d.set(true));
    testing::FREE.with(|f| f.set(Some(PIECE as u64 - 1)));
    let refused = b.hold_file(&file);
    testing::FREE.with(|f| f.set(None));
    testing::DIFFERENT.with(|d| d.set(false));
    let refused = refused.unwrap_err();
    assert!(
        matches!(&refused, ScuttleError::Transfer(f) if f.kind == FailureKind::NoSpace),
        "{refused:?}"
    );
    assert!(file.is_file());
    assert!(b.store.held_quarantine().unwrap().is_empty());
}

// ---- for good -----------------------------------------------------------------

#[test]
fn only_what_really_left_the_disk_counts_as_space_given_back() {
    let b = Bench::new();
    // Windows is only asked about files of this size and up.
    let file = b.w.piece("Downloads/old.bin", 90);
    fs::write(&file, vec![3; 1024 * 1024]).unwrap();
    set_age(&file, 90);
    fs::hard_link(&file, b.w.at("Downloads/same.bin")).unwrap();
    let shared = b.hold_file(&file).unwrap();
    let plain = b.hold_file(&b.w.piece("Downloads/other.bin", 90)).unwrap();
    let mut heard = Vec::new();
    let heard_cell = std::cell::RefCell::new(&mut heard);
    let records = b.store.held_quarantine().unwrap();
    let outcome = b
        .drawer
        .purge_these(records, 2000, &|done, bytes| {
            heard_cell.borrow_mut().push((done, bytes))
        })
        .unwrap();
    assert_eq!((outcome.removed, outcome.bytes), (2, PIECE as u64));
    assert_eq!(heard.last(), Some(&(2, PIECE as u64)));
    assert_eq!(b.status(&shared.id), QuarantineStatus::Removed);
    assert_eq!(b.status(&plain.id), QuarantineStatus::Removed);
    assert_eq!(b.store.released_bytes().unwrap(), PIECE as u64);
    // Asking again, or for something that was put back, changes nothing.
    assert_eq!(b.drawer.purge(&plain.id, 3000).unwrap(), 0);
    let back = b.hold_file(&b.w.piece("Downloads/third.bin", 90)).unwrap();
    b.drawer.restore(&back.id, 3000).unwrap();
    assert_eq!(
        b.drawer.purge(&back.id, 3000).unwrap_err().code(),
        "refused"
    );
    assert_eq!(b.status(&back.id), QuarantineStatus::Restored);
    assert_eq!(b.store.released_bytes().unwrap(), PIECE as u64);
}

#[cfg(unix)]
#[test]
fn folders_a_tool_made_read_only_can_still_be_removed() {
    use std::os::unix::fs::PermissionsExt;
    let b = Bench::new();
    let old = b.old_compiler();
    let record = b.hold(&old, &Ctl::none()).unwrap().record.unwrap();
    let out = record.stored_path.join("build/serde/00000000000000aa/out");
    fs::set_permissions(&out, fs::Permissions::from_mode(0o555)).unwrap();
    assert_eq!(b.drawer.purge(&record.id, 2000).unwrap(), old.size);
    assert!(!record.stored_path.exists());
}

#[cfg(target_os = "macos")]
#[test]
fn something_only_partly_removed_never_looks_whole_again() {
    let b = Bench::new();
    let old = b.old_compiler();
    let record = b.hold(&old, &Ctl::none()).unwrap().record.unwrap();
    let locked = record
        .stored_path
        .join("build/serde/00000000000000aa/out/libserde.rlib");
    let flag = |flag: &str| {
        let ok = std::process::Command::new("chflags")
            .arg(flag)
            .arg(&locked)
            .status();
        assert!(ok.unwrap().success());
    };
    flag("uchg");
    let failed = b.drawer.purge(&record.id, 2000).unwrap_err();
    assert!(
        failed.to_string().contains("still in quarantine"),
        "{failed}"
    );
    assert_eq!(b.status(&record.id), QuarantineStatus::Removing);
    let listed = b.store.held_quarantine().unwrap();
    assert_eq!(listed[0].size, PIECE as u64, "what is left of it");
    let gone = b.store.released_bytes().unwrap();
    assert_eq!(gone, old.size - PIECE as u64, "and what went is on record");
    let refused = b.drawer.restore(&record.id, 2000).unwrap_err();
    assert!(refused.to_string().contains("already removed"), "{refused}");
    // Starting again changes nothing about that.
    b.drawer.reconcile(2000).unwrap();
    assert_eq!(b.status(&record.id), QuarantineStatus::Removing);

    flag("nouchg");
    assert_eq!(b.drawer.purge(&record.id, 2000).unwrap(), PIECE as u64);
    assert_eq!(b.store.released_bytes().unwrap(), old.size);
    assert_eq!(b.status(&record.id), QuarantineStatus::Removed);
}

#[test]
fn a_removal_that_finished_without_saying_so_is_settled() {
    let b = Bench::new();
    let record = b.hold_file(&b.w.piece("Downloads/old.bin", 90)).unwrap();
    b.store
        .set_record_status(&record.id, QuarantineStatus::Removing)
        .unwrap();
    fs::remove_dir_all(b.drawer.root().join(&record.id)).unwrap();
    b.drawer.reconcile(2000).unwrap();
    assert_eq!(b.status(&record.id), QuarantineStatus::Removed);
}
