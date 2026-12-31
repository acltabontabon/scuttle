//! The home folder of somebody who has been building several things at once
//! for a couple of months, with a few coding agents helping.
//!
//! One test cleans it up from start to finish. The benchmark in
//! `examples/scan_bench.rs` makes the same home with a great many more files
//! in it. Everything here is made up, and nothing is read from the computer it
//! is made on.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use rayon::prelude::*;

const CARGO_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n\
     # This file is a cache directory tag created by cargo.\n";

pub struct DeveloperHome {
    pub root: PathBuf,
    /// Copied wherever something should take up room. Copies share their
    /// contents on disk where the filesystem can do that.
    piece: PathBuf,
    /// Empty files added to every folder a tool fills.
    filler: usize,
}

impl DeveloperHome {
    /// Everything below `root`, by the name it really has: Git and Cargo write
    /// down where things are.
    ///
    /// `piece` is how large a file has to be to matter, `filler` how many
    /// further files each build folder gets.
    pub fn new(root: PathBuf, piece: usize, filler: usize) -> DeveloperHome {
        fs::create_dir_all(&root).expect("home");
        // Windows can give the temporary folder a short name.
        let root = scuttle_core::safety::paths::resolved(&root).expect("home");
        let blob = root.with_extension("piece");
        fs::write(&blob, vec![7u8; piece]).expect("a file to copy");
        DeveloperHome {
            root,
            piece: blob,
            filler,
        }
    }

    pub fn at(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// A small file, saved this many days ago.
    pub fn text(&self, rel: &str, days: i64, contents: &str) {
        let path = self.at(rel);
        fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
        fs::write(&path, contents).expect("file");
        age(&path, days);
    }

    /// A file that takes up room. No two have the same contents.
    pub fn piece(&self, rel: &str, days: i64) {
        use std::io::Write;
        let path = self.at(rel);
        fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
        fs::copy(&self.piece, &path).expect("copy");
        let mut file = fs::File::options().write(true).open(&path).expect("open");
        file.write_all(rel.as_bytes()).expect("write");
        drop(file);
        age(&path, days);
    }

    /// What a tool adds to a folder every time it runs.
    fn fill(&self, rel: &str, days: i64, ending: &str) {
        let base = self.at(rel);
        (0..self.filler.div_ceil(200))
            .into_par_iter()
            .for_each(|part| {
                let folder = base.join(format!("{part:04x}"));
                fs::create_dir_all(&folder).expect("folder");
                for n in part * 200..self.filler.min((part + 1) * 200) {
                    let path = folder.join(format!("unit-{n:08x}.{ending}"));
                    fs::File::create(&path).expect("file");
                    age(&path, days);
                }
            });
    }

    pub fn git(&self, rel: &str, args: &[&str]) {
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

    /// Commit whatever is not ignored, this many days ago.
    pub fn commit(&self, rel: &str, days: i64) {
        self.git(rel, &["init", "--template=", "-q"]);
        self.git(rel, &["add", "-A"]);
        self.git(rel, &["commit", "-qm", "work"]);
        self.quiet_git(&format!("{rel}/.git"), days);
    }

    /// Git keeps the date it was last used, in its files and in its log.
    fn quiet_git(&self, rel: &str, days: i64) {
        let then = seconds_ago(days);
        for entry in walkdir::WalkDir::new(self.at(rel)) {
            let entry = entry.expect("entry");
            let path = entry.path();
            // Another checkout's record has dates of its own.
            if !entry.file_type().is_file() || path.components().any(|c| c.as_os_str() == "objects")
            {
                continue;
            }
            if path.ends_with("logs/HEAD") {
                let log = fs::read_to_string(path).expect("log");
                fs::write(path, dated(&log, then)).expect("log");
            }
            age(path, days);
        }
    }

    /// Another checkout of `repo` at `rel`, last used this many days ago.
    pub fn worktree(&self, repo: &str, rel: &str, branch: &str, days: i64) {
        let there = self.at(rel);
        let there = there.to_str().expect("a plain path");
        self.git(repo, &["worktree", "add", "-q", "-b", branch, there]);
        for entry in walkdir::WalkDir::new(there) {
            let entry = entry.expect("entry");
            if entry.file_type().is_file() {
                age(entry.path(), days);
            }
        }
        let name = rel.rsplit('/').next().expect("a name");
        self.quiet_git(&format!("{repo}/.git/worktrees/{name}"), days);
    }

    // ---- what tools make ----------------------------------------------------

    pub fn rust_sources(&self, rel: &str, days: i64, dependency: &str) {
        let name = rel.rsplit('/').next().expect("a name");
        self.text(
            &format!("{rel}/Cargo.toml"),
            days,
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n\
                 [dependencies]\n{dependency} = \"1\"\n"
            ),
        );
        self.text(
            &format!("{rel}/Cargo.lock"),
            days,
            &format!("version = 4\n\n[[package]]\nname = \"{dependency}\"\n"),
        );
        self.text(&format!("{rel}/src/main.rs"), days, "fn main() {}\n");
        self.text(&format!("{rel}/.gitignore"), days, "target\n.env\n");
    }

    pub fn target(&self, rel: &str, days: i64) {
        self.text(&format!("{rel}/CACHEDIR.TAG"), days, CARGO_TAG);
        self.text(&format!("{rel}/.rustc_info.json"), days, "{}");
    }

    /// A build as Cargo laid it out up to 1.99.
    pub fn build(&self, rel: &str, program: &str, days: i64) {
        self.text(&format!("{rel}/.cargo-lock"), days, "");
        self.text(&format!("{rel}/.fingerprint/{program}-1a/dep"), days, "x");
        self.piece(&format!("{rel}/deps/lib{program}-1a.rlib"), days);
        self.piece(
            &format!("{rel}/incremental/{program}-3c/s-x/query-cache.bin"),
            days,
        );
        self.piece(&format!("{rel}/{program}"), days);
        self.text(&format!("{rel}/{program}.d"), days, "");
        self.fill(
            &format!("{rel}/incremental/{program}-3c/s-x-objects"),
            days,
            "o",
        );
    }

    /// One crate as Cargo has kept it since 1.100, in a folder of its own.
    pub fn unit(&self, profile: &str, package: &str, hash: &str, rustc: u64, days: i64) {
        let base = format!("{profile}/build/{package}/{hash}");
        self.text(
            &format!("{base}/fingerprint/lib-{package}.json"),
            days,
            &format!("{{\"rustc\":{rustc},\"features\":\"[]\"}}"),
        );
        self.piece(&format!("{base}/out/lib{package}.rlib"), days);
        self.fill(&format!("{base}/out/parts"), days, "o");
    }

    pub fn web_sources(&self, rel: &str, days: i64, manifest: &str) {
        self.text(&format!("{rel}/package.json"), days, manifest);
        self.text(&format!("{rel}/src/index.ts"), days, "export {};\n");
    }

    /// Installed packages and the lockfile that brings them back.
    pub fn packages(&self, rel: &str, days: i64) {
        self.text(
            &format!("{rel}/package-lock.json"),
            days,
            "{\"packages\":{\"node_modules/a\":{\n\
             \"resolved\": \"https://registry.npmjs.org/a/-/a-1.0.0.tgz\"\n}}}",
        );
        // Files keep the dates they were published with.
        self.text(&format!("{rel}/node_modules/a/package.json"), 3000, "{}");
        self.piece(&format!("{rel}/node_modules/a/index.js"), 3000);
        self.fill(&format!("{rel}/node_modules/a/lib"), 3000, "js");
        self.text(
            &format!("{rel}/node_modules/.package-lock.json"),
            days,
            "{}",
        );
    }

    // ---- the whole home -----------------------------------------------------

    /// Weeks of work on several projects.
    pub fn furnish(&self) {
        self.game();
        self.worktrees();
        self.website();
        self.desktop_app();
        self.other_projects();
        self.agents();
        self.caches();
        self.personal();
    }

    /// A Bevy game somebody works on every day.
    fn game(&self) {
        let game = "Code/silakbo";
        self.rust_sources(game, 0, "bevy");
        for (rel, contents) in [
            ("AGENTS.md", "Run the tests before you finish.\n"),
            ("CLAUDE.md", "Ask before changing shaders.\n"),
            ("assets/shaders/water.wgsl", "// written by hand\n"),
        ] {
            self.text(&format!("{game}/{rel}"), 5, contents);
        }
        self.piece(&format!("{game}/assets/models/harbour.glb"), 90);
        self.commit(game, 0);
        self.text(&format!("{game}/.env"), 20, "TOKEN=not-a-real-one\n");
        self.text(&format!("{game}/src/idea.rs"), 0, "// not committed yet\n");

        let debug = format!("{game}/target/debug");
        self.target(&format!("{game}/target"), 0);
        self.text(&format!("{debug}/.cargo-build-lock"), 0, "");
        // Left from before the compiler was updated.
        self.unit(&debug, "bevy", "00000000000000a1", 111, 45);
        self.unit(&debug, "silakbo", "00000000000000a2", 111, 41);
        // In use by every build since, whenever it was made.
        self.unit(&debug, "bevy", "00000000000000b1", 222, 38);
        self.unit(&debug, "silakbo", "00000000000000b2", 222, 0);
        // A crate that has since been folded into another.
        self.piece(
            &format!("{debug}/incremental/silakbo_audio-0a/s-1/work.o"),
            50,
        );
        self.piece(&format!("{debug}/incremental/silakbo-0b/s-2/work.o"), 0);
        self.build(&format!("{game}/target/release"), "silakbo", 60);
    }

    /// Two tasks given to agents: one long finished, one going on right now.
    fn worktrees(&self) {
        let game = "Code/silakbo";
        let done = format!("{game}/.claude/worktrees/fix-audio");
        self.worktree(game, &done, "fix-audio", 40);
        self.text(
            &format!("{done}/src/mixer.rs"),
            40,
            "fn half_an_idea() {}\n",
        );
        self.target(&format!("{done}/target"), 40);
        self.build(&format!("{done}/target/debug"), "silakbo", 40);

        let going_on = format!("{game}/.claude/worktrees/night-market");
        self.worktree(game, &going_on, "night-market", 0);
        self.text(&format!("{going_on}/src/market.rs"), 0, "fn stalls() {}\n");
        self.target(&format!("{going_on}/target"), 0);
        self.build(&format!("{going_on}/target/debug"), "silakbo", 0);
    }

    /// A monorepo in daily use, and a small site nobody has opened for months.
    fn website(&self) {
        let web = "Code/kwento-web";
        self.web_sources(web, 1, "{\"workspaces\":[\"apps/*\"]}");
        self.packages(web, 30);
        let site = format!("{web}/apps/site");
        self.web_sources(&site, 1, "{\"dependencies\":{\"next\":\"16\"}}");
        self.text(&format!("{web}/.gitignore"), 1, "node_modules\n.next\n");
        self.commit(web, 1);
        self.text(&format!("{site}/.next/BUILD_ID"), 40, "abc");
        self.text(&format!("{site}/.next/build-manifest.json"), 40, "{}");
        self.piece(&format!("{site}/.next/server/app.js"), 40);
        self.fill(&format!("{site}/.next/server/chunks"), 40, "js");

        let quiet = "Code/larawan";
        self.web_sources(quiet, 90, "{\"devDependencies\":{\"vite\":\"8\"}}");
        self.packages(quiet, 90);
        self.text(&format!("{quiet}/.gitignore"), 90, "node_modules\ndist\n");
        self.commit(quiet, 90);
        self.text(&format!("{quiet}/dist/index.html"), 90, "<!doctype html>");
        self.piece(&format!("{quiet}/dist/assets/index-B7x9kQ2a.js"), 90);
    }

    /// A Tauri application with releases somebody may still want to hand out.
    fn desktop_app(&self) {
        let app = "Code/talaan";
        self.web_sources(app, 2, "{\"devDependencies\":{\"@tauri-apps/cli\":\"2\"}}");
        let native = format!("{app}/src-tauri");
        self.rust_sources(&native, 2, "tauri");
        self.text(&format!("{native}/tauri.conf.json"), 2, "{}");
        self.commit(app, 2);
        self.target(&format!("{native}/target"), 2);
        self.build(&format!("{native}/target/debug"), "talaan", 2);
        let release = format!("{native}/target/release");
        self.build(&release, "talaan", 50);
        self.piece(
            &format!("{release}/bundle/dmg/Talaan_0.9.0_aarch64.dmg"),
            50,
        );
    }

    fn other_projects(&self) {
        // Python: in use, with what it compiled on the way.
        let model = "Code/hula";
        self.text(
            &format!("{model}/pyproject.toml"),
            2,
            "[project]\nname = \"hula\"\n",
        );
        self.text(&format!("{model}/uv.lock"), 2, "version = 1\n");
        self.text(&format!("{model}/hula/train.py"), 2, "import torch\n");
        self.piece(&format!("{model}/data/labels.sqlite"), 70);
        self.piece(
            &format!("{model}/hula/__pycache__/train.cpython-314.pyc"),
            70,
        );
        self.text(&format!("{model}/.mypy_cache/CACHEDIR.TAG"), 70, "x");
        self.piece(&format!("{model}/.mypy_cache/3.14/x.json"), 70);
        self.text(
            &format!("{model}/.venv/pyvenv.cfg"),
            120,
            "home = /usr/bin\n",
        );
        self.text(&format!("{model}/.venv/bin/python"), 120, "x");
        let packages = format!("{model}/.venv/lib/python3.14/site-packages/torch");
        self.piece(&format!("{packages}/t.so"), 120);
        self.fill(&format!("{packages}/include"), 120, "h");

        // Java: three modules, finished with a while ago.
        let orders = "Code/orders";
        self.text(
            &format!("{orders}/settings.gradle.kts"),
            60,
            "include(\":api\", \":core\", \":app\")\n",
        );
        self.text(&format!("{orders}/.gitignore"), 60, "build\n");
        for module in ["api", "core", "app"] {
            let module = format!("{orders}/{module}");
            self.text(&format!("{module}/build.gradle.kts"), 60, "plugins {}\n");
            self.text(
                &format!("{module}/src/main/java/A.java"),
                60,
                "class A {}\n",
            );
            self.piece(&format!("{module}/build/classes/java/main/A.class"), 60);
            self.text(&format!("{module}/build/tmp/compileJava/x"), 60, "x");
            self.fill(
                &format!("{module}/build/classes/java/main/gen"),
                60,
                "class",
            );
        }
        self.commit(orders, 60);

        // Unity, in the folder Unity suggests.
        let island = "Documents/Projects/Isla";
        self.piece(&format!("{island}/Assets/Models/boat.fbx"), 60);
        self.text(
            &format!("{island}/ProjectSettings/ProjectVersion.txt"),
            60,
            "m_EditorVersion: 6000.3.1f1\n",
        );
        self.piece(&format!("{island}/Library/ArtifactDB"), 60);
        self.piece(&format!("{island}/Library/Artifacts/00/00aa"), 60);
        self.fill(&format!("{island}/Library/Artifacts/01"), 60, "asset");
        self.piece(&format!("{island}/Library/ShaderCache/shader/x.bin"), 60);
        self.piece(&format!("{island}/Temp/__Backupscenes/0.backup"), 60);
    }

    /// What the agents keep for themselves.
    fn agents(&self) {
        for rel in [
            ".claude/projects/-home-Code-silakbo/5f1c.jsonl",
            ".claude/file-history/5f1c/a1b2",
            ".claude/skills/review/SKILL.md",
            ".codex/sessions/2026/10/rollout.jsonl",
            ".gemini/antigravity/brain/task.md",
            ".gemini/antigravity/conversations/c.pb",
        ] {
            self.piece(rel, 60);
        }
        self.text(".claude/.credentials.json", 60, "{}");
        self.text(".claude/settings.json", 60, "{}");
        self.text(".codex/auth.json", 60, "{}");
        self.piece(".claude/debug/5f1c.txt", 60);
        self.piece(".claude/debug/today.txt", 0);
        self.piece(".codex/log/codex-tui.log", 60);
        self.piece(".gemini/antigravity/browser_recordings/a1/0001.jpg", 60);
        // A program written to try something out, in a session's own folder.
        let probe = "tmp/claude-501/-home-Code/9a1b/scratchpad/probe";
        self.rust_sources(probe, 45, "serde");
        self.target(&format!("{probe}/target"), 45);
        self.build(&format!("{probe}/target/debug"), "probe", 45);
    }

    /// Package managers keep these for every project at once.
    fn caches(&self) {
        for n in 0..6 {
            let registry = ".cargo/registry";
            let index = "index.crates.io-1949cf8c6b5b557f";
            self.piece(&format!("{registry}/cache/{index}/a-{n}.crate"), 3);
            self.piece(&format!("{registry}/src/{index}/a-{n}/src/lib.rs"), 90);
        }
        self.fill(
            ".cargo/registry/src/index.crates.io-1949cf8c6b5b557f/a-1/src/gen",
            90,
            "rs",
        );
        self.text(".cargo/credentials.toml", 90, "not-a-real-one");
        let local = ".m2/repository/com/ours/client/1.0-SNAPSHOT";
        self.piece(&format!("{local}/client-1.0-SNAPSHOT.jar"), 60);
        self.text(&format!("{local}/maven-metadata-local.xml"), 60, "<m/>");
    }

    /// Things that are somebody's own, whatever the folder is called.
    fn personal(&self) {
        self.piece("Pictures/build/IMG_0001.raw", 400);
        self.piece("Documents/target/quarterly goals.xlsx", 400);
        self.piece("Documents/bin/tax 2019.pdf", 400);
        self.piece("Code/bahay/build/floor plan.dwg", 400);
        self.web_sources("Code/bahay", 400, "{\"name\":\"bahay\"}");
    }
}

fn seconds_ago(days: i64) -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("a clock")
        .as_secs() as i64
        - days * 86_400
}

/// A Git log with every entry moved to `then`.
fn dated(log: &str, then: i64) -> String {
    let when = then.to_string();
    log.lines()
        .map(|line| {
            let (head, message) = line.split_once('\t').unwrap_or((line, ""));
            let mut words: Vec<&str> = head.split(' ').collect();
            let at = words.len() - 2;
            words[at] = &when;
            format!("{}\t{message}\n", words.join(" "))
        })
        .collect()
}

pub fn age(path: &Path, days: i64) {
    let when = SystemTime::now() - Duration::from_secs(days.max(0) as u64 * 86_400);
    let times = fs::FileTimes::new().set_accessed(when).set_modified(when);
    let file = fs::File::options().write(true).open(path).expect("open");
    file.set_times(times).expect("set times");
}
