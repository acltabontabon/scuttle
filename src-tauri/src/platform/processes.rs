//! What is running, and which folder it is working in.
//!
//! "A `cargo` exists somewhere" is a poor reason to leave a project alone, and
//! a worse one to touch it. What matters is whether something is at work in
//! *this* folder, so each process is remembered with the places it can be tied
//! to: where its program lives, where it was started and any path it was
//! given.
//!
//! All of it stays in memory for the length of a scan or a move. Arguments are
//! reduced to the paths among them the moment they are read, because command
//! lines are where people put passwords.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::safety::paths;

/// Programs that run other people's programs.
const HOSTS: [&str; 10] = [
    "node", "nodejs", "bun", "deno", "python", "ruby", "java", "dotnet", "php", "perl",
];

/// One running program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Process {
    /// Lowercased, without `.exe`.
    pub name: String,
    pub exe: Option<PathBuf>,
    /// Where it was started. The root of the drive is an answer too; `None`
    /// means the system would not say.
    pub cwd: Option<PathBuf>,
    /// Absolute paths among its arguments.
    pub mentions: Vec<PathBuf>,
    /// The script an interpreter was started with, if that is one of them.
    pub script: Option<PathBuf>,
    /// What it calls itself or was told to do, in a word or two and only where
    /// its name leaves that open: `npm run`, `next-server`, `uv tool`.
    pub title: Option<String>,
    /// It has started a program out of a package folder. For `npm exec` that
    /// means the fetching is over and all it does is wait.
    pub waiting: bool,
}

impl Process {
    /// A process known only by its name.
    pub fn named(name: &str) -> Process {
        Process {
            name: tidy(name),
            ..Default::default()
        }
    }

    /// Everywhere this process can be tied to.
    pub fn places(&self) -> impl Iterator<Item = &Path> {
        self.exe
            .iter()
            .chain(&self.cwd)
            .chain(&self.mentions)
            .map(PathBuf::as_path)
    }

    /// Its name without a version: Homebrew and uv run `python3.12`.
    pub fn plain_name(&self) -> &str {
        plain(&self.name)
    }

    /// The program a person would recognise: for `node vite.js` that is
    /// `vite`, not `node`.
    pub fn program(&self) -> String {
        if let Some(title) = &self.title {
            return title.clone();
        }
        let host = self.plain_name();
        HOSTS
            .contains(&host)
            .then(|| self.mentions.iter().find_map(|path| script(host, path)))
            .flatten()
            .unwrap_or_else(|| self.name.clone())
    }
}

/// The name of the tool a script or library belongs to, if its place says.
fn script(host: &str, path: &Path) -> Option<String> {
    let parts = paths::folded_components(path);
    let file = parts.last()?;
    let stem = file
        .rsplit_once('.')
        .map_or(file.as_str(), |(stem, _)| stem);
    match host {
        "java" => {
            return [
                ("gradle-", "gradle"),
                ("kotlin-compiler", "kotlinc"),
                ("kotlin-daemon", "kotlinc"),
                ("plexus-classworlds", "mvn"),
                ("maven-wrapper", "mvn"),
                ("org.eclipse.equinox.launcher", "jdtls"),
            ]
            .iter()
            .find(|(jar, _)| file.starts_with(jar))
            .map(|(_, tool)| tool.to_string());
        }
        "dotnet" => return file.ends_with(".dll").then(|| stem.to_string()),
        _ => {}
    }
    // `node_modules/vite/bin/vite.js` and `node_modules/.bin/vite` are both vite.
    if let Some(at) = parts.iter().rposition(|p| p == "node_modules") {
        let mut rest = parts[at + 1..].iter().filter(|p| *p != ".bin");
        let first = rest.next()?;
        return Some(match first.as_str() {
            scope if scope.starts_with('@') => rest.next()?.clone(),
            // The compiler and the editor's helper come in one package.
            "typescript" => stem.to_string(),
            name => name.trim_end_matches(".cmd").to_string(),
        });
    }
    // `/opt/homebrew/bin/codex`, `.venv/bin/pytest`.
    let folder = parts.len().checked_sub(2).map(|n| parts[n].as_str());
    matches!(folder, Some("bin" | "scripts")).then(|| stem.to_string())
}

fn plain(name: &str) -> &str {
    let plain = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    if plain.is_empty() {
        name
    } else {
        plain
    }
}

impl From<&str> for Process {
    fn from(name: &str) -> Process {
        Process::named(name)
    }
}

/// Everything running at one moment. Empty means the list could not be read,
/// which is never the same as nothing running.
#[derive(Debug, Clone, Default)]
pub struct Processes(Vec<Process>);

impl Processes {
    pub fn new(list: Vec<Process>) -> Processes {
        Processes(list)
    }

    /// Could the list be read at all?
    pub fn known(&self) -> bool {
        !self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Process> {
        self.0.iter()
    }

    /// Is something by this name running? `None` means "could not tell".
    pub fn running(&self, name: &str) -> Option<bool> {
        if !self.known() {
            return None;
        }
        let needle = name.to_lowercase();
        Some(self.0.iter().any(|p| p.name.contains(&needle)))
    }
}

/// Read the list. Whatever the system will not say about somebody else's
/// process is simply absent.
pub fn list() -> Processes {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let Ok(mut system) = System::new() else {
        return Processes::default();
    };
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cwd(UpdateKind::Always)
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always)
            .without_tasks(),
    );
    let running = system.processes();
    let mut waiting = HashSet::new();
    for process in running.values() {
        if !runs_a_package(process.exe(), process.cwd(), process.cmd()) {
            continue;
        }
        // Often with a shell in between.
        let mut above = process.parent();
        for _ in 0..3 {
            let Some(pid) = above else { break };
            waiting.insert(pid);
            above = running.get(&pid).and_then(|p| p.parent());
        }
    }
    let own = std::process::id();
    Processes(
        running
            .iter()
            .filter(|(pid, _)| pid.as_u32() != own)
            .map(|(pid, process)| {
                let exe = process.exe().filter(|p| p.is_absolute());
                let cmd = process.cmd();
                // The kernel keeps a shortened name; the program file has the
                // whole one, unless the file is named after its version.
                let named = |name: &&OsStr| name.to_string_lossy().contains(char::is_alphabetic);
                let name = exe
                    .and_then(Path::file_name)
                    .filter(named)
                    .or_else(|| cmd.first().and_then(|a| Path::new(a).file_name()))
                    .filter(named)
                    .unwrap_or_else(|| process.name());
                let name = tidy(&name.to_string_lossy());
                Process {
                    title: title_of(&name, cmd),
                    script: script_of(&name, cmd),
                    exe: exe.map(Path::to_path_buf),
                    cwd: process
                        .cwd()
                        .filter(|p| p.is_absolute())
                        .map(Path::to_path_buf),
                    mentions: cmd
                        .iter()
                        .skip(1)
                        .flat_map(|arg| paths_in(arg))
                        .take(256)
                        .collect(),
                    waiting: waiting.contains(pid),
                    name,
                }
            })
            .collect(),
    )
}

/// Does it run something out of `node_modules`? The scripts packages have for
/// being installed are at work *inside* there, which is something else.
fn runs_a_package(exe: Option<&Path>, cwd: Option<&Path>, cmd: &[OsString]) -> bool {
    let packaged = |path: &Path| path.components().any(|c| c.as_os_str() == "node_modules");
    !cwd.is_some_and(packaged)
        && (exe.is_some_and(packaged) || cmd.iter().any(|arg| packaged(Path::new(arg))))
}

fn tidy(name: &str) -> String {
    let name = name.trim().to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    // The same two without a console window.
    match name {
        "javaw" => "java",
        "pythonw" => "python",
        name => name,
    }
    .to_string()
}

/// What a program calls itself or was told to do, where its name says too
/// little. One word is kept, two for package managers, and nothing else.
fn title_of(name: &str, cmd: &[OsString]) -> Option<String> {
    let arg = |n: usize| cmd.get(n).and_then(|a| a.to_str());
    let word = |n: usize| {
        arg(n).filter(|a| {
            a.starts_with(|c: char| c.is_ascii_lowercase())
                && a.chars().all(|c| c.is_ascii_lowercase() || c == '-')
        })
    };
    let first = arg(0)?;
    // npm, Next.js and others write over their own command line. What follows
    // is not arguments then, but whatever came next in memory.
    if HOSTS.contains(&plain(name)) {
        let mut words = first.split_whitespace();
        let one = words.next()?.to_lowercase();
        if !one.contains(['/', '\\']) && !HOSTS.contains(&plain(&tidy(&one))) {
            let two = words.next().filter(|_| is_manager(&one));
            return Some(two.map_or(one.clone(), |two| format!("{one} {two}")));
        }
    }
    match plain(name) {
        "uv" | "bun" | "deno" | "ruff" => word(1).map(|w| format!("{name} {w}")),
        "python" => {
            let at = (1..cmd.len()).take_while(|&n| arg(n).is_some_and(|a| a.starts_with('-')));
            let module = at.into_iter().find(|&n| arg(n) == Some("-m"))? + 1;
            Some(arg(module)?.split('.').next()?.to_lowercase())
        }
        "node" | "nodejs" => {
            // Windows keeps the command line as it was.
            let parts = paths::folded_components(Path::new(arg(1)?));
            let tool = parts.last()?.split('.').next()?;
            match tool.strip_suffix("-cli").unwrap_or(tool) {
                "npx" => Some("npm exec".to_string()),
                tool if is_manager(tool) => {
                    Some(word(2).map_or(tool.to_string(), |w| format!("{tool} {w}")))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// The first argument that is not a flag, or a flag's own, is the script.
fn script_of(name: &str, cmd: &[OsString]) -> Option<PathBuf> {
    const TAKE_ONE: [&str; 8] = [
        "-r",
        "--require",
        "--import",
        "--loader",
        "-C",
        "--conditions",
        "-W",
        "-X",
    ];
    if !["node", "nodejs", "bun", "deno", "python", "ruby"].contains(&plain(name)) {
        return None;
    }
    let mut args = cmd.iter().skip(1);
    while let Some(arg) = args.next() {
        let text = arg.to_str()?;
        if !text.starts_with('-') {
            return Some(PathBuf::from(arg)).filter(|path| path.is_absolute());
        }
        if TAKE_ONE.contains(&text) {
            args.next();
        }
    }
    None
}

fn is_manager(tool: &str) -> bool {
    ["npm", "pnpm", "yarn"].contains(&tool)
}

/// The absolute paths an argument is, carries after an `=`, or lists the way a
/// class path does.
fn paths_in(arg: &OsStr) -> Vec<PathBuf> {
    let Some(text) = arg.to_str().filter(|t| !t.contains("://")) else {
        return Vec::new();
    };
    let value = match text.split_once('=') {
        Some((flag, value)) if flag.starts_with('-') => value,
        _ => text,
    };
    std::env::split_paths(value)
        .filter(|path| path.is_absolute() && path.parent().is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(name: &str, cwd: &str) -> Process {
        Process {
            cwd: Some(PathBuf::from(cwd)),
            ..Process::named(name)
        }
    }

    #[test]
    fn a_list_that_could_not_be_read_is_not_an_empty_machine() {
        assert_eq!(Processes::default().running("cargo"), None);
        let some = Processes::new(vec![Process::named("Finder")]);
        assert_eq!(some.running("cargo"), Some(false));
        assert_eq!(some.running("finder"), Some(true));
    }

    #[test]
    fn a_process_can_be_tied_to_several_places() {
        let game = Process {
            exe: Some("/work/silakbo/target/debug/game".into()),
            mentions: vec!["/work/saves".into()],
            ..at("game", "/work")
        };
        let places: Vec<_> = game.places().collect();
        assert_eq!(
            places,
            ["/work/silakbo/target/debug/game", "/work", "/work/saves"].map(Path::new)
        );
    }

    #[test]
    fn arguments_keep_their_paths_and_nothing_else() {
        let paths = |arg: &str| paths_in(OsStr::new(arg));
        #[cfg(unix)]
        {
            assert_eq!(paths("--project=/work/app"), [Path::new("/work/app")]);
            assert_eq!(paths("/work/app"), [Path::new("/work/app")]);
            // A class path is one argument with many places in it.
            assert_eq!(
                paths("/lib/a.jar:/work/app/build/classes"),
                ["/lib/a.jar", "/work/app/build/classes"].map(Path::new)
            );
            assert!(paths("--config=/").is_empty());
            // What is left of a command line npm has written over.
            assert!(paths("HOME=/Users/me").is_empty());
        }
        assert!(paths("http://localhost:3000/work").is_empty());
        assert!(paths("--token=hunter2").is_empty());
        assert!(paths("src/main.rs").is_empty());
    }

    #[test]
    fn a_script_is_known_by_the_tool_it_belongs_to() {
        let run = |host: &str, path: &str| {
            Process {
                mentions: vec![path.into()],
                ..Process::named(host)
            }
            .program()
        };
        for (host, path, program) in [
            ("node", "/w/app/node_modules/.bin/vite", "vite"),
            ("node", "/w/a/node_modules/next/dist/bin/next", "next"),
            ("node", "/w/a/node_modules/@angular/cli/bin/ng.js", "cli"),
            ("node", "/w/a/node_modules/typescript/bin/tsc", "tsc"),
            (
                "node",
                "/w/a/node_modules/typescript/lib/tsserver.js",
                "tsserver",
            ),
            ("node", "/w/a/server.js", "node"),
            ("node", "/opt/homebrew/bin/codex", "codex"),
            ("python3.12", "/w/a/.venv/bin/pytest", "pytest"),
            ("python3.12", "/w/a/manage.py", "python3.12"),
            (
                "java",
                "/h/.gradle/wrapper/dists/x/lib/gradle-launcher-8.9.jar",
                "gradle",
            ),
            (
                "java",
                "/h/.gradle/caches/modules-2/files-2.1/guava-33.jar",
                "java",
            ),
            (
                "dotnet",
                "/usr/share/dotnet/sdk/9.0.1/MSBuild.dll",
                "msbuild",
            ),
            ("Cargo.exe", "/w/a/node_modules/.bin/vite", "cargo"),
        ] {
            assert_eq!(run(host, path), program, "{host} {path}");
        }
        assert_eq!(Process::named("python3.12").plain_name(), "python");
        assert_eq!(Process::named("clang++").plain_name(), "clang++");
        assert_eq!(Process::named("javaw.exe").name, "java");
    }

    #[test]
    fn what_a_program_was_told_to_do_is_kept_in_a_word_or_two() {
        let title = |name: &str, cmd: &[&str]| {
            title_of(name, &cmd.iter().map(OsString::from).collect::<Vec<_>>())
        };
        for (name, cmd, expected) in [
            // npm writes what was typed over its command line; the environment
            // is what comes after it.
            (
                "node",
                &["npm exec @playwright/mcp@latest", "TOKEN=hunter2"][..],
                Some("npm exec"),
            ),
            ("node", &["npm i left-pad", "HOME=/Users/me"], Some("npm i")),
            ("node", &["next-server (v16.1.0)"], Some("next-server")),
            ("node", &["claude", "USER=me"], Some("claude")),
            ("node", &["node", "server.js"], None),
            ("node", &["/opt/homebrew/bin/node", "/w/a/server.js"], None),
            (
                "node",
                &["node.exe", "/n/npm/bin/npm-cli.js", "ci"],
                Some("npm ci"),
            ),
            (
                "node",
                &["node.exe", "/n/npm/bin/npx-cli.js", "-y", "x"],
                Some("npm exec"),
            ),
            (
                "node",
                &["node", "/n/pnpm/bin/pnpm.cjs", "dlx", "x"],
                Some("pnpm dlx"),
            ),
            (
                "uv",
                &["uv", "tool", "uvx", "mcp-server-git"],
                Some("uv tool"),
            ),
            (
                "ruff",
                &["/w/.venv/bin/ruff", "server"],
                Some("ruff server"),
            ),
            ("bun", &["bun", "Server.ts"], None),
            (
                "python3.12",
                &["python3", "-u", "-m", "pip", "install"],
                Some("pip"),
            ),
            ("python3.12", &["python3", "manage.py", "-m", "x"], None),
            ("cargo", &["cargo", "build"], None),
        ] {
            assert_eq!(title(name, cmd).as_deref(), expected, "{cmd:?}");
        }
    }

    #[test]
    #[cfg(unix)]
    fn the_script_is_told_from_what_is_loaded_before_it() {
        let script = |name: &str, cmd: &[&str]| {
            script_of(name, &cmd.iter().map(OsString::from).collect::<Vec<_>>())
        };
        let helper = "/h/.vscode/extensions/x/bootloader.js";
        assert_eq!(
            script(
                "node",
                &["node", "--no-warnings", "-r", helper, "/w/a/server.js"]
            ),
            Some("/w/a/server.js".into())
        );
        assert_eq!(script("node", &["node", "-r", helper, "server.js"]), None);
        assert_eq!(
            script("python3.12", &["python3", "-u", "/h/.claude/x/server.py"]),
            Some("/h/.claude/x/server.py".into())
        );
        // Java is given libraries, not a script.
        assert_eq!(
            script("java", &["java", "-cp", "/w/a/app.jar", "Main"]),
            None
        );
    }

    #[test]
    fn whoever_started_a_fetched_program_is_done_fetching() {
        let runs = |cwd: &str, cmd: &[&str]| {
            let cmd: Vec<OsString> = cmd.iter().map(OsString::from).collect();
            runs_a_package(None, Some(Path::new(cwd)), &cmd)
        };
        let fetched = "/h/.npm/_npx/6e56/node_modules/.bin/playwright-mcp";
        assert!(runs("/", &["node", fetched]));
        // A package being installed has scripts of its own.
        assert!(!runs(
            "/h/.npm/_npx/6e56/node_modules/sharp",
            &[
                "node",
                "/n/node_modules/npm/node_modules/node-gyp/bin/node-gyp.js"
            ]
        ));
        assert!(!runs("/w/app", &["node", "server.js"]));
    }

    #[test]
    fn this_machine_can_be_read_and_our_own_process_is_left_out() {
        let running = list();
        assert!(running.known());
        assert!(running.iter().all(|p| p.name == p.name.to_lowercase()));
        // The test runner's parent is somewhere in the list with a folder.
        assert!(running.iter().any(|p| p.cwd.is_some() || p.exe.is_some()));
    }
}
