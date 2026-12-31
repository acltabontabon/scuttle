//! Is something working here right now?
//!
//! Answered for one piece of one project. A compiler busy in another folder
//! says nothing about this one; a shell sitting in this folder says nothing
//! either. When the system will not say where a relevant program is working,
//! the answer is "unknown", and unknown is never treated as no.

use std::path::{Path, PathBuf};

use super::{git, Look, Unit};
use crate::platform::{Process, Processes, Surroundings};
use crate::quarantine::fsx;
use crate::safety::paths;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Use {
    Idle,
    By(String),
    Unknown,
}

/// Programs that are simply *in* folders. Coding agents are here too: one
/// waiting for its next instruction is not building anything, and when it does
/// build, the build is its own process.
const BYSTANDERS: [&str; 48] = [
    "zsh",
    "bash",
    "fish",
    "sh",
    "dash",
    "ksh",
    "tcsh",
    "nu",
    "pwsh",
    "powershell",
    "cmd",
    "conhost",
    "openconsole",
    "login",
    "tmux",
    "screen",
    "zellij",
    "less",
    "man",
    "finder",
    "explorer",
    "mds",
    "mds_stores",
    "mdworker",
    "mdworker_shared",
    "fseventsd",
    "backupd",
    "spotlight",
    "git",
    "watchman",
    "sshd",
    "ssh-agent",
    "claude",
    "claude-code",
    "codex",
    "gemini",
    "gemini-cli",
    "opencode",
    "opencode-ai",
    "cursor",
    "cursor-agent",
    "aider",
    "goose",
    "amp",
    "copilot",
    "droid",
    "windsurf",
    "antigravity",
];

/// Programs that keep a project open and rebuild what they miss. Language
/// servers are recognised by what they are called.
const RESIDENTS: [&str; 26] = [
    "rust-analyzer",
    "rust-analyzer-proc-macro-srv",
    "clangd",
    "gopls",
    "jdtls",
    "omnisharp",
    "tsserver",
    "pyright",
    "pylsp",
    "eslint_d",
    "prettierd",
    "ruff server",
    "code",
    "code-insiders",
    "zed",
    "zed-editor",
    "idea",
    "studio",
    "rider",
    "pycharm",
    "webstorm",
    "clion",
    "goland",
    "rustrover",
    "phpstorm",
    "devenv",
];

/// These open any project from a menu, so where they were started says nothing
/// about which one it is.
const WITH_A_MENU: [&str; 5] = ["unity", "unrealeditor", "ue4editor", "godot", "xcode"];

/// Started to fetch a program and run it, which is then a process of its own.
const ERRANDS: [&str; 6] = [
    "npm exec", "npm x", "pnpm dlx", "yarn dlx", "uv tool", "bun x",
];

/// Where editors and agents keep what they run for themselves, in a home folder
/// and in the folder for application data.
const THEIRS: [&str; 12] = [
    ".claude",
    ".codex",
    ".gemini",
    ".antigravity",
    ".cursor",
    ".windsurf",
    ".vscode",
    ".vscode-insiders",
    ".vscode-server",
    ".cache/opencode",
    ".config/opencode",
    ".local/share/opencode",
];
const THEIR_DATA: [&str; 5] = ["Claude", "Code", "Cursor", "JetBrains", "Zed"];

/// One running program, and what it can be to a project.
pub(super) struct Running<'a> {
    process: &'a Process,
    program: String,
    /// It has projects open.
    resident: bool,
    /// It sits in folders or keeps them open, and builds nothing itself.
    looks_on: bool,
}

pub(super) fn running(processes: &Processes) -> Vec<Running<'_>> {
    processes
        .iter()
        .map(|process| {
            let program = process.program();
            let resident = is_resident(&program);
            Running {
                process,
                resident,
                looks_on: resident || BYSTANDERS.contains(&program.as_str()),
                program,
            }
        })
        .collect()
}

pub fn usage(unit: &Unit, ground: &Path, look: &Look<'_>) -> Use {
    if unit.locks.iter().any(|lock| held(lock)) {
        return Use::By("A running build".into());
    }
    if !look.processes.known() {
        return Use::Unknown;
    }
    // Of independent pieces only the ones in use are left alone.
    if let Some(who) = holder(unit, look).filter(|_| !unit.independent) {
        return Use::By(who);
    }
    let mut unplaced = false;
    for Running {
        process, program, ..
    } in look
        .running()
        .iter()
        .filter(|r| !r.looks_on && is_builder(r, unit.builders))
    {
        let errand = ERRANDS.contains(&program.as_str());
        if unit.anywhere {
            // `npm run` needs nothing from the cache, and `npm exec` nothing
            // more once its program is running.
            if (errand && process.waiting) || runs_a_script(program) {
                continue;
            }
            return Use::By(program.clone());
        }
        if errand || serves_a_tool(process, program, ground, &look.around) {
            continue;
        }
        if works_in(process, ground) {
            return Use::By(program.clone());
        }
        unplaced |= process.mentions.is_empty()
            && (process.cwd.is_none() || WITH_A_MENU.iter().any(|e| is_called(&process.name, e)));
    }
    if unplaced {
        Use::Unknown
    } else {
        Use::Idle
    }
}

/// Every place in `folder` that a program runs from, was started in or was
/// pointed at, and which one that is. A shell sitting in a folder or an editor
/// that has it open only counts if it runs from there itself.
pub(super) fn held_in<'r>(folder: &Path, look: &'r Look<'_>) -> Vec<(&'r Path, &'r str)> {
    look.running()
        .iter()
        .flat_map(|running| {
            let process = running.process;
            let others = process.cwd.iter().chain(&process.mentions);
            process
                .exe
                .iter()
                .chain(others.filter(|_| !running.looks_on))
                .map(|place| (place.as_path(), running.program.as_str()))
        })
        .filter(|(place, _)| paths::is_within(place, folder))
        .collect()
}

/// Who is holding a piece of this unit.
pub(super) fn holder(unit: &Unit, look: &Look<'_>) -> Option<String> {
    held_in(&unit.base, look)
        .into_iter()
        .find(|(place, _)| {
            let holds = |rel: &String| paths::is_within(place, &unit.base.join(rel));
            unit.parts
                .as_ref()
                .is_none_or(|parts| parts.iter().any(holds))
        })
        .map(|(_, who)| who.to_string())
}

/// An editor or language server that has this project open.
pub fn open_in(ground: &Path, look: &Look<'_>) -> Option<String> {
    look.running()
        .iter()
        .find(|r| r.resident && works_in(r.process, ground))
        .map(|r| r.program.clone())
}

/// Coding agents among the programs that are simply in folders.
const AGENTS: [(&str, &str); 14] = [
    ("claude", "Claude Code"),
    ("claude-code", "Claude Code"),
    ("codex", "Codex"),
    ("gemini", "Gemini CLI"),
    ("gemini-cli", "Gemini CLI"),
    ("opencode", "OpenCode"),
    ("opencode-ai", "OpenCode"),
    ("cursor-agent", "Cursor"),
    ("aider", "Aider"),
    ("goose", "Goose"),
    ("amp", "Amp"),
    ("copilot", "Copilot CLI"),
    ("droid", "Droid"),
    ("antigravity", "Antigravity"),
];

/// Everything running in a project worth telling somebody about: builds and
/// servers, editors that have it open, and coding agents. Shells and what the
/// system runs are not.
pub(super) fn workers(ground: &Path, processes: &Processes) -> Vec<super::Worker> {
    use super::{Worker, WorkerKind};
    let mut found: Vec<Worker> = Vec::new();
    for running in running(processes) {
        let agent = AGENTS
            .iter()
            .find(|(program, _)| *program == running.program)
            .map(|(_, name)| *name);
        let kind = match agent {
            Some(_) => WorkerKind::Agent,
            None if running.resident => WorkerKind::Editor,
            None if running.looks_on => continue,
            None => WorkerKind::Build,
        };
        if !works_in(running.process, ground) {
            continue;
        }
        let worker = Worker {
            name: agent.map_or(running.program, str::to_string),
            kind,
        };
        if !found.contains(&worker) {
            found.push(worker);
        }
    }
    found.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
    found
}

/// Is this process at work in the project itself? Coding agents like to put
/// their checkouts inside the project they came from. Whatever is busy in one
/// of those builds there, with a folder for its output of its own.
fn works_in(process: &Process, ground: &Path) -> bool {
    process
        .places()
        .filter(|place| paths::is_within(place, ground))
        .any(|place| match git::boundary_of(place) {
            git::Boundary::Git(root) => {
                !paths::is_strictly_within(&root, ground) || git::worktree_at(&root).is_none()
            }
            _ => true,
        })
}

fn is_resident(program: &str) -> bool {
    RESIDENTS.contains(&program)
        || RESIDENTS.contains(&program.trim_end_matches("64"))
        || ["language-server", "langserver"]
            .iter()
            .any(|kind| program.contains(kind))
        || words(program).any(|word| word == "lsp")
}

fn is_builder(running: &Running<'_>, builders: &[&str]) -> bool {
    let Running {
        process, program, ..
    } = running;
    // `npm i` is npm. Only what a program says about itself is read that way:
    // Unity Hub is not Unity.
    let first = process
        .title
        .as_deref()
        .and_then(|title| title.split(' ').next());
    builders
        .iter()
        .any(|b| is_called(program, b) || is_called(&process.name, b) || first == Some(b))
}

/// `clang-17` is clang, `python3.12` is Python and `godot_v4.6-stable` is Godot.
fn is_called(program: &str, tool: &str) -> bool {
    program.strip_prefix(tool).is_some_and(|rest| {
        rest.starts_with(['-', '_']) || rest.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    })
}

/// `npm run`, `yarn dev` and the like: a script of the project's own.
fn runs_a_script(program: &str) -> bool {
    match program.split_once(' ') {
        Some(("npm", told)) => [
            "run",
            "run-script",
            "rum",
            "urn",
            "start",
            "stop",
            "restart",
            "test",
            "t",
            "tst",
        ]
        .contains(&told),
        // Yarn knows a script from its own commands without being told.
        Some(("yarn", told)) => ![
            "install",
            "add",
            "remove",
            "up",
            "upgrade",
            "upgrade-interactive",
            "dedupe",
            "global",
            "create",
            "import",
            "cache",
            "workspace",
            "workspaces",
            "dlx",
        ]
        .contains(&told),
        _ => false,
    }
}

/// A server that an agent or an editor asks things is started in the project
/// and stays for the whole session, without building anything. It is known by
/// its name, or by its script being kept with the program it belongs to while
/// nothing but the working folder ties it to the project.
fn serves_a_tool(process: &Process, program: &str, ground: &Path, around: &Surroundings) -> bool {
    let scoped = |path: &PathBuf| {
        path.components()
            .any(|c| c.as_os_str() == "@modelcontextprotocol")
    };
    if words(program).any(|word| word == "mcp") || process.mentions.iter().any(scoped) {
        return true;
    }
    let kept_with_it = process.script.as_ref().is_some_and(|script| {
        let below = |folder: &Path, rels: &[&str]| {
            rels.iter().any(|rel| {
                let address = folder.join(rel);
                paths::is_within(script, &address)
                    || paths::is_within(script, &around.place(address))
            })
        };
        below(&around.home, &THEIRS)
            || below(&around.data, &THEIR_DATA)
            || script.to_string_lossy().contains(".app/Contents/")
    });
    let mut files = process.exe.iter().chain(&process.mentions);
    kept_with_it && !files.any(|path| paths::is_within(path, ground))
}

fn words(name: &str) -> impl Iterator<Item = &str> {
    name.split(|c: char| !c.is_ascii_alphanumeric())
}

/// Does another program hold this lock file? Taking it for an instant is the
/// only way to ask, and it is given straight back.
pub(super) fn held(lock: &Path) -> bool {
    let file = match fsx::open_no_follow(lock) {
        Ok(file) => file,
        // Windows refuses even to open a file somebody holds exclusively.
        Err(e) => return matches!(e.raw_os_error(), Some(32 | 33)) && cfg!(windows),
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(std::fs::TryLockError::WouldBlock) => true,
        Err(std::fs::TryLockError::Error(_)) => false,
    }
}
