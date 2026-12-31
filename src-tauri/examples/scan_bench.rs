//! What a scan costs on a computer with a great many files.
//!
//! ```text
//! cargo run --release --example scan_bench
//! cargo run --release --example scan_bench -- 1000000
//! cargo run --release --example scan_bench -- 1000000 /private/tmp/busy-home
//! ```
//!
//! Makes up the home folder of a developer with that many files in it, in a
//! temporary folder or in the one given, which is then kept for next time.
//! Nothing else on the computer is looked at, and nothing that was not made
//! here is moved.
//!
//! The files have only just been written, so the system still remembers much
//! about them. After a restart, reading a disk for the first time is slower.

#[path = "../tests/support/developer_home.rs"]
mod developer_home;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use developer_home::DeveloperHome;
use scuttle_core::commands::{AppState, MoveRequest};
use scuttle_core::platform::testing::FixedPlatform;
use scuttle_core::platform::PlatformService;
use scuttle_core::quarantine::volume::free_bytes;
use scuttle_core::scanning::{ScanOptions, SilentObserver};
use scuttle_core::storage::Settings;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

/// Build folders in the made-up home that get their share of the files.
const FILLED: usize = 19;
const MB: f64 = 1024.0 * 1024.0;

fn main() {
    let mut args = std::env::args().skip(1);
    let files: usize = args.next().map_or(300_000, |n| {
        n.parse().expect("the first argument is a number of files")
    });
    let kept = args.next().map(PathBuf::from);

    // Homes are not kept where macOS puts temporary files, and Scuttle stays
    // out of there.
    let parent = if cfg!(target_os = "macos") {
        PathBuf::from("/private/tmp")
    } else {
        std::env::temp_dir()
    };
    let tmp = tempfile::tempdir_in(parent).expect("a temporary folder");
    let base = kept.unwrap_or_else(|| tmp.path().to_path_buf());
    std::fs::create_dir_all(&base).expect("the folder");
    let base = std::fs::canonicalize(base).expect("the folder");
    let root = base.join("home");
    let ready = base.join(format!("ready-{files}"));
    if !ready.exists() {
        assert!(!root.exists(), "{} is of another size", root.display());
        let began = Instant::now();
        let home = DeveloperHome::new(root.clone(), 4 * 1024 * 1024, files / FILLED);
        home.furnish();
        std::fs::write(&ready, "").expect("a note");
        println!("made in {:.0?}", began.elapsed());
    }
    let _ = std::fs::remove_dir_all(root.join(".scuttle"));

    let platform: Arc<dyn PlatformService> =
        Arc::new(FixedPlatform::new(&root).with_process("finder"));
    let state = AppState::new(platform).expect("Scuttle starts");
    let options = ScanOptions {
        roots: vec![root.join("Documents"), root.join("Downloads")],
        developer_roots: vec![root.join("Code"), root.join("Documents/Projects")],
        include_developer_debris: true,
        everywhere: true,
        ..Default::default()
    };

    println!(
        "{:<34}{:>9}{:>12}{:>12}",
        "", "seconds", "CPU seconds", "peak memory"
    );
    let scan = |label: &str| {
        let (summary, cost) = costing(|| {
            let id = state.start_scan(&options).expect("start");
            state
                .run_scan_with(&id, options.clone(), &SilentObserver)
                .expect("scan")
        });
        cost.print(label);
        (summary, found(&state), cost)
    };
    let (summary, first, cost) = scan("first scan");
    let (_, second, _) = scan("second scan");
    assert_eq!(first, second, "the same home, but not the same findings");

    let settings = Settings {
        scan_roots: options.roots.clone(),
        developer_roots: options.developer_roots.clone(),
        look_in_projects: true,
        has_rummaged_before: true,
        ..Default::default()
    };
    state.store().save_settings(&settings).expect("settings");
    let (_, check) = costing(|| state.run_glance(600).expect("a check"));
    check.print("check in the background");

    let mut slowest = Duration::ZERO;
    for part in [0.02, 0.2, 0.4, 0.6, 0.8] {
        slowest = slowest.max(stopping(&state, &options, cost.wall.mul_f64(part)));
    }
    println!("{:<34}{:>9.3}", "stopping, at worst", slowest.as_secs_f64());

    scan("scan before cleaning up");
    let request = || MoveRequest::Confident {
        category: None,
        profile: None,
        only: None,
    };
    let (plan, preview) = costing(|| state.preview_move(request()).expect("a preview"));
    preview.print("preview of what would go");
    let free = free_bytes(&root).expect("free space");
    let (report, moving) = costing(|| state.move_and_wait(request()).expect("a move"));
    moving.print("moving it to quarantine");
    let used = free.saturating_sub(free_bytes(&root).expect("free space"));
    let held = state.store().held_quarantine().expect("the Drawer");
    let bytes: u64 = held.iter().map(|record| record.size).sum();
    assert!(
        !held.is_empty() && report.findings.len() == held.len(),
        "not everything recommended was moved: {:?}\nnot looked at: {:?}",
        report.findings,
        summary.incomplete,
    );
    let ids: Vec<String> = held.iter().map(|record| record.id.clone()).collect();
    let (back, restoring) = costing(|| state.restore(&ids).expect("put back"));
    restoring.print("putting it back");
    assert!(back
        .iter()
        .all(|b| b.outcome.as_ref().is_some_and(|o| o.remaining == 0)));
    assert_eq!(first, found(&state), "the findings are not what they were");

    println!(
        "\n{} files, {} findings, {} of them moved ({:.0} MB in {} items). \
         Holding them took another {:.1} MB of disk.",
        summary.files_seen,
        first.len(),
        held.len(),
        bytes as f64 / MB,
        plan.items.len(),
        used as f64 / MB,
    );
}

/// What the last scan found: where, what it is, how large, and what to do
/// about it.
fn found(state: &AppState) -> BTreeSet<String> {
    let id = state.latest_scan_id().expect("a scan");
    let found = state.store().candidates_for_scan(&id).expect("findings");
    found
        .iter()
        .map(|c| {
            format!(
                "{} {:?} {} {:?} {:?}",
                c.path.display(),
                c.details.label,
                c.size,
                c.assessment.eligibility,
                c.details.parts,
            )
        })
        .collect()
}

/// How long a scan goes on after being asked to stop.
fn stopping(state: &AppState, options: &ScanOptions, after: Duration) -> Duration {
    let id = state.start_scan(options).expect("start");
    std::thread::scope(|scope| {
        let scan = scope.spawn(|| {
            state
                .run_scan_with(&id, options.clone(), &SilentObserver)
                .expect("scan");
            Instant::now()
        });
        std::thread::sleep(after);
        let asked = Instant::now();
        state.cancel_scan();
        scan.join()
            .expect("the scan")
            .saturating_duration_since(asked)
    })
}

struct Cost {
    wall: Duration,
    cpu: Duration,
    peak: u64,
}

impl Cost {
    fn print(&self, label: &str) {
        println!(
            "{label:<34}{:>9.2}{:>12.2}{:>9.0} MB",
            self.wall.as_secs_f64(),
            self.cpu.as_secs_f64(),
            self.peak as f64 / MB,
        );
    }
}

fn costing<T>(work: impl FnOnce() -> T) -> (T, Cost) {
    let done = AtomicBool::new(false);
    let peak = AtomicU64::new(0);
    std::thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            let mut system = System::new().expect("a process list");
            while !done.load(Ordering::Relaxed) {
                peak.fetch_max(this_process(&mut system).0, Ordering::Relaxed);
                std::thread::park_timeout(Duration::from_millis(20));
            }
        });
        let mut system = System::new().expect("a process list");
        let before = this_process(&mut system).1;
        let began = Instant::now();
        let out = work();
        let wall = began.elapsed();
        let (memory, after) = this_process(&mut system);
        done.store(true, Ordering::Relaxed);
        watcher.thread().unpark();
        let cost = Cost {
            wall,
            cpu: after.saturating_sub(before),
            peak: peak.load(Ordering::Relaxed).max(memory),
        };
        (out, cost)
    })
}

/// Memory in use, and processor time used so far.
fn this_process(system: &mut System) -> (u64, Duration) {
    let me = sysinfo::get_current_pid().expect("a process");
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[me]),
        true,
        ProcessRefreshKind::nothing().with_memory().with_cpu(),
    );
    let process = system.process(me).expect("this process");
    (
        process.memory(),
        Duration::from_millis(process.accumulated_cpu_time()),
    )
}
