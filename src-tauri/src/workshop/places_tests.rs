//! Places that belong to tools, launchers and the system.
//!
//! The harness puts all of them below one made-up home folder, laid out as the
//! real ones are. What surrounds each leftover matters more than the leftover:
//! most of these tests are about the conversation next to the log and the save
//! next to the shader cache.

use std::fs;
use std::path::PathBuf;

use super::tests::*;
use crate::detectors::known_places::KnownPlacesDetector;
use crate::evidence::EvidenceKind;
use crate::model::{Category, CleanupCandidate, OriginKind};
use crate::platform::games::{read_steam_library, GameInstall, GameLibrary, LibraryKind};
use crate::platform::Process;
use crate::safety::assess::{Eligibility, Impact};
use crate::safety::Bidding;

impl World {
    pub(super) fn places(&self) -> Vec<CleanupCandidate> {
        self.h.run_bare(KnownPlacesDetector::new())
    }

    /// What the scan could not find out.
    fn unknowns(&self) -> Vec<String> {
        crate::scanning::run(
            "test",
            &self.h.context(),
            vec![Box::new(KnownPlacesDetector::new())],
            &crate::scanning::SilentObserver,
        )
        .summary
        .incomplete
    }

    /// A path in the folder this kind of computer keeps caches in.
    pub(super) fn cache(&self, rel: &str) -> String {
        self.below_home(
            &crate::platform::Surroundings::of(self.h.home.clone()).caches,
            rel,
        )
    }

    pub(super) fn data(&self, rel: &str) -> String {
        self.below_home(
            &crate::platform::Surroundings::of(self.h.home.clone()).data,
            rel,
        )
    }

    fn below_home(&self, folder: &std::path::Path, rel: &str) -> String {
        let inside = folder.strip_prefix(&self.h.home).unwrap();
        format!("{}/{rel}", inside.to_str().unwrap().replace('\\', "/"))
    }

    fn running(&self, c: &CleanupCandidate, who: &str) -> crate::Result<()> {
        self.gate_as(c, Bidding::User, vec![Process::named(who)])
    }
}

/// None of the findings reaches, or lies around, any of these.
pub(super) fn untouched(w: &World, found: &[CleanupCandidate], paths: &[&str]) {
    for path in paths {
        let path = w.at(path);
        assert!(path.exists(), "{} is not in this fixture", path.display());
        for c in found {
            for moving in c.moving_paths() {
                assert!(
                    !path.starts_with(&moving) && !moving.starts_with(&path),
                    "{:?} would take {} along",
                    label(c),
                    path.display()
                );
            }
        }
    }
}

// ---- coding agents ----------------------------------------------------------

#[test]
fn an_agents_old_logs_can_go_and_everything_it_knows_stays() {
    let w = World::new();
    w.piece(".claude/debug/old-session.txt", 40);
    w.piece(".claude/debug/today.txt", 0);
    let precious = [
        ".claude/projects/-Users-me-app/5f1c.jsonl",
        ".claude/file-history/5f1c/a1b2",
        ".claude/plans/refactor.md",
        ".claude/skills/review/SKILL.md",
        ".claude/agent-memory/notes.md",
        ".claude/settings.json",
        ".claude/history.jsonl",
        ".claude/.credentials.json",
        ".codex/auth.json",
        ".codex/history.jsonl",
        ".codex/sessions/2026/01/rollout.jsonl",
        ".gemini/tmp/ab12/chats/session.json",
        ".gemini/history/ab12/HEAD",
        ".local/share/opencode/storage/session.json",
    ];
    for path in precious {
        w.piece(path, 400);
    }
    w.piece(".codex/log/codex-tui.log", 90);
    w.piece(".local/share/opencode/log/2026-01-01.log", 90);
    let found = w.places();

    assert_eq!(labels(&found), ["Old logs", "Old logs", "Old logs"]);
    let claude = found
        .iter()
        .find(|c| c.details.origin.as_ref().unwrap().name == "Claude Code")
        .unwrap();
    assert_eq!(parts(claude), ["old-session.txt"]);
    assert_eq!(claude.category, Category::AgentLeftovers);
    assert!(suggested(claude), "{:#?}", claude.assessment);
    untouched(&w, &found, &precious);
    untouched(&w, &found, &[".claude/debug/today.txt"]);
    w.gate(claude).unwrap();
}

#[test]
fn an_editor_with_an_agent_loses_old_logs_and_nothing_else() {
    let w = World::new();
    let data = if cfg!(target_os = "macos") {
        "Library/Application Support/Cursor"
    } else if cfg!(windows) {
        "AppData/Roaming/Cursor"
    } else {
        ".config/Cursor"
    };
    let at = |rel: &str| format!("{data}/{rel}");
    w.piece(&at("logs/20260101T093000/main.log"), 90);
    let stays = [
        at("logs/20260801T093000/main.log"),
        at("logs/notes/mine.txt"),
        at("User/globalStorage/state.vscdb"),
        at("User/workspaceStorage/ab12/chats.json"),
        at("User/History/1f/entries.json"),
        at("User/settings.json"),
    ];
    w.piece(&stays[0], 1);
    for path in &stays[1..] {
        w.piece(path, 400);
    }
    let found = w.places();
    let old = get(&found, "Old logs");
    assert_eq!(old.details.origin.as_ref().unwrap().name, "Cursor");
    assert_eq!(parts(old), ["20260101T093000"]);
    assert_eq!(old.category, Category::AgentLeftovers);
    untouched(&w, &found, &stays.each_ref().map(String::as_str));
    w.gate(old).unwrap();
}

#[test]
fn recordings_an_agent_made_to_be_watched_are_a_persons_choice() {
    let w = World::new();
    w.piece(".gemini/antigravity/browser_recordings/a1/0001.jpg", 60);
    w.piece(".gemini/antigravity/browser_recordings/b2/0001.jpg", 1);
    w.piece(".gemini/antigravity/brain/task.md", 60);
    w.piece(".gemini/antigravity/conversations/c.pb", 60);
    let found = w.places();
    let old = get(&found, "Old browser recordings");
    assert_eq!(parts(old), ["a1"]);
    assert_eq!(old.assessment.eligibility, Eligibility::ByChoice);
    assert!(
        !old.assessment.impact.may_expire(),
        "kept in the Drawer until removed"
    );
    untouched(
        &w,
        &found,
        &[
            ".gemini/antigravity/brain",
            ".gemini/antigravity/conversations",
        ],
    );
}

#[test]
fn session_folders_are_offered_once_the_session_is_long_over() {
    let w = World::new();
    let session = |id: &str| format!("tmp/claude-501/-Users-me-app/{id}/scratchpad");
    w.piece(&format!("{}/capture.png", session("aaaa")), 45);
    w.piece(&format!("{}/notes.txt", session("bbbb")), 20);
    // A checkout somebody might still want.
    w.piece(&format!("{}/clone/src/lib.rs", session("cccc")), 45);
    w.commit(&format!("{}/clone", session("cccc")), 45);
    let found = w.places();

    let old = get(&found, "Old session folders");
    assert_eq!(parts(old), ["-Users-me-app/aaaa"]);
    assert_eq!(old.assessment.eligibility, Eligibility::ByChoice);
    assert_eq!(old.category, Category::AgentLeftovers);
    // The temporary folder around it is somebody else's department.
    untouched(&w, &found, &[&session("bbbb"), &session("cccc")]);
}

#[test]
fn what_agents_build_in_their_own_checkouts_is_found_there() {
    builds_in_checkouts(&World::new());
    // Codex and all it keeps on another drive, behind a link.
    let w = World::new();
    fs::create_dir_all(w.at("drive/codex")).unwrap();
    w.link(".codex", "drive/codex");
    builds_in_checkouts(&w);
}

fn builds_in_checkouts(w: &World) {
    w.rust("Code/app", 0);
    w.file("Code/app/.gitignore", 0, "/target\n");
    w.commit("Code/app", 0);
    fs::create_dir_all(w.at(".codex/worktrees/ab12")).unwrap();
    let checkout = w.at(".codex/worktrees/ab12/app");
    w.git(
        "Code/app",
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "codex/fix",
            checkout.to_str().unwrap(),
        ],
    );
    w.target(".codex/worktrees/ab12/app/target", 40);
    w.profile(".codex/worktrees/ab12/app/target/debug", 40);
    // And a project that only ever lived in a session's scratch space.
    w.rust("tmp/claude-501/x/1234/scratchpad/probe", 40);
    w.profile("tmp/claude-501/x/1234/scratchpad/probe/target/debug", 40);
    let found = w.scan();

    let origin = |c: &CleanupCandidate| c.details.origin.clone().unwrap();
    let theirs: Vec<&CleanupCandidate> = found
        .iter()
        .filter(|c| c.category == Category::AgentLeftovers)
        .collect();
    let in_worktree = theirs
        .iter()
        .find(|c| origin(c).kind == OriginKind::Worktree)
        .unwrap();
    assert!(suggested(in_worktree), "{:#?}", in_worktree.assessment);
    assert_eq!(
        origin(in_worktree).detail.as_deref(),
        Some("Worktree of app, on codex/fix, made by Codex")
    );
    let in_scratch = theirs.iter().find(|c| origin(c).name == "probe").unwrap();
    assert_eq!(
        origin(in_scratch).detail.as_deref(),
        Some("Made by Claude Code")
    );
    assert!(suggested(in_scratch));
}

// ---- package caches ------------------------------------------------------------

pub(super) fn npm(w: &World, days: i64) -> String {
    let root = if cfg!(windows) {
        w.data("npm-cache")
    } else {
        ".npm".into()
    };
    // Large enough for a cache that is always being used.
    for n in 0..6 {
        w.piece(&format!("{root}/_cacache/content-v2/sha512/a/{n}"), days);
    }
    w.file(&format!("{root}/_cacache/index-v5/aa/x"), days, "{}");
    root
}

#[test]
fn a_package_cache_goes_as_a_whole_or_not_at_all() {
    let w = World::new();
    let root = npm(&w, 2);
    let found = w.places();
    let cache = get(&found, "Downloaded packages");
    assert_eq!(cache.path, w.at(&format!("{root}/_cacache")));
    assert_eq!(cache.category, Category::DevCaches);
    assert_eq!(cache.assessment.impact, Impact::Redownloadable);
    // In use every day, so it is offered with its price and never proposed.
    assert_eq!(cache.assessment.eligibility, Eligibility::ByChoice);
    assert!(cache
        .details
        .cost
        .as_deref()
        .unwrap()
        .contains("downloads it again"));
    w.gate(cache).unwrap();

    // npm shares it between everything it does, wherever that is.
    let busy = w.running(cache, "npm").unwrap_err();
    assert_eq!(busy.code(), "in_use", "{busy}");
    let unknown = w.gate_as(cache, Bidding::Scuttle, vec![]).unwrap_err();
    assert_eq!(unknown.code(), "refused");
}

#[test]
fn nothing_else_may_reach_into_what_a_tool_manages() {
    use crate::detectors::heavy::HeavyStrayDetector;
    let mut w = World::new();
    let root = npm(&w, 300);
    w.h.options.heavy_threshold = 1;
    let blob = format!("{root}/_cacache/content-v2/sha512/a/0");
    w.piece("Movies/holiday.bin", 300);
    let found = w.h.run_bare(HeavyStrayDetector::new());
    assert!(found.iter().any(|c| c.path.ends_with("holiday.bin")));
    assert!(!found.iter().any(|c| c.path.starts_with(w.at(&root))));

    // An old finding from before this was known is no way in either.
    let mut old = found[0].clone();
    old.path = w.at(&blob);
    old.fingerprint = crate::safety::observe(&old.path).unwrap();
    let err = w.gate(&old).unwrap_err();
    assert_eq!(err.code(), "refused", "{err}");
    assert!(err.to_string().contains("npm manages"), "{err}");
}

#[test]
fn unpacked_crates_go_while_the_downloads_they_came_from_stay() {
    let w = World::new();
    for n in 0..6 {
        w.piece(
            &format!(".cargo/registry/cache/index.crates.io-1/a-{n}.crate"),
            90,
        );
        w.piece(
            &format!(".cargo/registry/src/index.crates.io-1/a-{n}/src/lib.rs"),
            90,
        );
    }
    w.piece(".cargo/bin/just", 90);
    w.file(".cargo/config.toml", 90, "");
    w.file(".cargo/credentials.toml", 90, "secret");
    let found = w.places();

    let unpacked = get(&found, "Unpacked crates");
    assert_eq!(parts(unpacked), ["registry/src"]);
    assert_eq!(unpacked.assessment.impact, Impact::Regenerable);
    assert!(suggested(unpacked), "{:#?}", unpacked.assessment);
    let downloaded = get(&found, "Downloaded crates");
    assert_eq!(downloaded.assessment.impact, Impact::Redownloadable);
    untouched(
        &w,
        &found,
        &[
            ".cargo/bin",
            ".cargo/config.toml",
            ".cargo/credentials.toml",
        ],
    );
    // Without the originals, the unpacked copies are all there is.
    fs::remove_dir_all(w.at(".cargo/registry/cache")).unwrap();
    assert!(labels(&w.places()).is_empty());
}

#[test]
fn only_gradle_versions_nobody_uses_are_superseded() {
    let w = World::new();
    w.piece(".gradle/caches/7.6.4/kotlin-dsl/scripts.bin", 90);
    w.piece(".gradle/caches/9.9.4/kotlin-dsl/scripts.bin", 3);
    w.piece(".gradle/caches/modules-2/files-2.1/org/lib.jar", 400);
    w.piece(".gradle/caches/jars-9/ab/lib.jar", 400);
    w.piece(".gradle/daemon/7.6.4/daemon-1.out.log", 90);
    w.piece(".gradle/wrapper/dists/gradle-7.6.4-bin/x/gradle.zip", 400);
    w.file(".gradle/gradle.properties", 400, "token=secret");
    let found = w.places();
    let caches = get(&found, "Caches of unused Gradle versions");
    assert_eq!(parts(caches), ["7.6.4"]);
    assert!(suggested(caches), "{:#?}", caches.assessment);
    assert_eq!(
        parts(get(&found, "Logs of unused Gradle versions")),
        ["7.6.4"]
    );
    assert_eq!(found.len(), 2, "{:?}", labels(&found));
}

#[test]
fn browsers_stay_as_long_as_one_project_asks_for_them() {
    let w = World::new();
    let store = w.cache("ms-playwright");
    let client = "Code/app/node_modules/playwright-core";
    w.file(
        &format!("{client}/browsers.json"),
        1,
        r#"{"browsers":[{"name":"chromium","revision":"1200"},
            {"name":"chromium-headless-shell","revision":"1200"},
            {"name":"webkit","revision":"2100","revisionOverrides":{"mac14-arm64":"2090"}}]}"#,
    );
    for browser in [
        "chromium-1200",
        "chromium_headless_shell-1200",
        "webkit-2100",
        "webkit_mac14_arm64_special-2090",
        "chromium-1100",
        "firefox-1400",
    ] {
        w.piece(&format!("{store}/{browser}/browser.bin"), 60);
    }
    // A profile somebody is signed in with, from a neighbour of Playwright's.
    w.piece(
        &w.cache("ms-playwright-mcp/mcp-chrome-1a/Default/Cookies"),
        60,
    );
    let link = w.file(
        &format!("{store}/.links/0a1b"),
        60,
        w.at(client).to_str().unwrap(),
    );
    let found = w.places();
    let unused = get(&found, "Browsers nothing uses");
    assert_eq!(parts(unused), ["chromium-1100", "firefox-1400"]);
    assert!(suggested(unused), "{:#?}", unused.assessment);
    assert_eq!(found.len(), 1, "{:?}", labels(&found));

    // The project is deleted: now nothing asks for any of them.
    fs::remove_dir_all(w.at("Code/app")).unwrap();
    assert_eq!(parts(get(&w.places(), "Browsers nothing uses")).len(), 6);

    // It is only out of reach: then nobody can say.
    let away = if cfg!(windows) {
        "Q:\\app\\playwright-core"
    } else {
        "/Volumes/no such drive/app"
    };
    fs::write(link, away).unwrap();
    assert!(w.places().is_empty());
}

#[test]
fn a_go_cache_says_what_it_is_before_anybody_believes_it() {
    let w = World::new();
    let cache = w.cache("go-build");
    for n in 0..6 {
        w.piece(&format!("{cache}/0a/{n}-d"), 60);
    }
    assert!(w.places().is_empty(), "a name is not enough");
    w.file(
        &format!("{cache}/README"),
        60,
        "This directory holds cached build artifacts from the Go build system.\n",
    );
    let found = w.places();
    assert!(suggested(get(&found, "Build cache")));
    assert_eq!(w.running(&found[0], "go").unwrap_err().code(), "in_use");
}

#[test]
fn stores_that_projects_are_linked_to_are_shown_with_the_command_that_cleans_them() {
    let mut w = World::new();
    w.h.options.worth_mentioning = 512;
    let pnpm = if cfg!(windows) {
        w.data("pnpm/store")
    } else {
        ".local/share/pnpm/store".into()
    };
    let uv = if cfg!(windows) {
        w.data("uv/cache")
    } else {
        ".cache/uv".into()
    };
    w.piece(&format!("{pnpm}/v10/files/00/ab"), 200);
    w.piece(&format!("{uv}/wheels-v5/pypi/a"), 200);
    w.file(
        &format!("{uv}/CACHEDIR.TAG"),
        200,
        "Signature: 8a477f597d28d172789f06886806bc55",
    );
    w.piece(".m2/repository/org/lib/1.0/lib-1.0.jar", 200);
    w.piece(".nuget/packages/newtonsoft.json/13.0.1/lib.dll", 200);
    let found = w.places();
    assert_eq!(found.len(), 4, "{:?}", labels(&found));
    for c in &found {
        assert_eq!(
            c.assessment.eligibility,
            Eligibility::Blocked,
            "{:?}",
            label(c)
        );
        assert!(w.gate_as(c, Bidding::UserSpecific, vec![]).is_err());
    }
    let says_how = |command: &str| {
        found
            .iter()
            .any(|c| c.assessment.blocked.as_ref().unwrap().contains(command))
    };
    assert!(says_how("pnpm store prune"));
    assert!(says_how("uv cache prune"));
    assert!(says_how("dotnet nuget locals"));
}

#[test]
fn a_game_run_from_godot_keeps_its_saves() {
    let w = World::new();
    let game = if cfg!(windows) {
        "AppData/Roaming/Godot/app_userdata/Platformer".to_string()
    } else {
        w.data("Godot/app_userdata/Platformer")
    };
    w.piece(&format!("{game}/shader_cache/CanvasShaderRD/x.cache"), 60);
    w.piece(&format!("{game}/logs/godot.log"), 60);
    w.piece(&format!("{game}/save_1.tres"), 60);
    let found = w.places();
    let c = get(&found, "Shader cache and logs of test runs");
    assert_eq!(parts(c), ["logs", "shader_cache"]);
    assert_eq!(c.category, Category::GameDev);
    assert_eq!(c.details.origin.as_ref().unwrap().name, "Platformer");
    untouched(&w, &found, &[&format!("{game}/save_1.tres")]);
}

// ---- temporary files, logs and updates --------------------------------------------

#[test]
fn old_temporary_files_go_one_by_one_and_only_when_nothing_in_them_is_work() {
    let w = World::new();
    w.piece("tmp/com.example.export/render.bin", 40);
    w.piece("tmp/scratch-1f.bin", 40);
    w.piece("tmp/busy/chunk.bin", 1);
    w.piece("tmp/com.apple.launchd.x/render", 40);
    w.piece("tmp/unpacked/letter.docx", 40);
    w.file("tmp/unpacked/readme.txt", 40, "x");
    w.piece("tmp/experiment/notes.txt", 40);
    w.commit("tmp/experiment", 40);
    w.piece("tmp/mixed/old.bin", 40);
    w.piece("tmp/mixed/new.bin", 0);
    let found = w.places();
    let old = get(&found, "Old temporary files");
    assert_eq!(parts(old), ["com.example.export", "scratch-1f.bin"]);
    assert_eq!(old.category, Category::Temporary);
    assert!(suggested(old), "{:#?}", old.assessment);
    assert!(says(
        old,
        |k| matches!(k, EvidenceKind::LeftAlone { what } if what.contains("letter.docx"))
    ));
    untouched(
        &w,
        &found,
        &[
            "tmp/unpacked",
            "tmp/experiment",
            "tmp/busy",
            "tmp/mixed",
            "tmp/com.apple.launchd.x",
        ],
    );

    // Something started using one of them, and the rest is still what it was.
    w.gate(old).unwrap();
    w.piece("tmp/com.example.export/render.bin", 0);
    assert_eq!(w.gate(old).unwrap_err().code(), "stale");
}

#[test]
fn temporary_files_are_looked_at_without_developer_cleanup() {
    let mut w = World::new();
    w.h.options.include_developer_debris = false;
    w.piece("tmp/scratch-1f.bin", 40);
    w.piece(".claude/debug/old-session.txt", 40);
    npm(&w, 90);
    assert_eq!(labels(&w.places()), ["Old temporary files"]);
}

#[test]
fn builds_that_never_finished_are_known_by_the_names_only_they_use() {
    let w = World::new();
    w.piece("tmp/rustcA1b2C3/crate.o", 5);
    w.piece("tmp/cargo-installXy12/release/tool", 5);
    w.piece("tmp/go-build1234567/b001/x.a", 5);
    // Fresh, or not one of those names after all.
    w.piece("tmp/go-build7654321/b001/x.a", 1);
    w.piece("tmp/rustc notes.d/todo.txt", 5);
    let found = w.places();
    let builds = get(&found, "Unfinished builds and installs");
    assert_eq!(
        parts(builds),
        ["cargo-installXy12", "go-build1234567", "rustcA1b2C3"]
    );
    assert!(suggested(builds), "{:#?}", builds.assessment);
    assert_eq!(found.len(), 1, "{:?}", labels(&found));
}

#[test]
fn logs_and_crash_reports_are_judged_by_the_folder_they_are_filed_in() {
    let w = World::new();
    w.piece("Library/Logs/Zoom/zoom.log", 60);
    w.piece("Library/Logs/Zoom/today.log", 0);
    w.piece("Library/Logs/OldTool/run.log", 60);
    w.piece("Library/Logs/DiagnosticReports/App-2026-01-01.ips", 60);
    w.piece("Library/Logs/DiagnosticReports/App-2026-12-30.ips", 1);
    w.piece("Library/Logs/DiagnosticReports/keep-this.txt", 60);
    let found = w.places();
    assert_eq!(parts(get(&found, "Old application logs")), ["OldTool"]);
    assert_eq!(
        parts(get(&found, "Old crash reports")),
        ["App-2026-01-01.ips"]
    );
    assert!(found.iter().all(suggested));
}

#[test]
fn updates_that_were_never_installed_leave_the_application_alone() {
    let w = World::new();
    w.piece(
        &w.cache("com.example.Chat.ShipIt/update.a1b2/Chat.app/Contents/MacOS/Chat"),
        30,
    );
    w.file(
        &w.cache("com.example.Chat.ShipIt/ShipItState.plist"),
        30,
        "x",
    );
    w.piece(&w.cache("notes-updater/pending/Notes-2.0.zip"), 30);
    w.piece(&w.cache("notes-updater/installer.exe"), 30);
    w.piece(
        &w.cache("com.example.Player/org.sparkle-project.Sparkle/PersistentDownloads/x/P.dmg"),
        30,
    );
    w.piece(&w.cache("com.example.Player/images/cover.bin"), 30);
    w.piece(
        &w.cache("com.example.New.ShipIt/update.c3d4/New.app/New"),
        0,
    );
    let found = w.places();
    let updates = get(&found, "Leftover update downloads");
    assert_eq!(
        parts(updates),
        [
            "com.example.Chat.ShipIt/update.a1b2",
            "com.example.Player/org.sparkle-project.Sparkle/PersistentDownloads",
            "notes-updater/installer.exe",
            "notes-updater/pending",
        ]
    );
    assert!(suggested(updates), "{:#?}", updates.assessment);
    w.gate(updates).unwrap();
}

#[test]
fn what_unreal_games_and_blender_would_need_to_recover_is_not_litter() {
    let w = World::new();
    let game = w.data(if cfg!(windows) {
        "Racer/Saved"
    } else {
        "Epic/Racer/Saved"
    });
    w.piece(&format!("{game}/Crashes/UE4CC-1/UE4Minidump.dmp"), 60);
    w.piece(&format!("{game}/Logs/Racer.log"), 60);
    w.piece(&format!("{game}/SaveGames/slot.sav"), 60);
    w.piece(&format!("{game}/Config/Input.ini"), 60);
    w.piece("tmp/blender_a01b2c/render.exr", 40);
    w.piece("tmp/town_autosave.blend", 40);
    w.piece("tmp/blender_d3e4f5/quit.blend", 40);
    let found = w.places();
    assert_eq!(
        parts(get(&found, "Old logs and crash dumps of games")).len(),
        2
    );
    assert_eq!(
        parts(get(&found, "Old temporary files")),
        ["blender_a01b2c"]
    );
    untouched(
        &w,
        &found,
        &[
            &format!("{game}/SaveGames"),
            &format!("{game}/Config"),
            "tmp/town_autosave.blend",
            "tmp/blender_d3e4f5",
        ],
    );
}

/// `~/.gradle` on another drive, and everything about Claude Code in a
/// repository of dotfiles, with links where the tools look for them.
#[test]
fn a_tools_folder_that_moved_is_known_where_it_is_now() {
    let w = World::new();
    w.piece("drive/gradle/caches/7.6.4/kotlin-dsl/scripts.bin", 90);
    w.piece("drive/gradle/caches/9.9.4/kotlin-dsl/scripts.bin", 3);
    w.piece("drive/gradle/caches/modules-2/files-2.1/org/lib.jar", 400);
    w.link(".gradle", "drive/gradle");
    w.piece("dotfiles/claude/debug/old-session.txt", 40);
    w.piece("dotfiles/claude/projects/app/chat.jsonl", 40);
    w.file(
        "dotfiles/.gitignore",
        0,
        "/claude/debug\n/claude/projects\n",
    );
    w.commit("dotfiles", 0);
    w.link(".claude", "dotfiles/claude");
    let found = w.places();
    assert_eq!(found.len(), 2, "{:?}", labels(&found));
    let caches = get(&found, "Caches of unused Gradle versions");
    assert_eq!(caches.path, w.at("drive/gradle/caches"));
    let logs = found.iter().find(|c| c.path != caches.path).unwrap();
    assert_eq!(logs.path, w.at("dotfiles/claude/debug"));
    for c in &found {
        assert!(suggested(c), "{:#?}", c.assessment);
        w.gate(c).unwrap();
    }
    let rest = ["drive/gradle/caches/modules-2", "dotfiles/claude/projects"];
    untouched(&w, &found, &rest);
    assert_eq!(w.unknowns(), [""; 0]);
    // The link leads somewhere else by now, and this is just some folder.
    fs::rename(w.at("drive/gradle"), w.at("drive/aside")).unwrap();
    w.piece("drive/new/caches/9.9.4/kotlin-dsl/scripts.bin", 3);
    fs::rename(w.at("drive/new"), w.at("drive/gradle")).unwrap();
    assert!(w.gate(caches).is_err());
}

#[test]
fn a_link_that_leads_nowhere_and_one_for_all_caches_are_reported() {
    let w = World::new();
    w.link(".gradle", "drive/unplugged");
    w.piece("drive/caches/some.app/data.bin", 90);
    let caches = w.cache("");
    let caches = caches.trim_end_matches('/');
    let _ = fs::remove_dir(w.at(caches));
    w.link(caches, "drive/caches");
    assert!(w.places().is_empty(), "{:?}", labels(&w.places()));
    let said = w.unknowns();
    assert_eq!(said.len(), 2, "{said:?}");
    let says = |words: &str| said.iter().any(|s| s.contains(words));
    assert!(says(
        ".gradle leads to a folder that is not there right now"
    ));
    assert!(says("does not follow links in what applications keep"));
}

// ---- games -------------------------------------------------------------------------

/// A Steam library as Steam writes it, read back the way the platform does.
fn steam(w: &World, installed: &[(&str, &str, &str)]) -> GameLibrary {
    let apps = w.at("Steam/steamapps");
    fs::create_dir_all(apps.join("common")).unwrap();
    let escaped = w.at("Steam").display().to_string().replace('\\', "\\\\");
    fs::write(
        apps.join("libraryfolders.vdf"),
        format!("\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\" \"{escaped}\"\n}}\n}}\n"),
    )
    .unwrap();
    for (id, folder, flags) in installed {
        fs::write(
            apps.join(format!("appmanifest_{id}.acf")),
            format!(
                "\"AppState\"\n{{\n\"appid\" \"{id}\"\n\"name\" \"{folder}\"\n\
                 \"StateFlags\" \"{flags}\"\n\"installdir\" \"{folder}\"\n}}\n"
            ),
        )
        .unwrap();
        w.piece(&format!("Steam/steamapps/common/{folder}/game.pak"), 100);
    }
    read_steam_library(&w.at("Steam")).unwrap()
}

#[test]
fn a_game_that_was_removed_is_told_apart_from_one_that_moved() {
    let mut w = World::new();
    let library = steam(&w, &[("1", "Hades", "4")]);
    assert!(library.gaps.is_empty(), "{:?}", library.gaps);
    w.h.libraries = vec![library];
    w.piece("Steam/steamapps/common/Tetris Deluxe/data.pak", 100);
    let found = w.places();
    let gone = get(&found, "Left behind after uninstalling");
    assert_eq!(gone.path, w.at("Steam/steamapps/common/Tetris Deluxe"));
    assert_eq!(gone.category, Category::Games);
    assert_eq!(gone.details.origin.as_ref().unwrap().kind, OriginKind::Game);
    // It may be a copy Steam could pick up again, so it is a choice.
    assert_eq!(gone.assessment.eligibility, Eligibility::ByChoice);
    w.gate(gone).unwrap();

    // The same game turns out to live on another drive.
    let elsewhere = w.at("Second drive/Tetris Deluxe");
    fs::create_dir_all(&elsewhere).unwrap();
    w.h.libraries.push(GameLibrary::from_records(
        LibraryKind::Gog,
        PathBuf::from("records"),
        vec![GameInstall {
            name: "Tetris Deluxe".into(),
            id: "77".into(),
            install_dir: Some(elsewhere),
            unfinished: false,
        }],
    ));
    let found = w.places();
    let moved = get(&found, "Left behind after uninstalling");
    assert!(says(
        moved,
        |k| matches!(k, EvidenceKind::Superseded { by } if by.contains("Second drive"))
    ));
    assert!(suggested(moved), "{:#?}", moved.assessment);
}

#[test]
fn a_library_that_moved_and_left_a_link_is_looked_at_where_it_is() {
    let mut w = World::new();
    let library = steam(&w, &[("1", "Hades", "4")]);
    w.piece("Steam/steamapps/common/Tetris Deluxe/data.pak", 100);
    fs::create_dir_all(w.at("Bigger")).unwrap();
    fs::rename(w.at("Steam/steamapps"), w.at("Bigger/steamapps")).unwrap();
    w.link("Steam/steamapps", "Bigger/steamapps");
    w.h.libraries = vec![library];
    let found = w.places();
    assert_eq!(found.len(), 1, "{:?}", labels(&found));
    assert_eq!(found[0].path, w.at("Bigger/steamapps/common/Tetris Deluxe"));
    w.gate(&found[0]).unwrap();
}

#[test]
fn an_installed_game_is_no_leftover_because_its_record_has_another_name_for_it() {
    let mut w = World::new();
    w.piece("Games/Anno/data.rda", 100);
    w.file("Games/Anno/goggame-7.info", 100, "{}");
    w.link("Old drive", "Games");
    let game = |name: &str, folder: &str| GameInstall {
        name: name.into(),
        id: "7".into(),
        install_dir: Some(w.at(folder)),
        unfinished: false,
    };
    fs::create_dir_all(w.at("Games/Bastion")).unwrap();
    let gog = GameLibrary::from_records(
        LibraryKind::Gog,
        PathBuf::from("records"),
        vec![game("Bastion", "Games/Bastion")],
    );
    let ubisoft = GameLibrary::from_records(
        LibraryKind::Ubisoft,
        PathBuf::from("records"),
        vec![game("Anno", "Old drive/Anno")],
    );
    // It is a leftover as far as GOG can tell ...
    w.h.libraries = vec![gog.clone()];
    assert_eq!(w.places().len(), 1);
    // ... and in use as far as anybody can.
    w.h.libraries = vec![gog, ubisoft];
    assert!(w.places().is_empty(), "{:#?}", w.places());
}

#[test]
fn saves_mods_and_screenshots_keep_a_removed_games_folder_where_it_is() {
    let mut w = World::new();
    w.h.libraries = vec![steam(&w, &[("1", "Hades", "4")])];
    let old = "Steam/steamapps/common/Old RPG";
    for n in 0..3 {
        w.piece(&format!("{old}/engine/shadercache/{n}.bin"), 100);
    }
    w.piece(&format!("{old}/logs/run.log"), 100);
    // Called logs, and somebody keeps something else in it.
    w.piece(&format!("{old}/captains/logs/chapter one.odt"), 100);
    for keep in [
        "saves/slot1.sav",
        "mods/better-trees/mod.json",
        "screenshots/ending.png",
    ] {
        w.piece(&format!("{old}/{keep}"), 100);
    }
    let found = w.places();
    let c = get(&found, "Caches and logs of a removed game");
    assert_eq!(parts(c), ["engine/shadercache", "logs"]);
    assert!(says(c, |k| matches!(k, EvidenceKind::LeftAlone { .. })));
    untouched(
        &w,
        &found,
        &[
            &format!("{old}/saves"),
            &format!("{old}/mods"),
            &format!("{old}/screenshots"),
            &format!("{old}/captains"),
        ],
    );
    w.gate(c).unwrap();
}

#[test]
fn a_library_that_cannot_be_read_completely_makes_every_answer_unknown() {
    let mut w = World::new();
    w.piece("Steam/steamapps/common/Tetris Deluxe/data.pak", 100);
    for n in 0..60 {
        w.piece(&format!("Steam/steamapps/shadercache/999/{n}.bin"), 100);
    }
    steam(&w, &[("1", "Hades", "4")]);
    fs::write(
        w.at("Steam/steamapps/appmanifest_2.acf"),
        "\"AppState\"\n{\n",
    )
    .unwrap();
    w.h.libraries = vec![read_steam_library(&w.at("Steam")).unwrap()];
    assert!(w.places().is_empty(), "{:?}", labels(&w.places()));
    assert!(
        w.unknowns()[0].contains("appmanifest_2.acf"),
        "{:?}",
        w.unknowns()
    );
}

#[test]
fn shader_caches_are_filed_under_the_game_they_belong_to() {
    let mut w = World::new();
    w.piece("Steam/steamapps/shadercache/999/fozpipelinesv6/x.foz", 100);
    for n in 0..60 {
        w.piece(&format!("Steam/steamapps/shadercache/1/{n}.foz"), 100);
    }
    w.h.libraries = vec![steam(&w, &[("1", "Hades", "4")])];
    let found = w.places();
    let gone = get(&found, "Shader caches of removed games");
    assert_eq!(parts(gone), ["999"]);
    assert!(suggested(gone), "{:#?}", gone.assessment);
    let kept = get(&found, "Shader caches");
    assert_eq!(parts(kept), ["1"]);
    assert_eq!(w.running(kept, "steam").unwrap_err().code(), "in_use");
}

#[test]
fn a_download_somebody_may_still_be_waiting_for_is_not_abandoned() {
    let mut w = World::new();
    w.piece("Steam/steamapps/downloading/5/data.bin", 60);
    w.piece("Steam/steamapps/downloading/2/data.bin", 60);
    w.piece("Steam/steamapps/downloading/1/data.bin", 60);
    w.piece("Steam/steamapps/downloading/7/data.bin", 1);
    w.piece("Steam/steamapps/workshop/content/1/mod/x.bin", 600);
    // 1026: an update was started and is waiting to go on.
    w.h.libraries = vec![steam(&w, &[("1", "Hades", "4"), ("2", "Paused", "1026")])];
    let found = w.places();
    let c = get(&found, "Abandoned downloads");
    assert_eq!(parts(c), ["downloading/1", "downloading/5"]);
    assert!(suggested(c), "{:#?}", c.assessment);
    untouched(&w, &found, &["Steam/steamapps/workshop"]);
}

#[test]
fn a_game_bought_in_one_shop_and_run_by_another_belongs_to_both() {
    let mut w = World::new();
    let shared = "Steam/steamapps/common/Anno";
    w.piece(&format!("{shared}/data.rda"), 100);
    w.h.libraries = vec![
        steam(&w, &[("1", "Hades", "4")]),
        GameLibrary::from_records(
            LibraryKind::Ubisoft,
            PathBuf::from("records"),
            vec![GameInstall {
                name: "Anno".into(),
                id: "4553".into(),
                install_dir: Some(w.at(shared)),
                unfinished: false,
            }],
        ),
    ];
    assert!(w.places().is_empty(), "{:?}", labels(&w.places()));
}

#[test]
fn epic_and_gog_leave_marks_and_a_folder_without_one_is_a_strangers() {
    let mut w = World::new();
    let install = |rel: &str| GameInstall {
        name: rel.rsplit('/').next().unwrap().into(),
        id: rel.into(),
        install_dir: Some(w.at(rel)),
        unfinished: false,
    };
    w.piece("Epic/Control/game.pak", 100);
    w.piece("Epic/Control/.egstore/bps/chunk.bin", 60);
    w.piece("Epic/Control/.egstore/A1.manifest", 60);
    w.piece("Epic/Subnautica/.egstore/B2.manifest", 100);
    w.piece("Epic/Family photos/2019.bin", 100);
    w.piece("GOG/Witcher/game.bin", 100);
    w.file("GOG/Gothic/goggame-1207658.info", 100, "{}");
    w.piece("GOG/Gothic/data.vdf", 100);
    w.h.libraries = vec![
        GameLibrary::from_records(
            LibraryKind::Epic,
            w.at("Epic records"),
            vec![install("Epic/Control")],
        ),
        GameLibrary::from_records(
            LibraryKind::Gog,
            w.at("GOG records"),
            vec![install("GOG/Witcher")],
        ),
    ];
    let found = w.places();
    let paths: Vec<_> = found.iter().map(|c| c.path.clone()).collect();
    assert!(paths.contains(&w.at("Epic/Subnautica")));
    assert!(paths.contains(&w.at("GOG/Gothic")));
    assert_eq!(
        parts(get(&found, "Leftover update files")),
        ["Control/.egstore/bps"]
    );
    assert_eq!(found.len(), 3, "{:?}", labels(&found));
    untouched(&w, &found, &["Epic/Family photos", "Epic/Control/game.pak"]);
}
