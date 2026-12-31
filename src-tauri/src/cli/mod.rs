//! Scuttle at a terminal.
//!
//! The same engine as the window, and nothing of its own: what is recommended,
//! what may move and what stays put is decided where it always is. What this
//! adds is a way to ask, and a way to print the answer.
//!
//! Commands that only read can be run by anybody and anything. The one that
//! moves files shows what it is about to do and waits for a person to agree,
//! at a terminal. There is deliberately no option to skip that, none that
//! widens what may be moved, and none that removes anything for good.

mod args;
mod reports;
mod show;

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use args::{Command, Wrong};

use crate::commands::{AppState, FindingStatus, Findings, MoveRequest, Operation, PlannedStatus};
use crate::model::human_bytes;
use crate::platform::{self, PlatformService};
use crate::profiles::Profile;
use crate::scanning::{self, Phase, Progress, ScanContext, ScanObserver, ScanOptions};
use crate::storage::sessions::SessionSummary;
use crate::{Result, ScuttleError};

/// Passed by the login item, so that starting with the machine does not throw
/// a window at whoever just logged in.
pub const BACKGROUND_FLAG: &str = "--background";

/// What a command ends with. Part of the interface: scripts go by these.
pub mod exit {
    pub const DONE: i32 = 0;
    pub const FAILED: i32 = 1;
    /// Not a command, or not one that can be understood.
    pub const USAGE: i32 = 2;
    /// Another Scuttle is working with files.
    pub const BUSY: i32 = 3;
    /// There is nothing to answer from yet: no scan, or no such thing.
    pub const NOTHING: i32 = 4;
    /// Nobody agreed, or there was nobody to ask.
    pub const NOT_CONFIRMED: i32 = 5;
    /// Some of it was done, and some was not.
    pub const PARTLY: i32 = 6;
}

/// How the application was asked to start.
#[derive(Debug, Clone, Copy, Default)]
pub struct Launch {
    /// Started by the system rather than by a person. A request, not a
    /// guarantee: the window still appears unless background mode is on and
    /// there is a tray icon to get back from.
    pub background: bool,
}

pub enum Start {
    Window(Launch),
    /// A command was given and answered.
    Done(i32),
}

pub fn handle_arguments() -> Start {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match args::parse(&args) {
        Ok(command) => command,
        Err(wrong) => {
            eprintln!("{wrong}\n\nRun `scuttle --help` to see what there is.");
            return Start::Done(exit::USAGE);
        }
    };
    let code = match command {
        Command::Window(launch) => return Start::Window(launch),
        Command::Help => usage(),
        Command::Version => {
            say(format_args!("scuttle {}", env!("CARGO_PKG_VERSION")));
            exit::DONE
        }
        Command::DrawerReport => {
            reports::drawer_report();
            exit::DONE
        }
        Command::OldDryRun { developer } => {
            reports::dry_run(developer);
            exit::DONE
        }
        command => {
            let mut console = Console;
            run(command, platform::current(), &mut console)
        }
    };
    Start::Done(code)
}

pub fn usage() -> i32 {
    say(format_args!("{}", args::HELP.trim_end()));
    exit::DONE
}

/// A closed pipe (`scuttle projects | head`) is not worth a panic.
fn say(what: std::fmt::Arguments<'_>) {
    let _ = writeln!(std::io::stdout().lock(), "{what}");
}

/// Where a command prints and whom it asks.
pub trait Shell: Send {
    /// The answer.
    fn print(&mut self, line: &str);
    /// Everything that is about the answer: what went wrong, what to do next.
    fn note(&mut self, line: &str);
    /// Something short that may be written over. Only where somebody watches.
    fn progress(&mut self, line: &str);
    /// Ask a person. `None` when there is no terminal, and so nobody to ask.
    fn ask(&mut self, question: &str) -> Option<String>;
}

struct Console;

impl Shell for Console {
    fn print(&mut self, line: &str) {
        say(format_args!("{line}"));
    }

    fn note(&mut self, line: &str) {
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    }

    fn progress(&mut self, line: &str) {
        let mut out = std::io::stderr().lock();
        if out.is_terminal() {
            // Written over with spaces: not every console knows more.
            let line: String = line.chars().take(78).collect();
            let _ = write!(out, "\r{line:<78}");
            if line.is_empty() {
                let _ = write!(out, "\r");
            }
            let _ = out.flush();
        }
    }

    fn ask(&mut self, question: &str) -> Option<String> {
        if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
            return None;
        }
        let mut out = std::io::stderr().lock();
        let _ = write!(out, "{question} ");
        let _ = out.flush();
        let mut answer = String::new();
        std::io::stdin().lock().read_line(&mut answer).ok()?;
        Some(answer.trim().to_string())
    }
}

/// Answer one command. Everything but how the application was started.
pub fn run(command: Command, platform: Arc<dyn PlatformService>, shell: &mut dyn Shell) -> i32 {
    match answer(command, platform, shell) {
        Ok(code) => code,
        Err(error) => {
            shell.progress("");
            shell.note(&error.to_string());
            match error {
                ScuttleError::Busy(_) | ScuttleError::ScanBusy => exit::BUSY,
                ScuttleError::NotFound { .. } => exit::NOTHING,
                _ => exit::FAILED,
            }
        }
    }
}

fn answer(
    command: Command,
    platform: Arc<dyn PlatformService>,
    shell: &mut dyn Shell,
) -> Result<i32> {
    match command {
        Command::Scan {
            developer,
            path,
            json,
        } => scan(platform, developer, path, json, shell),
        Command::Projects { json } => {
            let Some(findings) = last_scan(&platform, shell)? else {
                return Ok(exit::NOTHING);
            };
            let mut projects = findings.projects;
            projects.sort_by(|a, b| {
                (b.totals.recommended.bytes, b.project.size)
                    .cmp(&(a.totals.recommended.bytes, a.project.size))
            });
            show::projects(&projects, findings.finished_unix, json, shell);
            Ok(exit::DONE)
        }
        Command::Inspect { project, json } => inspect(&platform, &project, json, shell),
        Command::Clean {
            dry_run,
            developer,
            json,
        } => clean(platform, dry_run, developer, json, shell),
        Command::QuarantineList { json } => {
            // Never used is the same as empty.
            let mut held = match opened(&platform)? {
                Some(state) => state.quarantine()?.listing()?,
                None => Vec::new(),
            };
            held.sort_by_key(|(record, _)| std::cmp::Reverse(record.quarantined_unix));
            show::quarantine(&held, json, shell);
            Ok(exit::DONE)
        }
        Command::Restore { ids } => restore(&platform, &ids, shell),
        Command::History { json } => {
            let sessions = match opened(&platform)? {
                Some(state) => state.store().sessions(100)?,
                None => Vec::new(),
            };
            show::history(&sessions, json, shell);
            Ok(exit::DONE)
        }
        // Answered before it came to this.
        Command::Window(_)
        | Command::Help
        | Command::Version
        | Command::DrawerReport
        | Command::OldDryRun { .. } => Ok(usage()),
    }
}

/// Scuttle as it is on this computer, or nothing where it was never used:
/// asking a question should not be what creates a database.
fn opened(platform: &Arc<dyn PlatformService>) -> Result<Option<AppState>> {
    if !platform.data_dir().join("scuttle.db").is_file() {
        return Ok(None);
    }
    Ok(Some(AppState::new(Arc::clone(platform))?.from_a_terminal()))
}

/// The same, for what only makes sense after a scan.
fn existing(
    platform: &Arc<dyn PlatformService>,
    shell: &mut dyn Shell,
) -> Result<Option<AppState>> {
    let state = opened(platform)?;
    if state.is_none() {
        shell.note("Scuttle has not scanned this computer yet. Run `scuttle scan` first.");
    }
    Ok(state)
}

fn last_scan(
    platform: &Arc<dyn PlatformService>,
    shell: &mut dyn Shell,
) -> Result<Option<Findings>> {
    let Some(state) = existing(platform, shell)? else {
        return Ok(None);
    };
    let findings = state.findings()?;
    if findings.scan_id.is_none() {
        shell.note("Scuttle has not scanned this computer yet. Run `scuttle scan` first.");
        return Ok(None);
    }
    Ok(Some(findings))
}

// ---- scan ---------------------------------------------------------------

/// Tells whoever is waiting how far it has come, a few times a second.
struct Watch<'a> {
    shell: Mutex<(&'a mut dyn Shell, Instant)>,
}

impl ScanObserver for Watch<'_> {
    fn phase(&self, _phase: Phase) {}
    fn progress(&self, now: &Progress) {
        let mut shell = self.shell.lock().unwrap_or_else(|e| e.into_inner());
        if shell.1.elapsed() < Duration::from_millis(150) {
            return;
        }
        shell.1 = Instant::now();
        let line = format!(
            "{} files, {} projects, {} found. {}",
            now.files_seen,
            now.projects_found,
            human_bytes(now.reclaimable_bytes),
            now.current_area
        );
        shell.0.progress(&line);
    }
    fn candidate(&self, _candidate: &crate::model::CleanupCandidate) {}
    fn finished(&self, _summary: &crate::scanning::ScanSummary) {}
}

fn scan(
    platform: Arc<dyn PlatformService>,
    developer: bool,
    path: Option<PathBuf>,
    json: bool,
    shell: &mut dyn Shell,
) -> Result<i32> {
    let (findings, kept) = match path {
        Some(path) => (scan_one_folder(platform, &path, shell)?, false),
        None => {
            let state = AppState::new(platform)?.from_a_terminal();
            state.settle_interrupted()?;
            let settings = state.store().settings()?;
            let options = scanning::roots::resolve(state.platform().as_ref(), &settings);
            if options.all_roots().is_empty() {
                return Err(options.nowhere_to_look());
            }
            let id = state.start_scan(&options)?;
            state.run_scan_with(&id, options, &watch(shell))?;
            let profile = developer.then_some(Profile::Developer);
            (state.findings_through(profile)?, true)
        }
    };
    shell.progress("");
    show::scan(&findings, developer, kept, json, shell);
    Ok(exit::DONE)
}

fn watch(shell: &mut dyn Shell) -> Watch<'_> {
    Watch {
        shell: Mutex::new((shell, Instant::now())),
    }
}

/// One workspace, looked at for projects. Printed and not kept: the last scan
/// of everything stays what the window shows.
fn scan_one_folder(
    platform: Arc<dyn PlatformService>,
    path: &Path,
    shell: &mut dyn Shell,
) -> Result<Findings> {
    let asked = std::path::absolute(path)?;
    let folder = crate::safety::paths::resolved(&asked)
        .filter(|folder| folder.is_dir())
        .ok_or_else(|| ScuttleError::not_found(format!("{}: folder", asked.display())))?;
    let store = crate::storage::Store::open_read_only(&platform.data_dir().join("scuttle.db")).ok();
    let settings = store
        .as_ref()
        .and_then(|store| store.settings().ok())
        .unwrap_or_default();
    let ignores = store
        .as_ref()
        .and_then(|store| store.ignore_set().ok())
        .unwrap_or_default();
    let home = platform.home_dir();
    let mut protected = crate::safety::ProtectedPaths::for_home(home.clone());
    platform::protect_own_files(&mut protected, platform.as_ref());
    scanning::roots::check(&folder, &protected)?;

    let options = ScanOptions {
        include_developer_debris: true,
        developer_roots: vec![folder],
        developer_stale_days: settings.developer_stale_days,
        dependency_cache_locations: settings.dependency_caches.locations.clone(),
        ..Default::default()
    };
    let ctx = ScanContext::new(
        options.clone(),
        platform,
        ignores,
        Arc::new(AtomicBool::new(false)),
    );
    // The others look where applications keep their things, which is nowhere
    // near the folder that was asked about.
    let mut detectors = crate::detectors::default_set(&options);
    detectors.retain(|detector| matches!(detector.id(), "workshop" | "known_places"));
    let outcome = scanning::run("one-folder", &ctx, detectors, &watch(shell));
    let results = crate::results::arrange(outcome.candidates, &home);
    let now = crate::clock::now_unix();
    Ok(Findings {
        scan_id: None,
        finished_unix: Some(now),
        projects: crate::commands::overview::project_views(
            outcome.projects,
            &results,
            &[],
            now,
            &home,
        ),
        results,
        files_seen: outcome.summary.files_seen,
        hiccups: outcome.summary.hiccups,
        incomplete: outcome.summary.incomplete,
        has_rummaged: true,
        kind: crate::storage::ScanKind::Full,
        cancelled: outcome.summary.cancelled,
        duration_ms: outcome.summary.duration_ms,
    })
}

// ---- inspect ------------------------------------------------------------

fn inspect(
    platform: &Arc<dyn PlatformService>,
    asked: &str,
    json: bool,
    shell: &mut dyn Shell,
) -> Result<i32> {
    let Some(findings) = last_scan(platform, shell)? else {
        return Ok(exit::NOTHING);
    };
    let path = std::path::absolute(asked)
        .ok()
        .and_then(|path| crate::safety::paths::resolved(&path));
    let named: Vec<_> = findings
        .projects
        .iter()
        .filter(|view| {
            view.project.id == asked
                || view.project.name == asked
                || Some(&view.project.path) == path.as_ref()
        })
        .collect();
    let view = match named.as_slice() {
        [view] => *view,
        [] => {
            shell.note(&format!(
                "There is no project called {asked} in the last scan. `scuttle projects` lists them."
            ));
            return Ok(exit::NOTHING);
        }
        several => {
            shell.note(&format!(
                "{} projects are called {asked}. Use an id:",
                several.len()
            ));
            for view in several {
                shell.note(&format!(
                    "  {}  {}",
                    view.project.id,
                    view.project.path.display()
                ));
            }
            return Ok(exit::USAGE);
        }
    };
    let processes = platform::processes::list();
    let workers = crate::workshop::at_work(&view.project.path, &processes);
    let items = findings
        .results
        .groups
        .iter()
        .find(|group| Some(&group.id) == view.group_id.as_ref())
        .map(|group| group.items.as_slice())
        .unwrap_or_default();
    show::project(view, items, &workers, processes.known(), json, shell);
    Ok(exit::DONE)
}

// ---- clean --------------------------------------------------------------

fn clean(
    platform: Arc<dyn PlatformService>,
    dry_run: bool,
    developer: bool,
    json: bool,
    shell: &mut dyn Shell,
) -> Result<i32> {
    let Some(state) = existing(&platform, shell)? else {
        return Ok(exit::NOTHING);
    };
    let Some(scan) = state.store().latest_scan()? else {
        shell.note("Scuttle has not scanned this computer yet. Run `scuttle scan` first.");
        return Ok(exit::NOTHING);
    };
    if !dry_run && !state.settle_interrupted()? {
        return Err(ScuttleError::Busy(format!(
            "Scuttle is busy {}. Try again when that finishes.",
            Operation::Elsewhere.doing()
        )));
    }
    let request = |only| MoveRequest::Confident {
        category: None,
        profile: Some(if developer {
            Profile::Developer
        } else {
            Profile::Recommended
        }),
        only,
    };
    let plan = state.preview_move(request(None))?;
    show::plan(&plan, scan.finished_unix, json, shell);
    if dry_run || plan.ready == 0 {
        return Ok(exit::DONE);
    }

    // Asked of a person, every time. Whatever runs this on somebody's behalf
    // has the dry run to go by, and that person to turn to.
    let question = format!(
        "Move {} to quarantine ({})? Type yes to continue:",
        show::items(plan.ready),
        human_bytes(plan.ready_bytes)
    );
    match shell.ask(&question) {
        Some(answer) if answer.eq_ignore_ascii_case("yes") => {}
        Some(_) => {
            shell.note("Nothing was moved.");
            return Ok(exit::NOT_CONFIRMED);
        }
        None => {
            shell.note(
                "Moving files needs somebody at a terminal to agree to it, and there is none. \
                 Nothing was moved. `scuttle clean --dry-run` shows the same list.",
            );
            return Ok(exit::NOT_CONFIRMED);
        }
    }
    let agreed: Vec<String> = plan
        .items
        .iter()
        .filter(|item| item.status != PlannedStatus::Refused)
        .map(|item| item.finding_id.clone())
        .collect();
    let report = state.move_and_wait(request(Some(agreed)))?;
    show::moved(&report, plan.retention_days, shell);
    let all = report
        .findings
        .iter()
        .all(|found| found.status == FindingStatus::Moved || found.failed + found.skipped == 0);
    Ok(match (report.moved_files, all) {
        (_, true) => exit::DONE,
        (0, _) => exit::FAILED,
        _ => exit::PARTLY,
    })
}

// ---- restore ------------------------------------------------------------

fn restore(
    platform: &Arc<dyn PlatformService>,
    asked: &[String],
    shell: &mut dyn Shell,
) -> Result<i32> {
    let Some(state) = existing(platform, shell)? else {
        return Ok(exit::NOTHING);
    };
    state.settle_interrupted()?;
    let held = state.store().held_quarantine()?;
    let sessions: Vec<SessionSummary> = state.store().sessions(usize::MAX)?;
    let mut ids: Vec<String> = Vec::new();
    for id in asked {
        let items: Vec<&str> = held
            .iter()
            .map(|record| record.id.as_str())
            .filter(|known| meant(known, id))
            .collect();
        let cleanups: Vec<&str> = sessions
            .iter()
            .filter(|session| session.restorable > 0)
            .map(|session| session.id.as_str())
            .filter(|known| meant(known, id))
            .collect();
        match (items.as_slice(), cleanups.as_slice()) {
            ([item], []) => ids.push(item.to_string()),
            ([], [cleanup]) => ids.extend(state.store().held_of_session(cleanup)?),
            ([], []) => {
                shell.note(&format!(
                    "Nothing in quarantine has the id {id}. `scuttle quarantine list` and \
                     `scuttle history` show them. Nothing was restored."
                ));
                return Ok(exit::NOTHING);
            }
            _ => {
                shell.note(&format!(
                    "More than one id starts with {id}. Type more of it. Nothing was restored."
                ));
                return Ok(exit::USAGE);
            }
        }
    }
    ids.sort();
    ids.dedup();
    let guard = state.begin_operation(Operation::Restore)?;
    let done = state.restore(&ids)?;
    drop(guard);
    let back = show::restored(&done, &held, shell);
    Ok(if back == done.len() {
        exit::DONE
    } else if back == 0 {
        exit::FAILED
    } else {
        exit::PARTLY
    })
}

/// An id, or enough of the beginning of one.
fn meant(known: &str, asked: &str) -> bool {
    known == asked || (asked.len() >= 4 && known.starts_with(asked))
}

#[cfg(test)]
mod tests;
