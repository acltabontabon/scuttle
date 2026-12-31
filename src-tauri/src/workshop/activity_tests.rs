//! Who counts as being at work in a project, and who merely lives there.
//!
//! Both mistakes cost something. Taking a server that an agent talks to for a
//! build keeps a project from ever being cleaned while the agent is open;
//! taking a running web server for an editor's helper pulls files from under
//! it. The table below holds real command lines, as macOS and Windows report
//! them.

use std::path::Path;

use super::tests::*;
use crate::evidence::EvidenceKind;
use crate::model::CleanupCandidate;
use crate::platform::Process;
use crate::safety::Bidding;

#[derive(Debug, PartialEq)]
enum Seen {
    Idle,
    By(String),
    Unknown,
}

fn by(who: &str) -> Seen {
    Seen::By(who.to_string())
}

fn seen(c: &CleanupCandidate) -> Seen {
    c.evidence
        .iter()
        .find_map(|e| match &e.kind {
            EvidenceKind::InUse { by } => Some(Seen::By(by.clone())),
            EvidenceKind::ActivityUnknown => Some(Seen::Unknown),
            _ => None,
        })
        .unwrap_or(Seen::Idle)
}

impl World {
    /// What a scan says about `label` while `process` is running.
    fn while_running(&mut self, process: Process, label: &str) -> Seen {
        self.h.processes = vec![Process::named("finder"), process];
        let found = self.scan();
        let c = get(&found, label);
        let seen = seen(c);
        // And the gate comes to the same answer by itself.
        let gate = self.gate_as(c, Bidding::User, self.h.processes.clone());
        assert_eq!(
            gate.is_err_and(|e| e.code() == "in_use"),
            matches!(seen, Seen::By(_)),
            "{:?}",
            self.h.processes
        );
        seen
    }

    fn mentions(&self, rels: &[&str]) -> Vec<std::path::PathBuf> {
        rels.iter().map(|rel| self.at(rel)).collect()
    }

    fn shop(&self) {
        self.file(
            "Code/shop/package.json",
            40,
            r#"{"dependencies":{"next":"16"}}"#,
        );
        self.file("Code/shop/server.js", 40, "");
        self.file("Code/shop/.next/BUILD_ID", 40, "x");
        self.piece("Code/shop/.next/server/app.js", 40);
    }
}

const WEB: &str = "Next.js build";

#[test]
fn what_an_agent_keeps_running_in_a_project_is_not_work_on_it() {
    let mut w = World::new();
    w.shop();
    let shop = w.at("Code/shop");
    let node = |w: &World, script: &str| Process {
        mentions: w.mentions(&[script]),
        script: Some(w.at(script)),
        ..process("node", &shop)
    };
    let fetched = ".npm/_npx/6e56/node_modules";
    for process in [
        // `npx @playwright/mcp`: npm, waiting, and what it started.
        Process {
            title: Some("npm exec".into()),
            ..process("node", &shop)
        },
        node(&w, &format!("{fetched}/.bin/playwright-mcp")),
        node(&w, &format!("{fetched}/@playwright/mcp/cli.js")),
        node(
            &w,
            &format!("{fetched}/@modelcontextprotocol/server-memory/dist/index.js"),
        ),
        // Kept with the agent or the editor that started it.
        node(&w, ".claude/plugins/cache/notes/1.0/start.mjs"),
        node(
            &w,
            ".vscode/extensions/dbaeumer.eslint-3/server/out/eslintServer.js",
        ),
        // The agent itself, installed through npm.
        node(&w, ".nvm/versions/node/v26/bin/codex"),
        Process {
            title: Some("claude".into()),
            ..process("node", &shop)
        },
        // A language server out of the project's own packages.
        node(&w, "Code/shop/node_modules/typescript/lib/tsserver.js"),
    ] {
        let shown = format!("{process:?}");
        assert_eq!(w.while_running(process, WEB), Seen::Idle, "{shown}");
    }
}

#[test]
fn whoever_does_work_in_a_project_is_noticed_whatever_they_are_called() {
    let mut w = World::new();
    w.shop();
    let shop = w.at("Code/shop");
    let titled = |title: &str| Process {
        title: Some(title.into()),
        ..process("node", &shop)
    };
    let bootloader = ".vscode/extensions/ms-vscode.js-debug/bootloader.js";
    for (process, who) in [
        // `node server.js`, and the same started by a debugger.
        (process("node", &shop), "node"),
        (
            Process {
                mentions: w.mentions(&[bootloader]),
                ..process("node", &shop)
            },
            "node",
        ),
        (
            Process {
                mentions: w.mentions(&[bootloader, "Code/shop/server.js"]),
                script: Some(w.at(bootloader)),
                ..process("node", &shop)
            },
            "node",
        ),
        (titled("next-server"), "next-server"),
        (titled("npm run"), "npm run"),
        (titled("npm i"), "npm i"),
        (
            Process {
                mentions: w.mentions(&["Code/shop/node_modules/.bin/vite"]),
                ..process("node", Path::new("/"))
            },
            "vite",
        ),
        // Not a tool anybody knows, but it runs from the build.
        (
            Process {
                exe: Some(w.at("Code/shop/.next/server/app")),
                ..process("app", Path::new("/"))
            },
            "app",
        ),
    ] {
        let shown = format!("{process:?}");
        assert_eq!(w.while_running(process, WEB), by(who), "{shown}");
    }
}

#[test]
fn an_interpreter_with_a_version_in_its_name_is_still_that_interpreter() {
    let mut w = World::new();
    w.file("Code/api/pyproject.toml", 40, "[project]\nname = \"api\"\n");
    w.file("Code/api/manage.py", 40, "");
    w.file(
        "Code/api/.mypy_cache/CACHEDIR.TAG",
        40,
        "Signature: 8a477f597d28d172789f06886806bc55",
    );
    w.piece("Code/api/.mypy_cache/3.12/api.data.json", 40);
    let label = label(&w.scan()[0]).to_string();
    let api = w.at("Code/api");
    // Homebrew's Python lives in an application bundle of its own.
    let server = Process {
        exe: Some(
            "/opt/homebrew/Cellar/python@3.12/3.12.12/Frameworks/Python.framework/Versions/3.12\
             /Resources/Python.app/Contents/MacOS/Python"
                .into(),
        ),
        ..process("python", &api)
    };
    assert_eq!(w.while_running(server, &label), by("python"));
    let server = process("python3.12", &api);
    assert_eq!(w.while_running(server, &label), by("python3.12"));
    let tests = Process {
        mentions: w.mentions(&["Code/api/.venv/bin/pytest"]),
        ..process("python3.12", &api)
    };
    assert_eq!(w.while_running(tests, &label), by("pytest"));

    // `uvx mcp-server-git`, and what it started.
    for process in [
        Process {
            title: Some("uv tool".into()),
            ..process("uv", &api)
        },
        Process {
            mentions: w.mentions(&[".cache/uv/archive-v0/x/bin/mcp-server-git"]),
            ..process("python3.12", &api)
        },
    ] {
        assert_eq!(w.while_running(process, &label), Seen::Idle);
    }
}

/// Programs started from the Dock, and servers started by those, sit in `/`.
#[test]
fn a_command_line_tool_works_where_it_was_started_and_an_editor_need_not() {
    let mut w = World::new();
    w.shop();
    let root = Path::new("/");
    assert_eq!(w.while_running(process("node", root), WEB), Seen::Idle);
    assert_eq!(
        w.while_running(Process::named("node"), WEB),
        Seen::Unknown,
        "the system would not say where it is"
    );

    w.file(
        "Code/castle/ProjectSettings/ProjectVersion.txt",
        90,
        "m_EditorVersion: 6000.0.1f1\n",
    );
    w.file("Code/castle/Packages/manifest.json", 90, "{}");
    w.file("Code/castle/Assets/castle.unity", 90, "scene");
    w.piece("Code/castle/Library/ArtifactDB", 90);
    w.piece("Code/castle/Library/ShaderCache/shader/x.bin", 90);
    let label = "Unity build and shader caches";
    assert_eq!(
        w.while_running(process("unity", root), label),
        Seen::Unknown
    );
    let open = |w: &World, rel: &str| Process {
        mentions: w.mentions(&[rel]),
        ..process("unity", root)
    };
    let other = open(&w, "Code/other");
    assert_eq!(w.while_running(other, label), Seen::Idle);
    let this = open(&w, "Code/castle");
    assert_eq!(w.while_running(this, label), by("unity"));
    // The launcher stays in the menu bar all day.
    assert_eq!(
        w.while_running(process("unity hub", root), label),
        Seen::Idle
    );
}

#[test]
fn a_package_cache_is_free_once_the_fetching_is_over() {
    let mut w = World::new();
    super::places_tests::npm(&w, 2);
    let node = |title: &str, waiting: bool| Process {
        title: Some(title.into()),
        waiting,
        ..process("node", Path::new("/"))
    };
    for (process, busy) in [
        (node("npm exec", true), false),
        (node("npm exec", false), true),
        (node("npm run", false), false),
        // What people type is what npm calls itself.
        (node("npm i", false), true),
        (node("npm add", false), true),
        (node("npm ci", false), true),
        (node("yarn dev", false), false),
        (node("yarn add", false), true),
        (process("node", Path::new("/")), false),
    ] {
        w.h.processes = vec![process];
        let found = w.places();
        let cache = get(&found, "Downloaded packages");
        let title = &w.h.processes[0].title;
        assert_eq!(matches!(seen(cache), Seen::By(_)), busy, "{title:?}");
        let gate = w.gate_as(cache, Bidding::User, w.h.processes.clone());
        assert_eq!(gate.is_err(), busy, "{title:?}");
    }
}

#[test]
fn of_independent_things_only_the_ones_in_use_stay() {
    let mut w = World::new();
    let npm = super::places_tests::npm(&w, 2);
    for program in ["1a2b", "3c4d"] {
        w.file(&format!("{npm}/_npx/{program}/package.json"), 90, "{}");
        w.piece(
            &format!("{npm}/_npx/{program}/node_modules/tool/cli.js"),
            90,
        );
    }
    let label = "Programs installed by npx";
    let runs = |w: &World, program: &str| Process {
        mentions: w.mentions(&[&format!("{npm}/_npx/{program}/node_modules/tool/cli.js")]),
        ..process("node", Path::new("/"))
    };
    let both = get(&w.places(), label).clone();
    assert_eq!(parts(&both), ["1a2b", "3c4d"]);

    // One is a server some agent has had open since spring.
    w.h.processes = vec![runs(&w, "1a2b")];
    let found = w.places();
    let other = get(&found, label);
    assert_eq!(parts(other), ["3c4d"]);
    assert_eq!(seen(other), Seen::Idle);
    assert!(says(other, |k| matches!(
        k,
        EvidenceKind::LeftAlone { what } if what.contains("1a2b (tool is using it)")
    )));
    w.gate_as(other, Bidding::User, w.h.processes.clone())
        .unwrap();

    // Started after the scan, it is what the refusal is about.
    let refusal = w
        .gate_as(&both, Bidding::User, w.h.processes.clone())
        .unwrap_err();
    assert_eq!(refusal.code(), "in_use");
    assert!(refusal.to_string().contains("tool is using this"));
}
