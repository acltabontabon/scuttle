//! Representative filesystems, built in a temporary directory.
//!
//! Every tree here is created from scratch inside a `TempDir` and removed when
//! the test ends. Nothing in this suite reads, writes or even walks a real
//! user directory — a test that touched `$HOME` would be exactly the bug this
//! whole project exists to avoid.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use scuttle_core::commands::{AppState, MoveRequest};
use scuttle_core::model::{Category, CleanupCandidate};
use scuttle_core::platform::games::{GameInstall, GameLibrary, LibraryKind};
use scuttle_core::platform::testing::FixedPlatform;
use scuttle_core::platform::PlatformService;
use scuttle_core::quarantine::{contents::Unobserved, transfer::Ctl};
use scuttle_core::safety::assess::CautionKind;
use scuttle_core::safety::{Bidding, ProtectedPaths};
use scuttle_core::scanning::{IgnoreSet, ScanContext, ScanOptions};
use scuttle_core::storage::QuarantineRecord;

pub const MB: u64 = 1024 * 1024;

/// What a move came to, in the terms most tests ask about.
#[derive(Debug)]
pub struct Moved {
    pub held: Vec<QuarantineRecord>,
    pub refused: Vec<Refused>,
}

#[derive(Debug)]
pub struct Refused {
    pub display_name: String,
    pub code: String,
    pub reason: String,
}

/// Ask for a move the way the interface does, and wait for it.
pub fn moved(state: &AppState, request: MoveRequest) -> Moved {
    let report = state.move_and_wait(request).expect("the move ran");
    let mut out = Moved {
        held: Vec::new(),
        refused: Vec::new(),
    };
    for finding in report.findings {
        if let Some(id) = &finding.record_id {
            out.held
                .push(state.store().quarantine_record(id).expect("its record"));
        } else if let Some(refusal) = finding.refusal {
            if refusal.code != "included" {
                out.refused.push(Refused {
                    display_name: finding.display_name,
                    code: refusal.code,
                    reason: refusal.message,
                });
            }
        } else {
            let issue = finding.issues.first();
            out.refused.push(Refused {
                display_name: finding.display_name,
                code: issue.map_or("nothing".into(), |i| i.kind.slug().to_string()),
                reason: format!("{issue:?}"),
            });
        }
    }
    out
}

/// Everything Scuttle suggests, in one pile or all of them.
pub fn sweep(category: Option<Category>) -> MoveRequest {
    MoveRequest::Confident {
        category,
        profile: None,
        only: None,
    }
}

/// A selection somebody made, with every caution accepted.
pub fn chosen(ids: &[String]) -> MoveRequest {
    MoveRequest::Selection {
        ids: ids.to_vec(),
        retry: false,
        acknowledged: CautionKind::ALL.to_vec(),
        profile: None,
    }
}

/// Take a finding straight to the gate, as something that kept an old one
/// around might, whether or not it is still listed.
pub fn at_the_gate(
    state: &AppState,
    candidate: &CleanupCandidate,
) -> scuttle_core::Result<QuarantineRecord> {
    let scope = state.action_scope();
    let ctx = scope.ctx(Bidding::User, &CautionKind::ALL);
    let now = scuttle_core::clock::now_unix();
    let quarantine = state.quarantine()?;
    if candidate.target_kind == scuttle_core::model::TargetKind::Set {
        let done = quarantine.hold_parts(candidate, &ctx, now, &Ctl::none(), &Unobserved)?;
        return Ok(done.record.expect("pieces moved"));
    }
    quarantine.hold(candidate, &ctx, now)
}

/// A fake home directory and the platform that describes it.
pub struct World {
    tmp: tempfile::TempDir,
    pub home: PathBuf,
    pub platform: FixedPlatform,
    pub options: ScanOptions,
    pub ignores: IgnoreSet,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> World {
        let tmp = tempfile::tempdir().expect("temp dir");
        let home = tmp.path().join("home").join("rummager");
        std::fs::create_dir_all(&home).expect("home");
        let platform = FixedPlatform::new(&home);
        World {
            tmp,
            home: home.clone(),
            platform,
            options: ScanOptions {
                roots: vec![home],
                heavy_threshold: 8 * MB,
                duplicate_min_size: 1024,
                ..Default::default()
            },
            ignores: IgnoreSet::default(),
        }
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.home.join(relative)
    }

    pub fn root(&self) -> &Path {
        self.tmp.path()
    }

    /// A file of `size` bytes, last touched `days_old` days ago.
    pub fn file(&self, relative: &str, days_old: i64, size: u64) -> PathBuf {
        self.write(relative, days_old, vec![0u8; size as usize])
    }

    /// A file with exact contents.
    pub fn write(&self, relative: &str, days_old: i64, contents: Vec<u8>) -> PathBuf {
        let path = self.home.join(relative);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, contents).expect("write");
        age(&path, days_old);
        path
    }

    pub fn dir(&self, relative: &str) -> PathBuf {
        let path = self.home.join(relative);
        std::fs::create_dir_all(&path).expect("mkdir");
        path
    }

    pub fn symlink(&self, from: &str, to: &Path) -> PathBuf {
        let link = self.home.join(from);
        std::fs::create_dir_all(link.parent().expect("parent")).expect("mkdir");
        // Unix does not distinguish file and directory symlinks; Windows does.
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, &link).expect("symlink");
        #[cfg(windows)]
        {
            if to.is_dir() {
                std::os::windows::fs::symlink_dir(to, &link).expect("symlink");
            } else {
                std::os::windows::fs::symlink_file(to, &link).expect("symlink");
            }
        }
        link
    }

    /// Build the scan context, with the safety table pointed at the fake home.
    pub fn context(&self) -> ScanContext {
        let platform: Arc<dyn PlatformService> = Arc::new(self.platform.clone());
        let mut ctx = ScanContext::new(
            self.options.clone(),
            platform,
            self.ignores.clone(),
            Arc::new(std::sync::atomic::AtomicBool::new(false)),
        );
        let mut protected = ProtectedPaths::for_home(&self.home);
        protected.also_protect("Scuttle's own files", self.home.join(".scuttle"));
        ctx.protected = Arc::new(protected);
        ctx
    }
}

/// Long enough for the next change to carry a later date: some systems move
/// their clock for files only every 16 milliseconds.
pub fn a_moment() {
    std::thread::sleep(std::time::Duration::from_millis(40));
}

/// Backdate a file so age-based evidence has something to work with.
pub fn age(path: &Path, days: i64) {
    let when = std::time::SystemTime::now()
        - std::time::Duration::from_secs((days.max(0) * 86_400) as u64);
    let times = std::fs::FileTimes::new()
        .set_accessed(when)
        .set_modified(when);
    let file = std::fs::File::options()
        .write(true)
        .open(path)
        .expect("open");
    file.set_times(times).expect("set times");
}

// ---------------------------------------------------------------------------
// The trees
// ---------------------------------------------------------------------------

/// A machine with nothing wrong with it. The most important fixture: a scan of
/// this must come back quiet.
pub fn healthy_system() -> World {
    let world = World::new();
    world.file("Documents/notes.md", 3, 4096);
    world.file("Documents/thesis.docx", 1, 2 * MB);
    world.file("Desktop/todo.txt", 0, 200);
    world.file("Downloads/receipt.pdf", 12, 300 * 1024);
    world.dir("Library/Application Support");
    world.file(
        "Library/Application Support/com.example.editor/Cache/a.cache",
        2,
        512 * 1024,
    );
    world
}

/// A game that was uninstalled, with a shader cache left behind — and, next to
/// it, one that still has save data in it.
pub fn abandoned_game() -> World {
    abandoned_game_in("Steam")
}

/// The same with Steam installed in this folder.
pub fn abandoned_game_in(steam: &str) -> World {
    let mut world = World::new();
    let games = format!("{steam}/steamapps/common");
    let common = world.path(&games);
    std::fs::create_dir_all(&common).expect("mkdir");

    world.file(&format!("{games}/Hades/game.pak"), 20, 30 * MB);

    // A real shader cache is hundreds of small blobs, not one big file; the
    // "is this generated content" rule counts files, so the fixture has to be
    // shaped like the thing it stands in for.
    for n in 0..8 {
        world.file(
            &format!("{games}/Cyberpunk 2077/shadercache/{n}.bin"),
            300,
            5 * MB,
        );
    }
    world.file(&format!("{games}/Cyberpunk 2077/logs/run.log"), 300, MB);

    for n in 0..6 {
        world.file(&format!("{games}/Old RPG/shadercache/{n}.bin"), 400, 5 * MB);
    }
    world.file(&format!("{games}/Old RPG/saves/slot1.sav"), 400, 64 * 1024);

    // A live machine always has *some* process list. An empty one means
    // "could not tell", which detectors must handle differently.
    world.platform = world.platform.clone().with_process("finder");
    world.platform = world.platform.clone().with_library(GameLibrary {
        kind: LibraryKind::Steam,
        root: world.path(steam),
        install_roots: vec![common],
        installed: vec![GameInstall {
            name: "Hades".into(),
            id: "1145360".into(),
            install_dir: Some(world.path(&format!("{games}/Hades"))),
            unfinished: false,
        }],
        gaps: vec![],
    });
    world
}

/// Two applications that are gone. One left caches; the other left somebody's
/// saved progress among them.
pub fn removed_applications() -> World {
    let mut world = World::new();
    let data = "Library/Application Support";
    for n in 0..8 {
        world.file(
            &format!("{data}/com.oldstudio.viewer/shadercache/{n}.bin"),
            300,
            5 * MB,
        );
    }
    world.file(
        &format!("{data}/com.oldstudio.viewer/logs/run.log"),
        300,
        MB,
    );
    for n in 0..6 {
        world.file(
            &format!("{data}/com.oldstudio.rpg/shadercache/{n}.bin"),
            400,
            5 * MB,
        );
    }
    world.file(
        &format!("{data}/com.oldstudio.rpg/saves/slot1.sav"),
        400,
        64 * 1024,
    );
    // Without any application at all, Scuttle would rightly doubt the list.
    world.platform = world
        .platform
        .clone()
        .with_app("Calculator", Some("org.example.calculator"))
        .with_process("finder");
    world
}

/// Downloads full of installers, including five copies of the same one.
pub fn old_installers() -> World {
    let mut world = World::new();
    world.file("Downloads/Google Chrome.dmg", 200, 12 * MB);
    for n in 1..=4 {
        world.file(
            &format!("Downloads/Chrome ({n}).dmg"),
            250 + n as i64 * 10,
            12 * MB,
        );
    }
    world.file("Downloads/ObscureTool.dmg", 40, 9 * MB);
    world.file("Downloads/notes.txt", 5, 1024);
    world.platform = world
        .platform
        .clone()
        .with_app("Google Chrome", Some("com.google.Chrome"));
    world
}

/// Byte-identical files scattered around, plus same-size decoys.
pub fn duplicate_files() -> World {
    let world = World::new();
    let payload: Vec<u8> = (0..(200 * 1024)).map(|i| (i % 251) as u8).collect();
    let mut decoy = payload.clone();
    // Differs only in the middle, where a head/tail probe cannot see it.
    decoy[100 * 1024] ^= 0xff;

    world.write("Downloads/report.pdf", 200, payload.clone());
    world.write("Downloads/archive/report.pdf", 400, payload.clone());
    world.write("Work/report-final.pdf", 30, payload);
    world.write("Downloads/decoy.pdf", 200, decoy);
    world
}

/// Places that must never appear in results, however tempting they look.
pub fn dangerous_paths() -> World {
    let world = World::new();
    world.file(".ssh/id_ed25519", 900, 4096);
    world.file(".ssh/known_hosts", 900, 8192);
    world.file(".gnupg/secring.gpg", 900, 64 * 1024);
    world.file(".aws/credentials", 900, 1024);
    world.file("Downloads/vault.kdbx", 900, 40 * MB);
    world.file("Downloads/server.pem", 900, 4096);
    world.file("Dropbox/taxes/2019.pdf", 900, 20 * MB);
    world.file("code/project/.git/objects/ab/cdef", 900, 30 * MB);
    world.file("Library/Keychains/login.keychain-db", 900, 10 * MB);
    world
}

/// A real project with a stale build directory, and a photographer's folder
/// that merely happens to be called `build`.
pub fn developer_project() -> World {
    let mut world = World::new();
    // Any computer runs something; an empty list means nobody could tell.
    world.platform = world.platform.clone().with_process("finder");
    let text = |path: &str, contents: &str| world.write(path, 400, contents.into());
    text(
        "code/thing/Cargo.toml",
        "[package]\nname = \"thing\"\nversion = \"0.1.0\"\n",
    );
    text("code/thing/src/main.rs", "fn main() {}\n");
    // What Cargo leaves in every target folder, and in every profile.
    text(
        "code/thing/target/CACHEDIR.TAG",
        "Signature: 8a477f597d28d172789f06886806bc55\n\
         # This file is a cache directory tag created by cargo.\n",
    );
    text("code/thing/target/.rustc_info.json", "{}");
    text("code/thing/target/debug/.cargo-lock", "");
    text(
        "code/thing/target/debug/.fingerprint/thing-1a/dep-bin-thing",
        "x",
    );
    world.file(
        "code/thing/target/debug/deps/libserde-2b.rlib",
        400,
        20 * MB,
    );
    world.file(
        "code/thing/target/debug/incremental/thing-3c/s-x/query-cache.bin",
        400,
        20 * MB,
    );
    world.file("code/thing/target/debug/thing", 400, 10 * MB);
    text(
        "code/thing/target/debug/thing.d",
        "target/debug/thing: src/main.rs\n",
    );

    world.write("code/live/package.json", 1, b"{\"name\":\"live\"}".to_vec());
    world.file("code/live/node_modules/dep/index.js", 1, 20 * MB);

    world.file("Photos/build/shoot-001.raw", 400, 20 * MB);
    world
}

/// A symlink that points at an ancestor, and one that points outside the tree.
pub fn symlink_loop() -> World {
    let world = World::new();
    world.file("deep/a/b/c/real.txt", 10, 1024);
    world.symlink("deep/a/b/c/back", &world.home);

    let outside = world.root().join("elsewhere");
    std::fs::create_dir_all(&outside).expect("mkdir");
    std::fs::write(outside.join("secret.txt"), "not yours").expect("write");
    world.symlink("deep/escape", &outside);
    world
}
