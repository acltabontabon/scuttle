//! Whole projects, looked at the way a rummage looks at them.
//!
//! Every test builds a small copy of what a real tool leaves on disk and runs
//! the real detector over it. Half of them are about what Scuttle must *not*
//! say.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::detectors::test_support::{set_age, Harness};
use crate::detectors::workshop::WorkshopDetector;
use crate::evidence::EvidenceKind;
use crate::model::{Category, CleanupCandidate, OriginKind, TargetKind};
use crate::platform::testing::FixedPlatform;
use crate::platform::{installations::NO_INSTALL_AREAS, Process};
use crate::safety::assess::{CautionKind, Eligibility, Impact};
use crate::safety::{self, ActionContext, Bidding};

pub(crate) const KB: usize = 1024;
/// Large enough to be mentioned here.
pub(crate) const PIECE: usize = 64 * KB;
pub(crate) const TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n\
                   # This file is a cache directory tag created by cargo.\n";

pub(crate) struct World {
    pub(crate) h: Harness,
}

impl World {
    pub(crate) fn new() -> World {
        let mut h = Harness::new();
        h.options.include_developer_debris = true;
        h.options.worth_mentioning = 32 * KB as u64;
        // Knowing what runs is the normal case.
        h.processes = vec!["finder".into()];
        World { h }
    }

    pub(crate) fn at(&self, rel: &str) -> PathBuf {
        self.h.path(rel)
    }

    /// A small file with these contents, saved this many days ago.
    pub(crate) fn file(&self, rel: &str, days: i64, contents: &str) -> PathBuf {
        let path = self.at(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, contents).unwrap();
        set_age(&path, days);
        path
    }

    /// A file worth mentioning.
    pub(crate) fn piece(&self, rel: &str, days: i64) -> PathBuf {
        let path = self.at(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Names differ, so contents do: nothing here is a duplicate.
        let mut bytes = rel.as_bytes().to_vec();
        bytes.resize(PIECE, 7);
        fs::write(&path, bytes).unwrap();
        set_age(&path, days);
        path
    }

    /// A link at the first place that leads to the second, both below home.
    pub(crate) fn link(&self, rel: &str, to: &str) {
        let (at, to) = (self.at(rel), self.at(to));
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, at).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(to, at).unwrap();
    }

    pub(crate) fn scan(&self) -> Vec<CleanupCandidate> {
        self.h.run_bare(WorkshopDetector::new())
    }

    /// A Rust project last worked on `days` ago, with an empty target folder.
    pub(crate) fn rust(&self, rel: &str, days: i64) {
        let name = rel.rsplit('/').next().unwrap();
        self.file(
            &format!("{rel}/Cargo.toml"),
            days,
            &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n"),
        );
        self.file(&format!("{rel}/Cargo.lock"), days, "version = 4\n");
        self.file(&format!("{rel}/src/main.rs"), days, "fn main() {}\n");
        self.target(&format!("{rel}/target"), days);
    }

    pub(crate) fn target(&self, rel: &str, days: i64) {
        self.file(&format!("{rel}/CACHEDIR.TAG"), days, TAG);
        self.file(&format!("{rel}/.rustc_info.json"), days, "{}");
    }

    /// One profile as Cargo laid it out up to version 1.99.
    pub(crate) fn profile(&self, rel: &str, days: i64) {
        self.file(&format!("{rel}/.cargo-lock"), days, "");
        self.file(&format!("{rel}/.fingerprint/app-1a/dep-bin-app"), days, "x");
        self.file(&format!("{rel}/build/app-2b/output"), days, "x");
        self.piece(&format!("{rel}/deps/libapp-1a.rlib"), days);
        self.piece(
            &format!("{rel}/incremental/app-3c/s-x/query-cache.bin"),
            days,
        );
        self.piece(&format!("{rel}/app"), days);
        self.file(&format!("{rel}/app.d"), days, "");
    }

    /// One unit as Cargo has laid it out since version 1.100.
    pub(crate) fn unit(&self, profile: &str, package: &str, hash: &str, rustc: u64, days: i64) {
        let base = format!("{profile}/build/{package}/{hash}");
        self.file(
            &format!("{base}/fingerprint/lib-{package}.json"),
            days,
            &format!("{{\"rustc\":{rustc},\"features\":\"[]\"}}"),
        );
        self.piece(&format!("{base}/out/lib{package}.rlib"), days);
    }

    pub(crate) fn gate_as(
        &self,
        c: &CleanupCandidate,
        bidding: Bidding,
        running: Vec<Process>,
    ) -> crate::Result<()> {
        self.at_the_gate(bidding, running, |ctx| {
            safety::authorize(c, ctx).map(|_| ())
        })
    }

    /// Everything the move gate gets to know, on this computer.
    pub(crate) fn at_the_gate<T>(
        &self,
        bidding: Bidding,
        running: Vec<Process>,
        then: impl FnOnce(&ActionContext<'_>) -> T,
    ) -> T {
        let mut platform = FixedPlatform::new(&self.h.home);
        platform.processes = running;
        platform.libraries.clone_from(&self.h.libraries);
        let ctx = self.h.context();
        let roots = [self.h.home.clone()];
        then(&ActionContext {
            protected: &ctx.protected,
            allowed_roots: &roots,
            build_folders: &[],
            bidding,
            acknowledged: &CautionKind::ALL,
            installs: &NO_INSTALL_AREAS,
            platform: Some(&platform),
            cancel: None,
            glance: None,
        })
    }

    pub(crate) fn gate(&self, c: &CleanupCandidate) -> crate::Result<()> {
        self.gate_as(c, Bidding::User, vec!["finder".into()])
    }

    pub(crate) fn git(&self, rel: &str, args: &[&str]) {
        let root = self.at(rel);
        let output = Command::new("git")
            .args([
                "-c",
                "user.name=Scuttle tests",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=",
                "-c",
                "maintenance.auto=false",
                "-c",
                "gc.auto=0",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .current_dir(&root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", root.join("no-such-config"))
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .expect("Git is needed to make test repositories");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// Commit everything Git does not ignore, dated `days` ago.
    pub(crate) fn commit(&self, rel: &str, days: i64) {
        self.git(rel, &["init", "--template=", "-q"]);
        self.git(rel, &["add", "-A"]);
        self.git(rel, &["commit", "-qm", "fixture"]);
        self.quiet_git(rel, days);
    }

    /// Git records when it was last used; make that long ago too.
    pub(crate) fn quiet_git(&self, rel: &str, days: i64) {
        for entry in walkdir::WalkDir::new(self.at(rel).join(".git")) {
            let entry = entry.unwrap();
            if entry.file_type().is_file() {
                // Objects are read-only.
                let path = entry.path();
                let mode = fs::metadata(path).unwrap().permissions();
                let mut open = mode.clone();
                #[allow(clippy::permissions_set_readonly_false)]
                open.set_readonly(false);
                fs::set_permissions(path, open).unwrap();
                set_age(path, days);
                fs::set_permissions(path, mode).unwrap();
            }
        }
        // The log carries its own dates.
        let log = self.at(rel).join(".git/logs/HEAD");
        if let Ok(text) = fs::read_to_string(&log) {
            let then = crate::clock::now_unix() - days * crate::clock::DAY;
            let dated: String = text
                .lines()
                .map(|line| {
                    let (head, message) = line.split_once('\t').unwrap_or((line, ""));
                    let mut words: Vec<&str> = head.split(' ').collect();
                    let at = words.len() - 2;
                    let when = then.to_string();
                    words[at] = &when;
                    format!("{}\t{message}\n", words.join(" "))
                })
                .collect();
            fs::write(&log, dated).unwrap();
            set_age(&log, days);
        }
    }
}

pub(crate) fn labels(found: &[CleanupCandidate]) -> Vec<&str> {
    let mut labels: Vec<&str> = found.iter().map(label).collect();
    labels.sort_unstable();
    labels
}

pub(crate) fn label(c: &CleanupCandidate) -> &str {
    c.details.label.as_deref().unwrap_or("?")
}

pub(crate) fn get<'a>(found: &'a [CleanupCandidate], wanted: &str) -> &'a CleanupCandidate {
    found
        .iter()
        .find(|c| label(c) == wanted)
        .unwrap_or_else(|| panic!("no {wanted:?} among {:?}", labels(found)))
}

pub(crate) fn suggested(c: &CleanupCandidate) -> bool {
    c.assessment.eligibility == Eligibility::Suggested
}

pub(crate) fn says(c: &CleanupCandidate, wanted: impl Fn(&EvidenceKind) -> bool) -> bool {
    c.evidence.iter().any(|e| wanted(&e.kind))
}

pub(crate) fn parts(c: &CleanupCandidate) -> Vec<&str> {
    c.details.parts.iter().map(|p| p.rel.as_str()).collect()
}

pub(crate) fn process(name: &str, cwd: &Path) -> Process {
    Process {
        cwd: Some(cwd.to_path_buf()),
        ..Process::named(name)
    }
}

// ---- Rust -----------------------------------------------------------------

#[test]
fn an_old_release_build_is_found_inside_a_project_somebody_works_on_every_day() {
    let w = World::new();
    w.rust("Code/silakbo", 0);
    w.profile("Code/silakbo/target/debug", 0);
    w.profile("Code/silakbo/target/release", 60);
    let found = w.scan();

    let old = get(&found, "Release build");
    assert!(suggested(old), "{:#?}", old.assessment);
    assert_eq!(old.assessment.impact, Impact::Regenerable);
    assert!(says(
        old,
        |k| matches!(k, EvidenceKind::NotWrittenFor { days } if *days >= 59)
    ));
    assert!(says(old, |k| matches!(
        k,
        EvidenceKind::ProjectActive { .. }
    )));

    let fresh = get(&found, "Debug build");
    assert_eq!(fresh.assessment.eligibility, Eligibility::ByChoice);
    assert!(says(fresh, |k| matches!(
        k,
        EvidenceKind::WrittenRecently { .. }
    )));
    assert!(fresh
        .details
        .cost
        .as_deref()
        .unwrap()
        .contains("compiles everything again"));

    let origin = old.details.origin.as_ref().unwrap();
    assert_eq!(origin.name, "silakbo");
    assert_eq!(origin.active, Some(true));
    assert_eq!(origin.detail.as_deref(), Some("Rust project"));
}

#[test]
fn a_target_folder_nobody_has_used_is_one_finding() {
    let w = World::new();
    w.rust("Code/quiet", 90);
    w.profile("Code/quiet/target/debug", 90);
    w.profile("Code/quiet/target/aarch64-apple-ios/release", 120);
    let found = w.scan();
    assert_eq!(labels(&found), ["Cargo build output"]);
    assert!(suggested(&found[0]));
    assert_eq!(found[0].path, w.at("Code/quiet/target"));
}

#[test]
fn the_waiting_period_is_the_one_in_settings_and_includes_its_last_day() {
    let mut w = World::new();
    w.rust("Code/app", 0);
    for (days, setting, expected) in [
        (13, 14, false),
        (14, 14, true),
        (29, 30, false),
        (31, 30, true),
    ] {
        w.h.options.developer_stale_days = setting;
        w.profile("Code/app/target/debug", 0);
        w.profile("Code/app/target/release", days);
        assert_eq!(
            suggested(get(&w.scan(), "Release build")),
            expected,
            "{days} days with a setting of {setting}"
        );
    }
}

#[test]
fn units_from_an_earlier_compiler_are_separated_from_the_ones_in_use() {
    let w = World::new();
    let debug = "Code/app/target/debug";
    w.rust("Code/app", 0);
    w.file(&format!("{debug}/.cargo-build-lock"), 0, "");
    w.unit(debug, "serde", "00000000000000aa", 111, 40);
    w.unit(debug, "app", "00000000000000ab", 111, 35);
    // Built once by the current compiler in the same week and never since:
    // old, and in use by every build.
    w.unit(debug, "serde", "00000000000000ba", 222, 34);
    w.unit(debug, "app", "00000000000000bb", 222, 0);
    let found = w.scan();

    let old = get(&found, "Debug output from another Rust version");
    assert_eq!(
        parts(old),
        ["build/app/00000000000000ab", "build/serde/00000000000000aa"]
    );
    assert_eq!(old.target_kind, TargetKind::Set);
    assert!(suggested(old), "{:#?}", old.assessment);
    assert!(says(old, |k| matches!(k, EvidenceKind::Superseded { .. })));
    // It is part of the whole build, and says so.
    let whole = get(&found, "Debug build");
    assert!(whole.size > old.size);
    w.gate(old).unwrap();
}

#[test]
fn the_older_layout_is_never_taken_apart() {
    let w = World::new();
    w.rust("Code/app", 0);
    w.profile("Code/app/target/debug", 0);
    // Hash-named leftovers of an earlier build, side by side with the current
    // one. Old, and nothing says they are not still used.
    w.piece("Code/app/target/debug/deps/libserde-9f.rlib", 200);
    w.piece("Code/app/target/debug/deps/libold_app-8e.rlib", 200);
    let found = w.scan();
    assert_eq!(labels(&found), ["Debug build"]);
    assert!(!suggested(&found[0]));
}

#[test]
fn a_crate_nobody_changes_any_more_can_give_up_its_incremental_cache() {
    let w = World::new();
    w.rust("Code/app", 0);
    w.profile("Code/app/target/debug", 0);
    w.piece(
        "Code/app/target/debug/incremental/renderer-77/s-y/query-cache.bin",
        45,
    );
    let found = w.scan();
    let old = get(&found, "Old incremental debug caches");
    assert_eq!(parts(old), ["renderer-77"]);
    assert!(suggested(old));
    w.gate(old).unwrap();
}

#[test]
fn a_large_incremental_cache_is_a_choice_with_its_cost_attached() {
    let w = World::new();
    w.rust("Code/app", 0);
    w.profile("Code/app/target/debug", 0);
    for n in 0..24 {
        w.piece(
            &format!("Code/app/target/debug/incremental/app-3c/s-x/{n}.o"),
            0,
        );
    }
    let found = w.scan();
    let cache = get(&found, "Incremental debug cache");
    assert_eq!(cache.assessment.eligibility, Eligibility::ByChoice);
    assert!(cache
        .details
        .cost
        .as_deref()
        .unwrap()
        .contains("Dependencies are not affected"));
}

#[test]
fn bevy_projects_are_game_development_and_say_what_a_rebuild_means() {
    let w = World::new();
    w.rust("Code/game", 0);
    w.file(
        "Code/game/Cargo.toml",
        0,
        "[package]\nname = \"game\"\nversion = \"0.1.0\"\n[dependencies]\nbevy = \"0.18\"\n",
    );
    w.file(
        "Code/game/Cargo.lock",
        0,
        "[[package]]\nname = \"bevy\"\nversion = \"0.18.0\"\n",
    );
    w.profile("Code/game/target/debug", 0);
    let found = w.scan();
    let debug = get(&found, "Debug build");
    assert_eq!(debug.category, Category::GameDev);
    assert!(debug.details.cost.as_deref().unwrap().contains("Bevy"));
    assert_eq!(
        debug.details.origin.as_ref().unwrap().detail.as_deref(),
        Some("Rust and Bevy project")
    );
}

#[test]
fn bevys_processed_assets_need_the_log_of_the_processor() {
    let w = World::new();
    w.file(
        "Code/game/Cargo.toml",
        90,
        "[package]\nname = \"game\"\nversion = \"0.1.0\"\n[dependencies]\nbevy = \"0.18\"\n",
    );
    w.piece("Code/game/assets/tree.gltf", 90);
    w.piece("Code/game/imported_assets/Default/tree.gltf", 90);
    assert!(
        w.scan().is_empty(),
        "somebody's own folder, for all anyone knows"
    );
    w.file("Code/game/imported_assets/log", 90, "Begin \"tree.gltf\"");
    let found = w.scan();
    let c = get(&found, "Processed assets");
    assert_eq!(c.category, Category::GameDev);
    assert_eq!(c.assessment.eligibility, Eligibility::ByChoice);
}

#[test]
fn a_target_folder_shared_by_several_projects_belongs_to_all_of_them() {
    let w = World::new();
    let shared = "Code/shared-target";
    w.target(shared, 0);
    for name in ["one", "two"] {
        w.rust(&format!("Code/{name}"), 40);
        fs::remove_dir_all(w.at(&format!("Code/{name}/target"))).unwrap();
        w.file(
            &format!("Code/{name}/.cargo/config.toml"),
            40,
            "[build]\ntarget-dir = \"../shared-target\"\n",
        );
        w.file(
            &format!("{shared}/debug/{name}.d"),
            0,
            &format!(
                "{}: {}\n",
                w.at(&format!("{shared}/debug/{name}")).display(),
                w.at(&format!("Code/{name}/src/main.rs")).display()
            ),
        );
    }
    w.profile(&format!("{shared}/debug"), 0);
    w.profile(&format!("{shared}/release"), 50);
    let found = w.scan();
    assert_eq!(labels(&found), ["Debug build", "Release build"]);
    for build in &found {
        let origin = build.details.origin.as_ref().unwrap();
        assert_eq!(origin.kind, OriginKind::Folder);
        assert_eq!(origin.name, "shared-target");
        assert_eq!(origin.path, Some(w.at(shared)));
        assert_eq!(origin.detail.as_deref(), Some("Shared by one and two"));
    }
    // Both projects are quiet, but one of them built here today.
    assert!(!suggested(get(&found, "Debug build")));
    assert!(suggested(get(&found, "Release build")));
}

#[test]
fn a_shared_target_folder_outside_the_scanned_folders_is_found_through_its_projects() {
    let mut w = World::new();
    w.h.options.roots = vec![w.at("Downloads")];
    w.h.options.developer_roots = vec![w.at("Code")];
    fs::create_dir_all(w.at("Downloads")).unwrap();
    w.rust("Code/app", 0);
    // It used to be on this drive. The configuration still has the old name.
    w.link("fast", "builds");
    w.file(
        "Code/app/.cargo/config.toml",
        0,
        &format!("[build]\ntarget-dir = {:?}\n", w.at("fast/rust")),
    );
    w.target("builds/rust", 40);
    w.profile("builds/rust/debug", 40);
    w.file(
        "builds/rust/debug/app.d",
        40,
        &format!("x: {}\n", w.at("Code/app/src/main.rs").display()),
    );
    let ctx = w.h.context();
    let outcome = crate::scanning::run(
        "t",
        &ctx,
        vec![Box::new(WorkshopDetector::new())],
        &crate::scanning::SilentObserver,
    );
    let build = get(&outcome.candidates, "Cargo build output");
    assert_eq!(build.path, w.at("builds/rust"));
    assert_eq!(build.details.origin.as_ref().unwrap().name, "app");
    assert_eq!(outcome.build_folders, [w.at("builds/rust")]);
}

#[test]
fn finished_installers_are_kept_apart_from_the_files_they_were_built_from() {
    let w = World::new();
    let release = "Code/desk/src-tauri/target/release";
    w.rust("Code/desk/src-tauri", 0);
    w.file("Code/desk/src-tauri/tauri.conf.json", 0, "{}");
    w.file(
        "Code/desk/package.json",
        0,
        "{\"devDependencies\":{\"@tauri-apps/cli\":\"2\"}}",
    );
    w.profile(release, 40);
    w.piece(&format!("{release}/bundle/dmg/Desk_0.1.0_aarch64.dmg"), 40);
    w.piece(
        &format!("{release}/bundle/macos/rw.4711.Desk_0.1.0_aarch64.dmg"),
        3,
    );
    let found = w.scan();

    let build = found
        .iter()
        .find(|c| label(c).starts_with("Release build files"))
        .unwrap_or_else(|| panic!("{:?}", labels(&found)));
    assert!(!parts(build).iter().any(|p| p.contains("bundle")));
    assert!(
        !says(build, |k| matches!(k, EvidenceKind::LeftAlone { .. })),
        "the installers are recognised, and have a line of their own"
    );

    let installers = found
        .iter()
        .find(|c| label(c).starts_with("Finished release installers"))
        .unwrap();
    assert_eq!(parts(installers), ["dmg/Desk_0.1.0_aarch64.dmg"]);
    assert!(
        !suggested(installers),
        "somebody may still want to publish this"
    );
    assert_eq!(installers.assessment.impact, Impact::PersonalFile);

    let half_made = found
        .iter()
        .find(|c| label(c).starts_with("Unfinished disk images"))
        .unwrap();
    assert!(suggested(half_made), "{:#?}", half_made.assessment);
}

#[test]
fn a_builder_elsewhere_does_not_stand_in_the_way_but_one_here_does() {
    let mut w = World::new();
    w.rust("Code/app", 40);
    w.profile("Code/app/target/debug", 40);
    w.rust("Code/other", 0);

    w.h.processes = vec![process("cargo", &w.at("Code/other"))];
    let found = w.scan();
    let build = get(&found, "Cargo build output");
    assert!(suggested(build));
    w.gate_as(build, Bidding::Scuttle, w.h.processes.clone())
        .unwrap();

    // It starts building here in the meantime.
    let here = vec![process("rustc", &w.at("Code/app"))];
    let refusal = w.gate_as(build, Bidding::User, here.clone()).unwrap_err();
    assert_eq!(refusal.code(), "in_use");

    w.h.processes = here;
    let found = w.scan();
    let busy = get(&found, "Cargo build output");
    assert!(!suggested(busy));
    assert!(says(busy, |k| matches!(k, EvidenceKind::InUse { .. })));

    // A program started from the build itself counts too, whatever it is.
    w.h.processes = vec![Process {
        exe: Some(w.at("Code/app/target/debug/app")),
        ..Process::named("app")
    }];
    assert!(!suggested(get(&w.scan(), "Cargo build output")));
}

#[test]
fn not_knowing_what_is_running_is_not_the_same_as_nothing_running() {
    let mut w = World::new();
    w.rust("Code/app", 40);
    w.profile("Code/app/target/debug", 40);
    let build = get(&w.scan(), "Cargo build output").clone();
    assert!(suggested(&build));

    // No process list at all, and a compiler the system will not place.
    for processes in [vec![], vec![Process::named("rustc")]] {
        assert_eq!(
            w.gate_as(&build, Bidding::User, processes.clone())
                .unwrap_err()
                .code(),
            "stale"
        );
        w.h.processes = processes;
        let found = w.scan();
        assert!(!suggested(get(&found, "Cargo build output")));
    }
}

#[test]
fn coding_agents_and_shells_sitting_in_a_project_do_not_block_it() {
    let mut w = World::new();
    w.rust("Code/app", 40);
    w.profile("Code/app/target/debug", 40);
    let app = w.at("Code/app");
    w.h.processes = ["claude", "codex", "zsh", "gemini", "cursor-agent"]
        .iter()
        .map(|name| process(name, &app))
        .collect();
    assert!(suggested(get(&w.scan(), "Cargo build output")));
}

#[test]
fn a_build_that_holds_its_lock_is_running_whatever_the_process_list_says() {
    let w = World::new();
    w.rust("Code/app", 40);
    w.profile("Code/app/target/debug", 40);
    let build = get(&w.scan(), "Cargo build output").clone();
    let lock = fs::File::options()
        .write(true)
        .open(w.at("Code/app/target/debug/.cargo-lock"))
        .unwrap();
    lock.lock().unwrap();
    assert_eq!(w.gate(&build).unwrap_err().code(), "in_use");
    lock.unlock().unwrap();
    w.gate(&build).unwrap();
}

#[test]
fn things_people_keep_in_a_target_folder_stay_there() {
    let w = World::new();
    w.rust("Code/app", 60);
    w.profile("Code/app/target/release", 60);
    w.piece("Code/app/target/research/field-notes.docx", 60);
    w.piece("Code/app/target/release/export/final-cut.mov", 60);
    let found = w.scan();
    assert_eq!(labels(&found), ["Release build files"]);
    let build = &found[0];
    assert!(
        parts(build).iter().all(|p| !p.contains("export")),
        "{:?}",
        parts(build)
    );
    assert!(says(
        build,
        |k| matches!(k, EvidenceKind::LeftAlone { what } if what.contains("export"))
    ));
}

#[test]
fn a_folder_called_target_without_cargos_mark_is_not_cargos() {
    let w = World::new();
    w.rust("Code/app", 60);
    w.profile("Code/app/target/debug", 60);
    for forged in [
        "",
        "Signature: 8a477f597d28d172789f06886806bc55\n# somebody else's cache\n",
    ] {
        w.file("Code/app/target/CACHEDIR.TAG", 60, forged);
        assert!(w.scan().is_empty());
    }
    w.file("Code/app/target/CACHEDIR.TAG", 60, TAG);
    fs::remove_file(w.at("Code/app/Cargo.toml")).unwrap();
    // Still Cargo's, but nothing left to build it from.
    let found = w.scan();
    assert!(found
        .iter()
        .all(|c| !says(c, |k| matches!(k, EvidenceKind::RebuildableFrom { .. }))));
}

// ---- what can change between looking and moving ----------------------------

#[test]
fn anything_that_changes_after_the_look_stops_the_move() {
    let setup = || {
        let w = World::new();
        w.rust("Code/app", 40);
        w.file("Code/app/.gitignore", 40, "/target\n");
        w.commit("Code/app", 40);
        w.profile("Code/app/target/debug", 40);
        let build = get(&w.scan(), "Cargo build output").clone();
        assert!(suggested(&build), "{:#?}", build.assessment);
        w.gate(&build).unwrap();
        (w, build)
    };

    // The same name, the same size, one byte different.
    let (w, build) = setup();
    let deep = w.at("Code/app/target/debug/deps/libapp-1a.rlib");
    let mut bytes = fs::read(&deep).unwrap();
    bytes[PIECE - 1] ^= 1;
    fs::write(&deep, bytes).unwrap();
    assert_eq!(w.gate(&build).unwrap_err().code(), "stale");

    // Something new, deep inside, wearing an old date.
    let (w, build) = setup();
    w.file("Code/app/target/debug/deps/notes.txt", 40, "mine");
    assert_eq!(w.gate(&build).unwrap_err().code(), "stale");

    // The project's manifest.
    let (w, build) = setup();
    w.file(
        "Code/app/Cargo.toml",
        40,
        "[package]\nname = \"other\"\nversion = \"0.2.0\"\n",
    );
    assert_eq!(w.gate(&build).unwrap_err().code(), "stale");

    // Somebody starts tracking a file in it.
    let (w, build) = setup();
    w.git("Code/app", &["add", "-f", "target/CACHEDIR.TAG"]);
    assert_eq!(w.gate(&build).unwrap_err().code(), "refused");

    // It stops being ignored.
    let (w, build) = setup();
    w.file("Code/app/.gitignore", 40, "");
    assert_eq!(w.gate(&build).unwrap_err().code(), "stale");

    // A password vault turns up inside.
    let (w, build) = setup();
    w.file("Code/app/target/debug/deps/vault.kdbx", 40, "secrets");
    assert_eq!(w.gate(&build).unwrap_err().code(), "refused");
}

#[cfg(unix)]
#[test]
fn a_folder_swapped_for_a_link_is_never_followed() {
    let w = World::new();
    w.rust("Code/app", 40);
    w.profile("Code/app/target/debug", 40);
    w.piece("Documents/thesis/chapter.md", 40);
    let build = get(&w.scan(), "Cargo build output").clone();

    let target = w.at("Code/app/target");
    fs::rename(&target, w.at("Code/moved")).unwrap();
    std::os::unix::fs::symlink(w.at("Documents/thesis"), &target).unwrap();
    assert_eq!(w.gate(&build).unwrap_err().code(), "refused");
    fs::remove_file(&target).unwrap();

    // The same trick one level up.
    fs::rename(w.at("Code/moved"), &target).unwrap();
    fs::rename(w.at("Code/app"), w.at("Code/real")).unwrap();
    std::os::unix::fs::symlink(w.at("Code/real"), w.at("Code/app")).unwrap();
    assert_eq!(w.gate(&build).unwrap_err().code(), "refused");
    assert!(w
        .scan()
        .iter()
        .all(|c| c.path.starts_with(w.at("Code/real"))));
}

#[test]
fn a_finding_from_an_earlier_version_has_to_be_made_again() {
    let w = World::new();
    w.rust("Code/app", 40);
    w.profile("Code/app/target/debug", 40);
    let build = get(&w.scan(), "Cargo build output").clone();
    let mut without = build.clone();
    without.details.facts = None;
    let mut older = build;
    older.details.facts.as_mut().unwrap().version = 1;
    for stale in [without, older] {
        let refusal = w.gate(&stale).unwrap_err();
        assert_eq!(refusal.code(), "stale");
        assert!(refusal.to_string().contains("earlier version"), "{refusal}");
    }
}

// ---- repositories and worktrees --------------------------------------------

#[test]
fn version_control_has_the_last_word() {
    let w = World::new();
    w.rust("Code/app", 40);
    w.file("Code/app/.gitignore", 40, "/target\n");
    w.commit("Code/app", 40);
    w.profile("Code/app/target/debug", 40);
    let found = w.scan();
    let build = get(&found, "Cargo build output");
    assert!(suggested(build));
    assert!(says(build, |k| matches!(k, EvidenceKind::IgnoredByGit)));

    // Tracked, then only staged for deletion: the last commit still has it.
    w.file("Code/app/target/readme.md", 40, "about this build");
    w.git("Code/app", &["add", "-f", "target/readme.md"]);
    w.git("Code/app", &["commit", "-qm", "keep the build"]);
    w.quiet_git("Code/app", 40);
    let blocked = |w: &World| {
        let found = w.scan();
        assert!(!found.is_empty());
        found.iter().all(|c| {
            c.assessment.eligibility == Eligibility::Blocked
                || !c
                    .moving_paths()
                    .iter()
                    .any(|p| w.at("Code/app/target/readme.md").starts_with(p))
        })
    };
    assert!(blocked(&w));
    w.git("Code/app", &["rm", "--cached", "-q", "target/readme.md"]);
    assert!(blocked(&w));

    // A repository Scuttle cannot read is not the same as no repository.
    let w = World::new();
    w.rust("Code/app", 40);
    w.file("Code/app/.gitignore", 40, "/target\n");
    w.commit("Code/app", 40);
    w.profile("Code/app/target/debug", 40);
    fs::write(w.at("Code/app/.git/index"), b"nonsense").unwrap();
    set_age(&w.at("Code/app/.git/index"), 40);
    let found = w.scan();
    let build = get(&found, "Cargo build output");
    assert!(says(build, |k| matches!(
        k,
        EvidenceKind::RepositoryUnreadable
    )));
    assert!(!suggested(build));
}

#[test]
fn quiet_worktrees_are_pointed_out_and_only_their_builds_can_go() {
    let w = World::new();
    w.rust("Code/app", 0);
    fs::remove_dir_all(w.at("Code/app/target")).unwrap();
    w.file("Code/app/.gitignore", 0, "/target\n");
    w.commit("Code/app", 0);
    let tree = "Code/app/.claude/worktrees/fix-audio";
    let there = w.at(tree);
    w.git(
        "Code/app",
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "fix-audio",
            there.to_str().unwrap(),
        ],
    );
    for rel in ["Cargo.toml", "Cargo.lock", "src/main.rs", ".gitignore"] {
        set_age(&there.join(rel), 40);
    }
    w.file(
        &format!("{tree}/src/unsaved.rs"),
        40,
        "fn half_an_idea() {}\n",
    );
    w.target(&format!("{tree}/target"), 40);
    w.profile(&format!("{tree}/target/debug"), 40);
    // Git's own record of this checkout.
    for name in [
        "HEAD",
        "index",
        "logs/HEAD",
        "gitdir",
        "commondir",
        "ORIG_HEAD",
    ] {
        let path = w.at(&format!("Code/app/.git/worktrees/fix-audio/{name}"));
        if path.exists() {
            set_age(&path, 40);
        }
    }
    let log = w.at("Code/app/.git/worktrees/fix-audio/logs/HEAD");
    if let Ok(text) = fs::read_to_string(&log) {
        let then = crate::clock::now_unix() - 40 * crate::clock::DAY;
        let old = text.split(' ').map(|word| {
            if word.len() == 10 && word.bytes().all(|b| b.is_ascii_digit()) {
                then.to_string()
            } else {
                word.to_string()
            }
        });
        fs::write(&log, old.collect::<Vec<_>>().join(" ")).unwrap();
        set_age(&log, 40);
    }

    let found = w.scan();
    let checkout = get(&found, "Quiet worktree");
    assert_eq!(checkout.assessment.eligibility, Eligibility::Blocked);
    assert_eq!(checkout.category, Category::AgentLeftovers);
    let why = checkout.assessment.blocked.as_deref().unwrap();
    assert!(why.contains("not committed"), "{why}");
    assert!(why.contains("git worktree"), "{why}");
    for bidding in [Bidding::Scuttle, Bidding::User, Bidding::UserSpecific] {
        assert_eq!(
            w.gate_as(checkout, bidding, vec!["finder".into()])
                .unwrap_err()
                .code(),
            "refused"
        );
    }

    let build = get(&found, "Cargo build output");
    assert!(build.path.starts_with(&there));
    assert!(suggested(build), "{:#?}", build.assessment);
    let origin = build.details.origin.as_ref().unwrap();
    assert_eq!(origin.kind, OriginKind::Worktree);
    assert_eq!(
        origin.detail.as_deref(),
        Some("Worktree of app, on fix-audio, made by Claude Code")
    );
    w.gate(build).unwrap();
}

#[test]
fn a_build_in_a_checkout_inside_the_project_is_a_build_somewhere_else() {
    let mut w = World::new();
    w.rust("Code/app", 40);
    w.file("Code/app/.gitignore", 40, "/target\n/.claude\n");
    w.commit("Code/app", 40);
    w.profile("Code/app/target/debug", 40);
    let tree = "Code/app/.claude/worktrees/night-market";
    let there = w.at(tree);
    w.git(
        "Code/app",
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "night-market",
            there.to_str().unwrap(),
        ],
    );
    w.target(&format!("{tree}/target"), 40);
    w.profile(&format!("{tree}/target/debug"), 40);

    // An agent is building in its own checkout, inside the project.
    w.h.processes = vec![process("claude", &there), process("cargo", &there)];
    let found = w.scan();
    let build = |checkout: &Path| {
        found
            .iter()
            .find(|c| c.path == checkout.join("target"))
            .unwrap_or_else(|| panic!("{:?}", labels(&found)))
    };
    let main = build(&w.at("Code/app"));
    assert!(suggested(main), "{:#?}", main.assessment);
    w.gate_as(main, Bidding::Scuttle, w.h.processes.clone())
        .unwrap();
    let busy = build(&there);
    assert!(!suggested(busy));
    let refusal = w.gate_as(busy, Bidding::User, w.h.processes.clone());
    assert_eq!(refusal.unwrap_err().code(), "in_use");

    // Started over there, and writing here after all.
    let writing_here = Process {
        mentions: vec![w.at("Code/app/target/debug/deps")],
        ..process("rustc", &there)
    };
    let refusal = w.gate_as(main, Bidding::User, vec![writing_here]);
    assert_eq!(refusal.unwrap_err().code(), "in_use");

    // A repository of its own in here may well build into this one's folder.
    fs::create_dir_all(w.at("Code/app/crates/physics/.git")).unwrap();
    let member = process("cargo", &w.at("Code/app/crates/physics"));
    let refusal = w.gate_as(main, Bidding::User, vec![member]);
    assert_eq!(refusal.unwrap_err().code(), "in_use");
}

// ---- JavaScript ------------------------------------------------------------

fn web(w: &World, rel: &str, days: i64, package: &str) {
    w.file(&format!("{rel}/package.json"), days, package);
    w.file(
        &format!("{rel}/package-lock.json"),
        days,
        "{\"packages\":{\"node_modules/a\":{\n\"resolved\": \"https://registry.npmjs.org/a/-/a-1.0.0.tgz\"\n}}}",
    );
    w.file(&format!("{rel}/src/index.ts"), days, "export {};\n");
}

fn packages(w: &World, rel: &str, days: i64) {
    w.piece(&format!("{rel}/node_modules/a/index.js"), 3000);
    w.file(&format!("{rel}/node_modules/a/package.json"), 3000, "{}");
    w.file(
        &format!("{rel}/node_modules/.package-lock.json"),
        days,
        "{}",
    );
}

#[test]
fn installed_packages_stay_while_the_project_is_in_use() {
    let w = World::new();
    web(&w, "Code/shop", 2, "{\"name\":\"shop\"}");
    packages(&w, "Code/shop", 100);
    let found = w.scan();
    let modules = get(&found, "Installed packages");
    assert!(
        !suggested(modules),
        "they are read every day and never written"
    );
    assert!(says(modules, |k| matches!(
        k,
        EvidenceKind::NeededByProject { .. }
    )));

    // Two weeks is enough for a build and not for something to download.
    for (days, expected) in [(20, false), (45, true)] {
        let w = World::new();
        web(&w, "Code/shop", days, "{\"name\":\"shop\"}");
        packages(&w, "Code/shop", 100);
        let found = w.scan();
        let modules = get(&found, "Installed packages");
        assert_eq!(suggested(modules), expected, "{days} days");
        assert!(modules.details.cost.as_deref().unwrap().contains("npm ci"));
        w.gate(modules).unwrap();
    }
}

#[test]
fn packages_that_may_not_come_back_are_not_recommended() {
    let quiet = |change: &dyn Fn(&World)| {
        let w = World::new();
        web(&w, "Code/shop", 60, "{\"name\":\"shop\"}");
        packages(&w, "Code/shop", 60);
        change(&w);
        let found = w.scan();
        get(&found, "Installed packages").clone()
    };
    assert!(suggested(&quiet(&|_| {})));
    let private = quiet(&|w| {
        w.file(
            "Code/shop/package-lock.json",
            60,
            "\"resolved\": \"https://deploy:hunter2@npm.corp.example/a.tgz\"\n",
        );
    });
    assert!(!suggested(&private));
    let told = format!("{:?}{:?}", private.evidence, private.assessment);
    assert!(told.contains("npm.corp.example") && !told.contains("hunter2"));
    assert!(!suggested(&quiet(&|w| {
        fs::remove_file(w.at("Code/shop/package-lock.json")).unwrap();
    })));
    assert!(!suggested(&quiet(&|w| {
        w.file(
            "Code/shop/node_modules/a/patched-by-hand.js",
            58,
            "// fixed",
        );
    })));
}

#[test]
fn work_in_one_corner_of_a_monorepo_keeps_its_shared_packages() {
    let w = World::new();
    fs::create_dir_all(w.at("Code/mono/.git")).unwrap();
    web(&w, "Code/mono", 90, "{\"workspaces\":[\"apps/*\"]}");
    packages(&w, "Code/mono", 90);
    web(&w, "Code/mono/apps/web", 1, "{\"name\":\"web\"}");
    let found = w.scan();
    assert!(!suggested(get(&found, "Installed packages")));
}

#[test]
fn a_framework_cache_goes_with_its_framework_and_a_lookalike_does_not() {
    let w = World::new();
    web(&w, "Code/site", 0, "{\"dependencies\":{\"next\":\"16\"}}");
    w.file("Code/site/.next/BUILD_ID", 40, "abc");
    w.file("Code/site/.next/build-manifest.json", 40, "{}");
    w.piece("Code/site/.next/server/app.js", 40);
    let found = w.scan();
    let build = get(&found, "Next.js build");
    assert!(suggested(build));
    let origin = build.details.origin.as_ref().unwrap();
    assert_eq!(origin.detail.as_deref(), Some("Next.js project"));

    web(&w, "Code/site", 0, "{\"name\":\"not a Next.js project\"}");
    assert!(w.scan().is_empty());
}

#[test]
fn a_dist_folder_is_output_only_when_everything_in_it_is() {
    let vite = "{\"devDependencies\":{\"vite\":\"8\"}}";
    let w = World::new();
    web(&w, "Code/site", 60, vite);
    w.file("Code/site/dist/index.html", 60, "<!doctype html>");
    w.piece("Code/site/dist/assets/index-B7x9kQ2a.js", 60);
    assert!(suggested(get(&w.scan(), "Built site or package")));

    // A contract somebody dropped in there.
    w.piece("Code/site/dist/signed-contract.docx", 60);
    assert!(w.scan().is_empty());

    // Scripts written by hand, in a project that does have a bundler.
    let w = World::new();
    web(&w, "Code/lib", 60, vite);
    w.piece("Code/lib/dist/library.js", 60);
    w.file("Code/lib/dist/index.html", 60, "<!doctype html>");
    assert!(w.scan().is_empty());
}

// ---- folders that only share a name ----------------------------------------

#[test]
fn folders_called_build_that_belong_to_people_are_never_mentioned() {
    let w = World::new();
    // No project anywhere near it.
    w.piece("Pictures/build/IMG_0001.raw", 400);
    w.piece("Documents/bin/tax-2019.pdf", 400);
    w.piece("Documents/target/quarterly-goals.xlsx", 400);
    // Right beside a manifest, and still not output.
    web(&w, "Code/house", 400, "{\"name\":\"house\"}");
    w.piece("Code/house/build/floor-plan.dwg", 400);
    w.piece("Code/house/build/quotes/plumber.pdf", 400);
    w.file("Code/tool/setup.py", 400, "from setuptools import setup\n");
    w.piece("Code/tool/build/recordings/interview.wav", 400);
    w.file("Code/native/CMakeLists.txt", 400, "project(native)\n");
    w.piece("Code/native/build/handmade.c", 400);
    w.file("Code/java/build.gradle", 400, "plugins {}\n");
    w.piece("Code/java/build/our-own-build-scripts/release.sh", 400);
    w.file("Code/net/App.csproj", 400, "<Project/>");
    w.piece("Code/net/bin/vendor-sdk.dll", 400);
    w.piece("Code/net/obj/meshes/chair.obj", 400);
    let found = w.scan();
    assert!(found.is_empty(), "{:?}", labels(&found));
}

#[test]
fn source_kept_in_a_build_folder_stays_when_the_rest_goes() {
    let w = World::new();
    let app = "Code/java";
    w.file(&format!("{app}/build.gradle"), 60, "plugins {}\n");
    w.file(
        &format!("{app}/.gitignore"),
        60,
        "build/*\n!build/generated/\n",
    );
    w.piece(&format!("{app}/build/classes/Main.class"), 60);
    w.file(&format!("{app}/build/tmp/compileJava/x"), 60, "x");
    w.piece(&format!("{app}/build/generated/handwritten/Api.java"), 60);
    w.piece(&format!("{app}/build/release-notes/draft.md"), 60);
    w.commit(app, 60);
    let found = w.scan();
    let build = get(&found, "Build output");
    assert_eq!(parts(build), ["build/classes", "build/tmp"]);
    assert!(says(
        build,
        |k| matches!(k, EvidenceKind::LeftAlone { what } if what.contains("version control"))
    ));
}

#[test]
fn a_password_vault_inside_a_build_folder_blocks_all_of_it() {
    let w = World::new();
    w.rust("Code/app", 60);
    w.profile("Code/app/target/debug", 60);
    // A package's test certificate is not a secret; a vault is.
    w.file("Code/app/target/debug/deps/fixture.pem", 60, "test data");
    assert!(suggested(get(&w.scan(), "Cargo build output")));
    w.file("Code/app/target/debug/deps/personal.kdbx", 60, "secrets");
    let found = w.scan();
    let build = get(&found, "Cargo build output");
    assert_eq!(build.assessment.eligibility, Eligibility::Blocked);
    assert_eq!(w.gate(build).unwrap_err().code(), "refused");
}

// ---- Java, Python, .NET, C++ ------------------------------------------------

#[test]
fn a_gradle_build_with_many_modules_is_one_line_split_by_what_is_still_built() {
    let w = World::new();
    let app = "Code/android";
    fs::create_dir_all(w.at(&format!("{app}/.git"))).unwrap();
    w.file(
        &format!("{app}/settings.gradle.kts"),
        1,
        "include(\":app\")\n",
    );
    for (module, days) in [("app", 1), ("core", 50), ("legacy", 90)] {
        w.file(
            &format!("{app}/{module}/build.gradle.kts"),
            100,
            "plugins {}\n",
        );
        w.piece(&format!("{app}/{module}/build/intermediates/x.dex"), days);
        w.file(&format!("{app}/{module}/build/tmp/t"), days, "x");
    }
    w.piece(
        &format!("{app}/app/build/outputs/apk/release/app-release.apk"),
        1,
    );
    let found = w.scan();
    assert_eq!(labels(&found), ["Build output", "Old output of 2 modules"]);
    let old = get(&found, "Old output of 2 modules");
    assert_eq!(parts(old), ["core/build", "legacy/build"]);
    let current = get(&found, "Build output");
    assert!(!parts(current).iter().any(|p| p.contains("outputs")));
    assert!(says(
        current,
        |k| matches!(k, EvidenceKind::LeftAlone { what } if what.contains("outputs"))
    ));
}

#[test]
fn maven_output_goes_and_what_was_installed_locally_stays() {
    let w = World::new();
    w.file("Code/service/pom.xml", 60, "<project/>");
    w.piece("Code/service/target/service-1.0.jar", 60);
    w.file("Code/service/target/maven-status/x", 60, "x");
    w.piece(
        ".m2/repository/com/ours/client/1.0-SNAPSHOT/client-1.0-SNAPSHOT.jar",
        60,
    );
    w.file(
        ".m2/repository/com/ours/client/1.0-SNAPSHOT/maven-metadata-local.xml",
        60,
        "<m/>",
    );
    let found = w.scan();
    assert_eq!(labels(&found), ["Build output"]);
    assert!(suggested(&found[0]));
    assert!(found[0]
        .details
        .cost
        .as_deref()
        .unwrap()
        .contains("stays there"));
}

#[test]
fn python_leftovers_are_told_apart_from_the_environment_that_runs_the_project() {
    let w = World::new();
    let app = "Code/model";
    w.file(
        &format!("{app}/pyproject.toml"),
        2,
        "[project]\nname = \"model\"\n",
    );
    w.file(&format!("{app}/uv.lock"), 2, "version = 1\n");
    w.piece(&format!("{app}/pkg/__pycache__/train.cpython-314.pyc"), 90);
    w.piece(
        &format!("{app}/pkg/sub/__pycache__/data.cpython-314.pyc"),
        90,
    );
    w.piece(&format!("{app}/notes/__pycache__/my-notes.txt"), 90);
    w.file(&format!("{app}/.mypy_cache/CACHEDIR.TAG"), 90, "x");
    w.piece(&format!("{app}/.mypy_cache/3.14/x.json"), 90);
    w.file(&format!("{app}/.venv/pyvenv.cfg"), 200, "home = /usr/bin\n");
    w.file(&format!("{app}/.venv/bin/python"), 200, "x");
    w.piece(
        &format!("{app}/.venv/lib/python3.14/site-packages/torch/t.so"),
        200,
    );
    let found = w.scan();
    assert_eq!(
        labels(&found),
        [
            "Compiled Python files",
            "Python environment",
            "Python tool caches"
        ]
    );
    let compiled = get(&found, "Compiled Python files");
    assert_eq!(parts(compiled), ["pkg/__pycache__", "pkg/sub/__pycache__"]);
    assert!(suggested(compiled));
    assert!(
        !suggested(get(&found, "Python environment")),
        "the project runs in it"
    );
}

#[test]
fn dotnet_output_has_to_name_its_project() {
    let w = World::new();
    let app = "Code/api";
    let manifest = w.file(&format!("{app}/Api.csproj"), 60, "<Project/>");
    let assets = |owner: &Path| {
        serde_json::json!({
            "version": 3, "targets": {}, "libraries": {},
            "project": {"restore": {"projectPath": owner}}
        })
        .to_string()
    };
    w.file(
        &format!("{app}/obj/project.assets.json"),
        60,
        &assets(&manifest),
    );
    w.piece(&format!("{app}/obj/Debug/net10.0/Api.dll"), 60);
    w.piece(&format!("{app}/bin/Debug/net10.0/Api.dll"), 60);
    let found = w.scan();
    assert_eq!(parts(get(&found, "Build output")), ["bin", "obj"]);

    // A database the program wrote next to itself.
    w.piece(&format!("{app}/bin/Debug/net10.0/orders.db"), 60);
    let found = w.scan();
    assert_eq!(parts(get(&found, "Build output")), ["obj"]);

    w.file(
        &format!("{app}/obj/project.assets.json"),
        60,
        &assets(Path::new("/somewhere/else/Api.csproj")),
    );
    assert!(w.scan().is_empty());
}

#[test]
fn a_cmake_build_is_known_by_its_own_record_and_not_by_its_place() {
    let w = World::new();
    w.file("Code/engine/CMakeLists.txt", 60, "project(engine)\n");
    let build = w.at("Code/engine/build/debug");
    w.file(
        "Code/engine/build/debug/CMakeCache.txt",
        60,
        &format!(
            "CMAKE_HOME_DIRECTORY:INTERNAL={}\nCMAKE_CACHEFILE_DIR:INTERNAL={}\n",
            w.at("Code/engine").display(),
            build.display()
        ),
    );
    w.piece(
        "Code/engine/build/debug/CMakeFiles/engine.dir/main.cpp.o",
        60,
    );
    let found = w.scan();
    let cmake = found
        .iter()
        .find(|c| label(c).starts_with("CMake build"))
        .unwrap_or_else(|| panic!("{:?}", labels(&found)));
    assert!(suggested(cmake));
    assert_eq!(cmake.path, build);

    // Copied somewhere else, it no longer is what its record says.
    fs::rename(&build, w.at("Code/engine/build/copy")).unwrap();
    assert!(w.scan().is_empty());
}

// ---- game engines ----------------------------------------------------------

#[test]
fn unity_caches_are_found_and_assets_and_recovery_files_are_not() {
    let w = World::new();
    let game = "Code/Island";
    w.piece(&format!("{game}/Assets/Models/boat.fbx"), 60);
    w.file(
        &format!("{game}/ProjectSettings/ProjectVersion.txt"),
        60,
        "m_EditorVersion: 6000.3.1f1\n",
    );
    w.piece(&format!("{game}/Library/ArtifactDB"), 60);
    w.piece(&format!("{game}/Library/Artifacts/00/00aa"), 60);
    w.piece(&format!("{game}/Library/ShaderCache/shader/x.bin"), 60);
    w.piece(&format!("{game}/Library/LastSceneManagerSetup.txt"), 60);
    w.file(&format!("{game}/Temp/UnityLockfile"), 60, "");
    w.piece(&format!("{game}/Temp/UnityTempFile-1"), 60);
    w.piece(&format!("{game}/Temp/__Backupscenes/0.backup"), 60);
    let found = w.scan();
    assert_eq!(
        labels(&found),
        [
            "Unity build and shader caches",
            "Unity imported assets",
            "Unity working files"
        ]
    );
    assert!(found.iter().all(|c| c.category == Category::GameDev));
    let moving: Vec<PathBuf> = found.iter().flat_map(|c| c.moving_paths()).collect();
    for kept in [
        "Assets/Models/boat.fbx",
        "Library/LastSceneManagerSetup.txt",
        "Temp/__Backupscenes/0.backup",
        "ProjectSettings/ProjectVersion.txt",
    ] {
        let kept = w.at(&format!("{game}/{kept}"));
        assert!(
            !moving.iter().any(|m| kept.starts_with(m)),
            "{}",
            kept.display()
        );
    }
    assert!(suggested(get(&found, "Unity build and shader caches")));
    let import = get(&found, "Unity imported assets");
    assert!(!suggested(import), "hours of importing is a decision");
    assert!(import.details.cost.as_deref().unwrap().contains("hours"));
}

#[test]
fn unreal_autosaves_and_saves_are_never_part_of_a_cleanup() {
    let w = World::new();
    let game = "Code/Tides";
    w.file(
        &format!("{game}/Tides.uproject"),
        60,
        "{\"FileVersion\":3,\"EngineAssociation\":\"5.7\"}",
    );
    for rel in [
        "Content/Maps/Harbour.umap",
        "Saved/Autosaves/Game/Harbour_Auto1.umap",
        "Saved/Backup/Harbour.umap",
        "Saved/SaveGames/slot1.sav",
        "Saved/Config/MacEditor/EditorPerProjectUserSettings.ini",
        "Saved/Screenshots/shot.png",
        "Saved/Crashes/report/minidump.dmp",
        "Plugins/Bought/Intermediate/Build/x.o",
    ] {
        w.piece(&format!("{game}/{rel}"), 60);
    }
    for rel in [
        "Intermediate/Build/Mac/x.o",
        "DerivedDataCache/VT/x.uddc",
        "Saved/ShaderDebugInfo/x.usf",
        "Saved/StagedBuilds/Mac/Tides.pak",
        "Plugins/Ours/Intermediate/Build/x.o",
        "Plugins/Ours/Source/Ours.cpp",
    ] {
        w.piece(&format!("{game}/{rel}"), 60);
    }
    let found = w.scan();
    assert_eq!(
        labels(&found),
        [
            "Unreal cooked content and shader dumps",
            "Unreal derived data cache",
            "Unreal intermediate files",
            "Unreal staged builds",
        ]
    );
    assert_eq!(
        parts(get(&found, "Unreal intermediate files")),
        ["Intermediate", "Plugins/Ours/Intermediate"]
    );
    assert!(suggested(get(&found, "Unreal intermediate files")));
    assert!(!suggested(get(&found, "Unreal derived data cache")));
    assert!(!suggested(get(&found, "Unreal staged builds")));
}

#[test]
fn godot_keeps_which_scenes_were_open() {
    let w = World::new();
    w.file("Code/moth/project.godot", 60, "config_version=5\n");
    w.piece("Code/moth/.godot/imported/moth.png-1a.ctex", 60);
    w.piece("Code/moth/.godot/editor/project_metadata.cfg", 60);
    w.file("Code/moth/.godot/uid_cache.bin", 60, "x");
    let found = w.scan();
    let caches = get(&found, "Godot import and shader caches");
    assert_eq!(parts(caches), [".godot/imported"]);
    assert!(suggested(caches));
}

// ---- the person's own decisions --------------------------------------------

#[test]
fn a_project_somebody_set_aside_is_not_looked_at_again() {
    let mut w = World::new();
    w.rust("Code/app", 60);
    w.profile("Code/app/target/debug", 60);
    w.rust("Code/other", 60);
    w.profile("Code/other/target/debug", 60);
    w.h.ignores.paths = vec![w.at("Code/app")];
    let found = w.scan();
    assert_eq!(found.len(), 1);
    assert!(found[0].path.starts_with(w.at("Code/other")));

    w.h.ignores.paths.clear();
    w.h.ignores.categories = vec![Category::DeveloperDebris];
    assert!(w.scan().is_empty());
    w.h.ignores.categories.clear();
    w.h.options.include_developer_debris = false;
    assert!(
        w.scan().is_empty(),
        "projects are only looked at when asked for"
    );
}

#[test]
fn small_things_are_not_worth_a_line() {
    let w = World::new();
    w.rust("Code/app", 60);
    w.file("Code/app/target/debug/.cargo-lock", 60, "");
    w.file("Code/app/target/debug/deps/tiny.rlib", 60, "x");
    assert!(w.scan().is_empty());
}

#[test]
fn a_build_keeps_the_repositories_it_checked_out_and_how_it_was_configured() {
    let w = World::new();
    let build = "Code/engine/build";
    w.file("Code/engine/CMakeLists.txt", 60, "project(engine)\n");
    w.file(
        &format!("{build}/CMakeCache.txt"),
        60,
        &format!(
            "CMAKE_HOME_DIRECTORY:INTERNAL={}\nCMAKE_CACHEFILE_DIR:INTERNAL={}\n",
            w.at("Code/engine").display(),
            w.at(build).display()
        ),
    );
    w.piece(&format!("{build}/CMakeFiles/engine.dir/main.cpp.o"), 60);
    w.piece(&format!("{build}/engine"), 60);
    w.file(&format!("{build}/_deps/fmt-src/.git/HEAD"), 60, "ref: x");
    w.piece(&format!("{build}/engine-1.0.dmg"), 60);
    w.piece(&format!("{build}/notes-about-the-build"), 60);

    w.file(
        "Code/kit/Package.swift",
        60,
        "// swift-tools-version: 6.2\n",
    );
    w.file("Code/kit/.build/workspace-state.json", 60, "{}");
    w.piece("Code/kit/.build/arm64-apple-macosx/debug/Kit.build/x.o", 60);
    w.file(
        "Code/kit/.build/checkouts/swift-log/.git/HEAD",
        60,
        "ref: x",
    );
    let found = w.scan();

    let cmake = found
        .iter()
        .find(|c| label(c).starts_with("CMake"))
        .unwrap();
    assert_eq!(parts(cmake), ["CMakeFiles", "engine"]);
    assert!(suggested(cmake), "{:#?}", cmake.assessment);
    w.gate(cmake).unwrap();
    let swift = get(&found, "Swift package build");
    assert_eq!(parts(swift), ["arm64-apple-macosx"]);
    assert!(suggested(swift));
}

#[test]
fn findings_about_one_project_either_nest_or_have_nothing_in_common() {
    let w = World::new();
    // One repository with a bit of everything in it, worked on every day.
    let repo = "Code/studio";
    w.file(
        &format!("{repo}/package.json"),
        0,
        "{\"workspaces\":[\"web\"],\"scripts\":{\"build\":\"vite build\"}}",
    );
    w.file(&format!("{repo}/package-lock.json"), 1, "{}");
    w.piece(&format!("{repo}/node_modules/a/index.js"), 90);
    w.file(&format!("{repo}/node_modules/.package-lock.json"), 90, "{}");
    w.piece(&format!("{repo}/node_modules/.vite/deps/a.js"), 90);
    w.piece(&format!("{repo}/node_modules/.cache/babel/x.json"), 90);
    w.file(
        &format!("{repo}/web/package.json"),
        0,
        "{\"scripts\":{\"build\":\"next build\"},\"dependencies\":{\"next\":\"16\"}}",
    );
    w.piece(&format!("{repo}/web/.next/cache/webpack/0.pack"), 90);
    w.file(&format!("{repo}/web/.next/BUILD_ID"), 90, "x");
    w.piece(&format!("{repo}/web/.next/server/app.js"), 90);
    w.file(
        &format!("{repo}/api/pyproject.toml"),
        0,
        "[project]\nname = \"api\"\n",
    );
    for dir in [
        "api/src/api",
        "api/src/api/db",
        "api/build/lib/api",
        "tools",
    ] {
        w.piece(&format!("{repo}/{dir}/__pycache__/x.cpython-314.pyc"), 90);
        w.file(&format!("{repo}/{dir}/x.py"), 90, "x = 1\n");
    }
    w.piece(&format!("{repo}/api/build/bdist.macosx-15/x.so"), 90);
    w.file(&format!("{repo}/api/.pytest_cache/CACHEDIR.TAG"), 90, TAG);
    w.piece(&format!("{repo}/api/.pytest_cache/v/cache/nodeids"), 90);
    w.rust(&format!("{repo}/native"), 0);
    let debug = format!("{repo}/native/target/debug");
    w.file(&format!("{debug}/.cargo-build-lock"), 0, "");
    w.unit(&debug, "serde", "00000000000000aa", 111, 90);
    w.unit(&debug, "app", "00000000000000ab", 111, 90);
    w.unit(&debug, "app", "00000000000000bb", 222, 0);
    w.piece(&format!("{debug}/incremental/app-0a/s-b/work.o"), 90);
    w.profile(&format!("{repo}/native/target/release"), 90);

    let found = w.scan();
    assert!(found.len() >= 9, "{:#?}", labels(&found));
    for a in &found {
        let own = a.moving_paths();
        for b in found.iter().filter(|b| b.id != a.id) {
            let other = b.moving_paths();
            let shared = own
                .iter()
                .filter(|p| other.iter().any(|o| p.starts_with(o)))
                .count();
            assert!(
                shared == 0 || shared == own.len(),
                "{} is half inside {}: {:?}",
                a.display_name,
                b.display_name,
                own
            );
        }
    }
    let compiled = get(&found, "Compiled Python files in api");
    assert!(
        parts(compiled).iter().all(|p| !p.contains("build/")),
        "{:?}",
        parts(compiled)
    );
    // Nesting is known, so a total never counts the same space twice.
    let around = crate::accounting::enclosing(&found);
    let total = crate::accounting::union_bytes(&found);
    let naive: u64 = found.iter().map(|c| c.size).sum();
    assert!(
        !around.is_empty() && total < naive,
        "{around:?} {total} {naive}"
    );
}

#[test]
fn installers_are_known_after_the_files_they_were_built_from_are_gone() {
    let w = World::new();
    let native = "Code/desk/src-tauri";
    let release = format!("{native}/target/release");
    w.rust(native, 0);
    w.file(&format!("{native}/tauri.conf.json"), 0, "{}");
    w.profile(&release, 40);
    w.piece(&format!("{release}/bundle/dmg/Desk_0.1.0_aarch64.dmg"), 40);
    w.piece(&format!("{native}/target/doc/desk/index.html"), 40);
    let known = |found: &[CleanupCandidate]| -> Vec<String> {
        let mut known: Vec<String> = found.iter().map(|c| label(c).to_string()).collect();
        known.sort();
        known
    };
    let kept = ["Finished release installers", "Generated documentation"];
    assert_eq!(known(&w.scan()), [kept[0], kept[1], "Release build files"]);

    for gone in [".fingerprint", "build", "deps", "examples", "incremental"] {
        let _ = std::fs::remove_dir_all(w.at(&format!("{release}/{gone}")));
    }
    let found = w.scan();
    assert_eq!(known(&found), kept, "and no build of which nothing is left");
    let installers = found.iter().find(|c| label(c) == kept[0]).unwrap();
    assert_eq!(parts(installers), ["dmg/Desk_0.1.0_aarch64.dmg"]);
    assert!(!suggested(installers));

    // Neither is anything else in there Cargo's to give away.
    w.piece(&format!("{release}/notes/draft.txt"), 40);
    assert_eq!(known(&w.scan()), kept);
}

#[test]
fn a_list_without_pieces_never_stands_for_the_whole_folder() {
    let w = World::new();
    let out = w.piece("Code/app/out/plans.txt", 40);
    let (table, measured) = (safety::ProtectedPaths::without_rules(), Default::default());
    let (programs, never) = (Default::default(), || false);
    let effort = super::Effort::Foreground;
    let now = crate::clock::now_unix();
    let look = super::Look::new(&table, &programs, &measured, now, 14, effort, &never);
    let place = super::Place::read(&w.at("Code/app")).unwrap();
    let ground = super::ground_again(&place.root, "test", false, &look);
    let checked = |parts: Option<Vec<String>>| {
        let base = out.parent().unwrap().to_path_buf();
        let unit = super::Unit::new("test", "out", "Output", base, &look);
        super::check(&super::Unit { parts, ..unit }, &place, &ground, &look)
    };
    assert_eq!(checked(None).unwrap().files, 1);
    assert_eq!(checked(Some(vec!["plans.txt".into()])).unwrap().files, 1);
    assert!(checked(Some(Vec::new())).is_none());
}
