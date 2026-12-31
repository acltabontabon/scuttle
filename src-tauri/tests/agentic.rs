//! What Scuttle is for, from start to finish: somebody has spent weeks on
//! several projects with several coding agents. They look, they clean up, and
//! nothing they care about is touched.

#[path = "support/developer_home.rs"]
mod developer_home;
mod fixtures;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use developer_home::DeveloperHome;
use fixtures::{chosen, moved, sweep};
use scuttle_core::commands::{AppState, IgnoreScope};
use scuttle_core::model::CleanupCandidate;
use scuttle_core::platform::testing::FixedPlatform;
use scuttle_core::platform::PlatformService;
use scuttle_core::results::{arrange, level_of, Level, Results};
use scuttle_core::scanning::{ScanOptions, SilentObserver};
use scuttle_core::storage::QuarantineRecord;

struct Weeks {
    home: DeveloperHome,
    state: AppState,
    options: ScanOptions,
    _tmp: tempfile::TempDir,
}

impl Weeks {
    fn new() -> Weeks {
        let mut weeks = Weeks::with(128 * 1024, DeveloperHome::furnish);
        weeks.options.worth_mentioning = 64 * 1024;
        weeks
    }

    fn with(piece: usize, furnish: impl FnOnce(&DeveloperHome)) -> Weeks {
        // The usual temporary folder on macOS is one Scuttle keeps out of, and
        // homes are not kept there.
        #[cfg(target_os = "macos")]
        let tmp = tempfile::tempdir_in("/private/tmp").unwrap();
        #[cfg(not(target_os = "macos"))]
        let tmp = tempfile::tempdir().unwrap();
        let home = DeveloperHome::new(tmp.path().join("home/me"), piece, 0);
        furnish(&home);
        let platform: Arc<dyn PlatformService> = Arc::new(
            FixedPlatform::new(&home.root)
                .with_process("finder")
                .with_process_in("claude", "Code/silakbo/.claude/worktrees/night-market")
                .with_process_in("cargo", "Code/silakbo/.claude/worktrees/night-market"),
        );
        Weeks {
            state: AppState::new(platform).expect("app state"),
            options: ScanOptions {
                roots: ["Desktop", "Documents", "Downloads"]
                    .map(|name| home.at(name))
                    .into(),
                developer_roots: vec![home.at("Code"), home.at("Documents/Projects")],
                include_developer_debris: true,
                everywhere: true,
                ..Default::default()
            },
            home,
            _tmp: tmp,
        }
    }

    fn scan(&self) -> Results {
        let id = self.state.start_scan(&self.options).expect("start");
        self.state
            .run_scan_with(&id, self.options.clone(), &SilentObserver)
            .expect("scan");
        arrange(self.recorded(), &self.home.root)
    }

    /// The findings of the last scan as they are kept, with everything that
    /// is needed to act on them.
    fn recorded(&self) -> Vec<CleanupCandidate> {
        let scan = self.state.latest_scan_id().expect("a scan");
        self.state.store().candidates_for_scan(&scan).unwrap()
    }

    fn recommended(&self) -> Vec<CleanupCandidate> {
        let mut found = self.recorded();
        found.retain(|c| level_of(c) == Level::Recommended);
        found
    }

    /// Every file in this home, and every folder, except Scuttle's own.
    fn everything(&self) -> Everything {
        walkdir::WalkDir::new(&self.home.root)
            .into_iter()
            .filter_entry(|e| e.file_name() != ".scuttle")
            .map(|e| {
                let entry = e.unwrap();
                let path = entry.path().to_path_buf();
                let file = entry.file_type().is_file().then(|| {
                    let written = entry.metadata().unwrap().modified().unwrap();
                    (written, blake3::hash(&fs::read(&path).unwrap()))
                });
                (path, file)
            })
            .collect()
    }
}

/// `project: what it is`, for everything at this level.
fn listed(results: &Results, level: Level) -> Vec<String> {
    let mut names: Vec<String> = results
        .groups
        .iter()
        .flat_map(|group| {
            group
                .items
                .iter()
                .filter(|item| level_of(item) == level)
                .map(|item| {
                    let label = item.details.label.as_deref().unwrap_or(&item.display_name);
                    format!("{}: {label}", group.title)
                })
        })
        .collect();
    names.sort();
    names
}

fn items(results: &Results, level: Level) -> Vec<&CleanupCandidate> {
    results
        .groups
        .iter()
        .flat_map(|g| &g.items)
        .filter(|item| level_of(item) == level)
        .collect()
}

/// Put all of these back at once, and expect nothing less.
fn put_back(state: &AppState, held: &[QuarantineRecord]) {
    let ids: Vec<String> = held.iter().map(|record| record.id.clone()).collect();
    for thing in state.restore(&ids).unwrap() {
        let outcome = thing.outcome.expect("it could go back");
        assert_eq!((outcome.renamed, outcome.remaining), (false, 0));
    }
}

/// `project: what it is` with its level and its size, for everything listed.
fn sizes(results: &Results) -> BTreeMap<String, (Level, u64)> {
    let mut all = BTreeMap::new();
    for group in &results.groups {
        for item in &group.items {
            let label = item.details.label.as_deref().unwrap_or(&item.display_name);
            all.insert(
                format!("{}: {label}", group.title),
                (level_of(item), item.size),
            );
        }
    }
    all
}

type Everything = BTreeMap<PathBuf, Option<(SystemTime, blake3::Hash)>>;

/// What is missing, new or different, by name.
fn differences(expected: &Everything, found: &Everything) -> Vec<String> {
    let gone = expected
        .iter()
        .filter_map(|(path, file)| match found.get(path) {
            None => Some(format!("missing: {}", path.display())),
            Some(now) => (now != file).then(|| format!("changed: {}", path.display())),
        });
    let new = found
        .keys()
        .filter(|path| !expected.contains_key(*path))
        .map(|path| format!("new: {}", path.display()));
    gone.chain(new).collect()
}

fn below(path: &Path, places: &[PathBuf]) -> bool {
    places.iter().any(|place| path.starts_with(place))
}

/// What Scuttle recommends taking away in this home, and nothing else.
const RECOMMENDED: [&str; 15] = [
    "Claude Code: Old logs",
    "Codex: Old logs",
    "Isla: Unity build and shader caches",
    "fix-audio: Cargo build output",
    "hula: Compiled Python files",
    "hula: Python tool caches",
    "kwento-web: Next.js build in apps/site",
    "larawan: Built site or package",
    "larawan: Installed packages",
    "orders: Build output of 3 modules",
    "probe: Cargo build output",
    "silakbo: Debug output from another Rust version",
    "silakbo: Old incremental debug caches",
    "silakbo: Release build",
    "talaan: Release build files in src-tauri",
];

#[test]
fn weeks_of_building_are_sorted_into_what_can_go_and_what_somebody_has_to_decide() {
    let weeks = Weeks::new();
    let results = weeks.scan();

    assert_eq!(listed(&results, Level::Recommended), RECOMMENDED);
    // Possible, with a price or a question attached. Never picked in advance.
    assert_eq!(
        listed(&results, Level::Review),
        [
            "Antigravity: Old browser recordings",
            "Cargo: Downloaded crates",
            // An agent is compiling somewhere, and Cargo reads these for it.
            "Cargo: Unpacked crates",
            "Claude Code: Old session folders",
            "Isla: Unity imported assets",
            "hula: Python environment",
            "kwento-web: Installed packages",
            "night-market: Debug build",
            "silakbo: Debug build",
            "talaan: Debug build in src-tauri",
            "talaan: Finished release installers in src-tauri",
        ]
    );
    // The checkout itself is only pointed out.
    assert_eq!(
        listed(&results, Level::Protected),
        ["fix-audio: Quiet worktree"]
    );

    // Everything in one project is together, the largest opportunity first.
    let game = results
        .groups
        .iter()
        .find(|g| g.title == "silakbo")
        .unwrap();
    assert_eq!(game.origin.as_ref().unwrap().active, Some(true));
    assert_eq!((game.totals.recommended.count, game.count), (3, 4));
    let potential: Vec<u64> = results
        .groups
        .iter()
        .map(|g| g.totals.potential())
        .collect();
    assert!(potential.is_sorted_by(|a, b| a >= b), "{potential:?}");
    // Nothing is promised twice: the whole is the sum of its groups, and old
    // parts of a build do not add to the build they are in.
    let together: u64 = results
        .groups
        .iter()
        .map(|g| g.totals.recommended.bytes)
        .sum();
    assert_eq!(results.totals.recommended.bytes, together);
    let whole = items(&results, Level::Review)
        .into_iter()
        .find(|c| c.path == weeks.home.at("Code/silakbo/target/debug"))
        .unwrap();
    let counted =
        game.totals.recommended.bytes + game.totals.review.bytes + game.totals.noticed.bytes;
    let release = game
        .items
        .iter()
        .find(|c| c.path.ends_with("target/release"))
        .unwrap();
    assert_eq!(counted, whole.size + release.size);
}

#[test]
fn clearing_everything_recommended_touches_nothing_else_and_can_be_taken_back() {
    let weeks = Weeks::new();
    let before = weeks.everything();
    let results = weeks.scan();
    let going: Vec<PathBuf> = weeks
        .recommended()
        .iter()
        .flat_map(|c| c.moving_paths())
        .collect();

    let done = moved(&weeks.state, sweep(None));
    assert!(done.refused.is_empty(), "{:#?}", done.refused);
    assert_eq!(done.held.len(), RECOMMENDED.len());
    // What was announced is what the Drawer has now. None of it is free yet.
    let held: u64 = done.held.iter().map(|record| record.size).sum();
    assert_eq!(held, results.totals.recommended.bytes);

    let mut expected = before.clone();
    expected.retain(|path, _| !below(path, &going));
    assert_eq!(differences(&expected, &weeks.everything()), [""; 0]);
    for kept in [
        "Code/silakbo/src/idea.rs",
        "Code/silakbo/.env",
        "Code/silakbo/CLAUDE.md",
        "Code/silakbo/assets/models/harbour.glb",
        "Code/silakbo/.claude/worktrees/fix-audio/src/mixer.rs",
        "Code/silakbo/.claude/worktrees/night-market/target/debug/silakbo",
        "Code/hula/data/labels.sqlite",
        "Code/bahay/build/floor plan.dwg",
        "Documents/target/quarterly goals.xlsx",
        "Documents/Projects/Isla/Assets/Models/boat.fbx",
        "Documents/Projects/Isla/Temp/__Backupscenes/0.backup",
        "Pictures/build/IMG_0001.raw",
        ".claude/projects/-home-Code-silakbo/5f1c.jsonl",
        ".claude/.credentials.json",
        ".claude/skills/review/SKILL.md",
        ".codex/auth.json",
        ".gemini/antigravity/brain/task.md",
        ".m2/repository/com/ours/client/1.0-SNAPSHOT/client-1.0-SNAPSHOT.jar",
    ] {
        assert!(expected.contains_key(&weeks.home.at(kept)), "{kept}");
    }

    // The list is true without another scan. The game's debug build lost what
    // an earlier compiler had left in it, so it is smaller now.
    let debug = "silakbo: Debug build";
    let left = sizes(&weeks.state.findings().unwrap().results);
    assert!(left[debug].1 < sizes(&results)[debug].1);

    // Changed their mind. Everything is where it was, to the byte.
    put_back(&weeks.state, &done.held);
    assert_eq!(differences(&before, &weeks.everything()), [""; 0]);
    let back = weeks.state.findings().unwrap().results;
    assert_eq!(sizes(&back), sizes(&results), "and so is the list");
    assert_eq!(back.totals.recommended.bytes, held);
    // Still good to act on, as if nothing had happened.
    let again = moved(&weeks.state, sweep(None));
    assert!(again.refused.is_empty(), "{:#?}", again.refused);
    assert_eq!(again.held.len(), RECOMMENDED.len());
    let mut left_again = sizes(&weeks.state.findings().unwrap().results);
    assert_eq!(left_again, left);
    // Another scan says the same, except that it does not bring up what there
    // is hardly anything left of.
    left_again.retain(|_, (_, size)| *size >= weeks.options.worth_mentioning);
    assert_eq!(left_again.len(), left.len() - 1);
    assert_eq!(sizes(&weeks.scan()), left_again);
}

#[test]
fn what_was_part_of_a_build_goes_and_comes_back_with_it() {
    let weeks = Weeks::new();
    let results = weeks.scan();
    let before = sizes(&results);
    let of_debug = |sizes: &BTreeMap<String, (Level, u64)>| -> Vec<String> {
        let parts = [
            "silakbo: Debug build",
            "silakbo: Debug output from another Rust version",
            "silakbo: Old incremental debug caches",
        ];
        let listed = parts.iter().filter(|part| sizes.contains_key(**part));
        listed.map(ToString::to_string).collect()
    };
    assert_eq!(of_debug(&before).len(), 3);

    // Somebody picks the whole build. Its old parts are not to be had again.
    let whole = items(&results, Level::Review)
        .into_iter()
        .find(|c| c.path == weeks.home.at("Code/silakbo/target/debug"))
        .unwrap();
    let done = moved(&weeks.state, chosen(std::slice::from_ref(&whole.id)));
    assert_eq!(done.held.len(), 1, "{:#?}", done.refused);
    let now = weeks.state.findings().unwrap().results;
    assert_eq!(of_debug(&sizes(&now)), [""; 0]);
    assert!(now.totals.recommended.bytes < results.totals.recommended.bytes);

    put_back(&weeks.state, &done.held);
    let back = weeks.state.findings().unwrap().results;
    assert_eq!(sizes(&back), before);
}

#[test]
fn a_second_look_brings_up_nothing_a_scan_would_not() {
    let weeks = Weeks::with(6 * 1024 * 1024, |home| {
        home.rust_sources("Code/app", 0, "serde");
        home.target("Code/app/target", 0);
        home.build("Code/app/target/debug", "app", 0);
        home.build("Code/app/target/release", "app", 40);
    });
    // Today's build has an incremental cache too. At this size it is no choice
    // worth putting in front of anybody.
    let before = sizes(&weeks.scan());
    let names = |sizes: &BTreeMap<String, (Level, u64)>| sizes.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&before), ["app: Debug build", "app: Release build"]);

    let done = moved(&weeks.state, sweep(None));
    let left = sizes(&weeks.state.findings().unwrap().results);
    assert_eq!(names(&left), ["app: Debug build"]);
    put_back(&weeks.state, &done.held);
    assert_eq!(sizes(&weeks.state.findings().unwrap().results), before);
}

#[test]
fn putting_something_back_does_not_undo_a_decision_made_since() {
    let weeks = Weeks::new();
    let results = weeks.scan();
    let done = moved(&weeks.state, sweep(None));
    let left = |of: &str| -> Vec<String> {
        let now = weeks.state.findings().unwrap().results;
        let listed = sizes(&now).into_keys();
        listed.filter(|name| name.starts_with(of)).collect()
    };
    assert_eq!(left("silakbo: "), ["silakbo: Debug build"]);
    assert_eq!(left("hula: "), ["hula: Python environment"]);

    // The rest of one build is kept, and another project ignored altogether.
    let of = |project: &str, label: &str| -> String {
        let group = results.groups.iter().find(|g| g.title == project).unwrap();
        let labelled = |c: &&CleanupCandidate| c.details.label.as_deref() == Some(label);
        group.items.iter().find(labelled).unwrap().id.clone()
    };
    weeks.state.keep(&of("silakbo", "Debug build")).unwrap();
    let environment = of("hula", "Python environment");
    weeks
        .state
        .ignore(&environment, IgnoreScope::Origin)
        .unwrap();

    put_back(&weeks.state, &done.held);
    // What was kept covers its old parts too. The release build is no part of it.
    assert_eq!(left("silakbo: "), ["silakbo: Release build"]);
    assert_eq!(left("hula: "), [""; 0]);
}

#[test]
fn what_was_removed_for_good_is_really_gone_and_not_brought_up_again() {
    let weeks = Weeks::new();
    let promised = weeks.scan().totals.recommended.bytes;
    let done = moved(&weeks.state, sweep(None));
    let after = weeks.everything();

    let ids: Vec<String> = done.held.iter().map(|record| record.id.clone()).collect();
    let removed = weeks.state.remove_permanently(&ids, &|_| {}).unwrap();
    assert!(removed.failed.is_empty(), "{:#?}", removed.failed);
    assert_eq!((removed.removed, removed.bytes), (ids.len(), promised));
    assert!(weeks.state.store().held_quarantine().unwrap().is_empty());
    for record in &done.held {
        assert!(!record.stored_path.exists());
    }

    // The projects are as they were left, and there is nothing more to say.
    assert_eq!(differences(&after, &weeks.everything()), [""; 0]);
    let again = weeks.scan();
    assert_eq!(listed(&again, Level::Recommended), [""; 0]);
    assert_eq!(again.totals.recommended.bytes, 0);
}

#[test]
fn an_agent_that_gets_going_again_keeps_its_build() {
    let weeks = Weeks::new();
    weeks.scan();
    // Between looking and clearing, somebody picks the old task up again.
    let build = "Code/silakbo/.claude/worktrees/fix-audio/target/debug";
    weeks
        .home
        .piece(&format!("{build}/deps/libmixer-9f.rlib"), 0);

    let done = moved(&weeks.state, sweep(None));
    assert_eq!(done.held.len(), RECOMMENDED.len() - 1);
    let [left] = done.refused.as_slice() else {
        panic!("{:#?}", done.refused);
    };
    assert_eq!(left.code, "stale", "{left:?}");
    assert!(weeks.home.at(build).join("silakbo").exists());
}

/// A finding is only as good as what is on disk. Whatever an old, damaged or
/// forged one says about itself, it gets nobody to a file that matters.
#[test]
fn no_finding_can_be_turned_against_something_that_matters() {
    let weeks = Weeks::new();
    let results = weeks.scan();
    let before = weeks.everything();
    let precious = [
        "Code/silakbo",
        "Code/silakbo/.git",
        "Code/silakbo/src",
        "Code/silakbo/assets",
        "Code/silakbo/AGENTS.md",
        "Code/silakbo/.claude/worktrees/fix-audio",
        "Code/hula/data",
        "Code/bahay/build",
        "Documents/target",
        "Documents/Projects/Isla/Assets",
        "Pictures/build",
        ".claude",
        ".claude/projects",
        ".claude/skills",
        ".claude/.credentials.json",
        ".codex/sessions",
        ".gemini/antigravity/conversations",
        ".cargo/credentials.toml",
        ".m2/repository/com/ours",
    ];
    for finding in weeks.recommended() {
        for rel in precious {
            let path = weeks.home.at(rel);
            let mut forged = finding.clone();
            forged.fingerprint = scuttle_core::safety::observe(&path).unwrap();
            forged.path = path;
            let refusal = fixtures::at_the_gate(&weeks.state, &forged);
            assert!(refusal.is_err(), "{:?} took {rel}", finding.details.label);
        }
    }
    assert_eq!(differences(&before, &weeks.everything()), [""; 0]);

    // Asking for what is only pointed out, by name and with every caution
    // waved through, gets no further.
    let checkout = items(&results, Level::Protected)[0].id.clone();
    let asked = moved(&weeks.state, chosen(&[checkout]));
    assert!(asked.held.is_empty());
    assert_eq!(asked.refused[0].code, "refused");
    assert_eq!(differences(&before, &weeks.everything()), [""; 0]);
}

#[test]
fn every_project_is_measured_once_and_says_what_it_is() {
    let weeks = Weeks::new();
    weeks.scan();
    let findings = weeks.state.findings().unwrap();
    let projects = &findings.projects;
    let named = |name: &str| {
        projects
            .iter()
            .find(|p| p.project.name == name)
            .unwrap_or_else(|| panic!("{name} is missing"))
    };

    // A checkout inside a project is a project too, and says whose it is.
    let game = named("silakbo");
    let audio = named("fix-audio");
    assert_eq!(audio.project.worktree_of, Some(game.project.path.clone()));
    assert_eq!(audio.project.branch.as_deref(), Some("fix-audio"));
    assert_eq!(game.project.branch.as_deref(), Some("main"));
    assert_eq!(audio.project.agent.as_deref(), Some("Claude Code"));
    assert_eq!(game.project.active, Some(true));
    assert!(
        game.project.stack.iter().any(|kind| kind == "Rust"),
        "{:?}",
        game.project.stack
    );
    // What a compiler made is output, however many crates of others are in it.
    // Only what has to be downloaded again counts as installed packages.
    assert!(game.project.generated > game.project.size / 2);
    assert_eq!(game.project.dependencies, 0);
    assert!(projects.iter().any(|p| p.project.dependencies > 0));
    // Something without anything to clean up is still a project of theirs.
    assert!(projects.iter().any(|p| p.totals.recommended.count == 0));

    // Every figure can be checked against the disk, and nothing in a checkout
    // is counted for the project around it.
    let on_disk = |root: &Path, without: &[PathBuf]| -> u64 {
        walkdir::WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| !without.contains(&e.path().to_path_buf()))
            .map(|e| e.unwrap())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.metadata().unwrap().len())
            .sum()
    };
    let inside: Vec<PathBuf> = projects
        .iter()
        .map(|p| p.project.path.clone())
        .filter(|path| *path != game.project.path && path.starts_with(&game.project.path))
        .collect();
    assert_eq!(inside.len(), 2);
    let expected = on_disk(&game.project.path, &inside);
    // Files take up whole blocks.
    assert!(
        game.project.size.abs_diff(expected) < expected / 5,
        "{} on disk, {} said",
        expected,
        game.project.size
    );
    for view in projects {
        let p = &view.project;
        assert!(p.generated + p.dependencies <= p.size, "{p:#?}");
        assert!(view.totals.potential() <= p.size, "{view:#?}");
    }

    // An agent and a build are at work in one of them, and it says so.
    let market = named("night-market");
    assert!(market.project.busy_with.is_some() || market.project.open_in.is_some());
}

#[test]
fn a_cleanup_is_one_entry_in_the_history_and_goes_back_as_one() {
    use scuttle_core::commands::MoveRequest;
    use scuttle_core::profiles::Profile;
    use scuttle_core::storage::sessions::{Action, Source};

    let weeks = Weeks::new();
    let before = weeks.everything();
    weeks.scan();
    let through = weeks
        .state
        .findings_through(Some(Profile::Recommended))
        .unwrap();
    assert_eq!(listed(&through.results, Level::Recommended), RECOMMENDED);
    assert_eq!(listed(&through.results, Level::Review), [""; 0]);
    let game = |state: &AppState| {
        let findings = state.findings().unwrap();
        let view = findings
            .projects
            .iter()
            .find(|p| p.project.name == "silakbo");
        view.unwrap().project.size
    };
    let size = game(&weeks.state);

    let report = weeks
        .state
        .move_and_wait(MoveRequest::Confident {
            category: None,
            profile: Some(Profile::Developer),
            only: None,
        })
        .unwrap();
    assert!(
        game(&weeks.state) < size,
        "it is smaller without waiting for a scan"
    );
    let store = weeks.state.store();
    let sessions = store.sessions(10).unwrap();
    assert_eq!(sessions.len(), 1);
    let cleanup = &sessions[0];
    assert_eq!(Some(&cleanup.id), report.session_id.as_ref());
    assert_eq!(cleanup.action, Action::Quarantine);
    assert_eq!(cleanup.source, Source::App);
    assert_eq!(cleanup.profile, Some(Profile::Developer));
    assert_eq!(cleanup.items as usize, RECOMMENDED.len());
    assert_eq!(cleanup.restorable, cleanup.items);
    assert_eq!(cleanup.bytes, report.moved_bytes);
    assert!(cleanup.projects.contains(&"silakbo".to_string()));

    let ids = store.held_of_session(&cleanup.id).unwrap();
    assert_eq!(ids.len(), RECOMMENDED.len());
    for back in weeks.state.restore(&ids).unwrap() {
        assert!(back.outcome.is_some(), "{:?}", back.refusal);
    }
    assert_eq!(differences(&before, &weeks.everything()), [""; 0]);
    let sessions = store.sessions(10).unwrap();
    assert_eq!(sessions.len(), 2);
    let kinds: Vec<Action> = sessions.iter().map(|s| s.action).collect();
    assert!(kinds.contains(&Action::Restore));
    assert!(sessions.iter().all(|s| s.restorable == 0));
}

#[test]
fn a_project_that_was_excluded_is_neither_listed_nor_cleaned_up() {
    let weeks = Weeks::new();
    weeks.scan();
    let findings = weeks.state.findings().unwrap();
    let web = findings
        .projects
        .iter()
        .find(|p| p.project.name == "larawan")
        .unwrap();
    weeks.state.exclude_project(&web.project.id).unwrap();

    let gone = |findings: scuttle_core::commands::Findings| {
        !findings
            .projects
            .iter()
            .any(|p| p.project.name == "larawan")
            && !findings.results.groups.iter().any(|g| g.title == "larawan")
    };
    assert!(gone(weeks.state.findings().unwrap()));
    weeks.scan();
    assert!(gone(weeks.state.findings().unwrap()));
}

/// The application is open while somebody types a command, or the other way
/// round. One of them waits.
#[test]
fn two_scuttles_never_change_files_at_the_same_time() {
    use scuttle_core::commands::Operation;
    use scuttle_core::ScuttleError;

    let weeks = Weeks::new();
    weeks.scan();
    let terminal = AppState::new(weeks.state.platform())
        .unwrap()
        .from_a_terminal();
    let busy = weeks.state.begin_operation(Operation::Organize).unwrap();
    let Err(ScuttleError::Busy(why)) = terminal.move_and_wait(sweep(None)) else {
        panic!("the other one is at it");
    };
    assert!(why.contains("another window or terminal"), "{why}");
    drop(busy);

    let version = weeks.state.store().data_version().unwrap();
    let done = terminal.move_and_wait(sweep(None)).unwrap();
    assert!(done.moved_files > 0);
    // And the window can tell that its list is out of date.
    assert_ne!(weeks.state.store().data_version().unwrap(), version);
    let sessions = weeks.state.store().sessions(10).unwrap();
    assert_eq!(
        sessions[0].source,
        scuttle_core::storage::sessions::Source::Cli
    );
}
