//! Projects, drives and history, the way they are shown.
//!
//! Everything here only reads, except [`exclude_project`], which writes down
//! that a project is to be left alone.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::State;

use super::state::{AppState, Operation};
use crate::model::{Cleanup, CleanupCandidate};
use crate::profiles::{Lens, Profile, HOME_DRIVE};
use crate::results::{drive_of, Results, Totals};
use crate::storage::sessions::{Action, Problem, Session, SessionSummary, Source};
use crate::storage::QuarantineRecord;
use crate::workshop::{at_work, Project, Worker};
use crate::{Result, ScuttleError};

/// Sessions shown at once. Older ones are still in the database.
const SESSIONS_SHOWN: usize = 200;

/// Problems written down for one session.
const MOST_PROBLEMS: usize = 40;

/// A project with what can be said about cleaning it up.
#[derive(Debug, Clone, Serialize)]
pub struct ProjectView {
    #[serde(flatten)]
    pub project: Project,
    /// Its findings, among the groups of the same results.
    pub group_id: Option<String>,
    /// The drive it is on, unless that is the one the home folder is on.
    pub drive: Option<String>,
    pub totals: Totals,
    /// What clearing it means for whoever works on it next.
    pub note: Option<String>,
}

/// One drive that belongs to this computer.
#[derive(Debug, Clone, Serialize)]
pub struct DriveView {
    /// What it is called in a profile and in every list.
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub home: bool,
    pub total: u64,
    pub free: u64,
    /// What was found on it.
    pub totals: Totals,
    /// Space quarantine takes up on it. Moved, and not free until removed.
    pub held: u64,
}

/// What is going on in a project at this moment.
#[derive(Debug, Clone, Serialize)]
pub struct ProjectNow {
    /// It is still where it was.
    pub present: bool,
    pub workers: Vec<Worker>,
    /// False when the system would not say what is running.
    pub known: bool,
}

/// The projects of a scan, with what was found in each.
pub(crate) fn project_views(
    projects: Vec<Project>,
    results: &Results,
    records: &[QuarantineRecord],
    scanned_unix: i64,
    home: &Path,
) -> Vec<ProjectView> {
    let mut projects = projects;
    for record in records {
        if record.quarantined_unix < scanned_unix {
            continue;
        }
        // A worktree inside a repository was measured by itself, so what left
        // it was never part of the repository around it.
        let innermost = projects
            .iter_mut()
            .filter(|project| record.original_path.starts_with(&project.path))
            .max_by_key(|project| project.path.components().count());
        if let Some(project) = innermost {
            take_off(project, record);
        }
    }
    projects
        .into_iter()
        .map(|project| {
            let group = results.groups.iter().find(|group| {
                group.origin.as_ref().and_then(|o| o.path.as_ref()) == Some(&project.path)
            });
            ProjectView {
                drive: drive_of(&project.path, home),
                group_id: group.map(|g| g.id.clone()),
                totals: group.map(|g| g.totals).unwrap_or_default(),
                note: group.and_then(|g| g.note.clone()),
                project,
            }
        })
        .collect()
}

/// A project that lost something since it was measured is that much smaller.
fn take_off(project: &mut Project, record: &QuarantineRecord) {
    project.size = project.size.saturating_sub(record.size);
    let share = if record.details.cleanup == Some(Cleanup::Download) {
        &mut project.dependencies
    } else {
        &mut project.generated
    };
    *share = share.saturating_sub(record.size);
}

impl AppState {
    /// What a profile needs to say what it covers.
    pub fn lens(&self, profile: Profile) -> Result<Lens> {
        Ok(Lens {
            profile,
            scope: self.store().settings()?.custom_profile,
            home: self.platform().home_dir(),
        })
    }

    pub fn drives(&self) -> Result<Vec<DriveView>> {
        let store = self.store();
        let platform = self.platform();
        let home = platform.home_dir();
        let findings: Vec<CleanupCandidate> = match store.latest_scan()? {
            Some(scan) => store.candidates_for_scan(&scan.id)?,
            None => Vec::new(),
        };
        let held = store.held_quarantine()?;
        let view = |path: PathBuf, name: Option<String>| {
            let (total, free) = crate::space::volume_usage(&path)?;
            let here = |place: &Path| drive_of(place, &home) == name;
            Some(DriveView {
                id: name.clone().unwrap_or_else(|| HOME_DRIVE.into()),
                home: name.is_none(),
                name: name.clone().unwrap_or_else(|| home_drive_name(&home)),
                total,
                free,
                totals: Totals::of(findings.iter().filter(|c| here(&c.path))),
                held: held
                    .iter()
                    .filter(|record| here(&record.stored_path))
                    .map(|record| record.size)
                    .sum(),
                path,
            })
        };
        let mut drives: Vec<DriveView> = view(home.clone(), None).into_iter().collect();
        for mount in platform.other_drives() {
            let name = drive_of(&mount, &home);
            if name.is_some() {
                drives.extend(view(mount, name));
            }
        }
        Ok(drives)
    }

    /// The project listed under this id in the last scan.
    pub fn project(&self, id: &str) -> Result<Project> {
        let store = self.store();
        let missing = || ScuttleError::not_found("that project");
        let scan = store.latest_scan()?.ok_or_else(missing)?;
        store
            .projects_of_scan(&scan.id)?
            .into_iter()
            .find(|project| project.id == id)
            .ok_or_else(missing)
    }

    /// Ask the system what is running in a project, now rather than when it
    /// was scanned.
    pub fn project_now(&self, id: &str) -> Result<ProjectNow> {
        let project = self.project(id)?;
        let processes = crate::platform::processes::list();
        Ok(ProjectNow {
            present: project.path.is_dir(),
            workers: at_work(&project.path, &processes),
            known: processes.known(),
        })
    }

    /// Leave a whole project alone from now on.
    pub fn exclude_project(&self, id: &str) -> Result<()> {
        let _guard = self.begin_operation(Operation::Decide)?;
        let project = self.project(id)?;
        let store = self.store();
        store.ignore_path(&project.path, super::now_unix())?;
        if let Some(scan) = store.latest_scan()? {
            store.forget_decided(&scan.id)?;
        }
        Ok(())
    }

    /// Something somebody asked for is about to happen.
    pub(crate) fn begin_session(&self, action: Action, profile: Option<Profile>) -> Session {
        let now = super::now_unix();
        Session {
            id: uuid::Uuid::new_v4().to_string(),
            source: self.source(),
            profile,
            action,
            started_unix: now,
            finished_unix: now,
            skipped: 0,
            failed: 0,
            problems: Vec::new(),
        }
    }

    /// Write down how it went. Files are where they are by now, so a history
    /// that cannot be written is no reason to say that something failed.
    pub(crate) fn end_session(&self, mut session: Session, mut problems: Vec<Problem>) {
        problems.truncate(MOST_PROBLEMS);
        session.problems = problems;
        session.finished_unix = super::now_unix();
        if let Err(error) = self.store().save_session(&session) {
            tracing::warn!(%error, "could not write down what was done");
        }
    }
}

#[cfg(target_os = "macos")]
fn home_drive_name(home: &Path) -> String {
    if let Some(name) = drive_of(home, Path::new("/")) {
        return name;
    }
    // The system volume is the one entry in /Volumes that leads to the root.
    std::fs::read_dir("/Volumes")
        .into_iter()
        .flatten()
        .flatten()
        .find(|entry| std::fs::read_link(entry.path()).is_ok_and(|to| to == Path::new("/")))
        .map_or_else(
            || "Macintosh HD".to_string(),
            |entry| entry.file_name().to_string_lossy().into_owned(),
        )
}

#[cfg(not(target_os = "macos"))]
fn home_drive_name(home: &Path) -> String {
    use std::path::Component;
    match home.components().next() {
        Some(Component::Prefix(prefix)) => prefix.as_os_str().to_string_lossy().into_owned(),
        _ => "System drive".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

pub(super) async fn away<T: Send + 'static>(
    state: &AppState,
    work: impl FnOnce(&AppState) -> Result<T> + Send + 'static,
) -> Result<T> {
    let handle = state.clone_handle();
    tauri::async_runtime::spawn_blocking(move || work(&handle))
        .await
        .map_err(|e| ScuttleError::Internal(format!("that stopped unexpectedly: {e}")))?
}

#[tauri::command]
pub async fn drives(state: State<'_, AppState>) -> Result<Vec<DriveView>> {
    away(state.inner(), AppState::drives).await
}

#[tauri::command]
pub async fn project_now(state: State<'_, AppState>, id: String) -> Result<ProjectNow> {
    away(state.inner(), move |state| state.project_now(&id)).await
}

#[tauri::command]
pub fn reveal_project(state: State<'_, AppState>, id: String) -> Result<()> {
    let project = state.project(&id)?;
    state.platform().reveal(&project.path)
}

#[tauri::command]
pub fn exclude_project(state: State<'_, AppState>, id: String) -> Result<()> {
    state.exclude_project(&id)
}

#[tauri::command]
pub async fn sessions(state: State<'_, AppState>) -> Result<Vec<SessionSummary>> {
    away(state.inner(), |state| {
        state.store().sessions(SESSIONS_SHOWN)
    })
    .await
}

/// Forget what was done. Leaves quarantine as it is.
#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<()> {
    let _guard = state.begin_operation(Operation::Decide)?;
    state.store().clear_history()
}

/// Forget what scans found. The next one starts from nothing.
#[tauri::command]
pub fn clear_scans(state: State<'_, AppState>) -> Result<()> {
    let _guard = state.begin_operation(Operation::Decide)?;
    state.store().clear_scans()
}

/// Changes whenever something other than this process wrote to the database,
/// such as a cleanup in a terminal. The window asks when it comes back into
/// view, and reads everything again if it did.
#[tauri::command]
pub fn data_version(state: State<'_, AppState>) -> Result<i64> {
    state.store().data_version()
}

/// Where something came from, for whoever only knows it as a source.
impl Source {
    pub fn label(&self) -> &'static str {
        match self {
            Source::App => "app",
            Source::Cli => "terminal",
            Source::Automatic => "expired",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Category;

    fn project(path: &str) -> Project {
        Project {
            id: "p".into(),
            name: "app".into(),
            path: path.into(),
            worktree_of: None,
            branch: None,
            agent: None,
            stack: vec!["Rust".into()],
            modules: 1,
            repository: true,
            last_active_unix: None,
            active: None,
            size: 1_000,
            generated: 600,
            dependencies: 300,
            complete: true,
            open_in: None,
            busy_with: None,
        }
    }

    #[test]
    fn what_was_moved_since_the_scan_is_no_longer_part_of_the_project() {
        let mut record = crate::storage::testing::record("a", "/w/app/target");
        record.size = 500;
        record.quarantined_unix = 200;
        record.category = Category::DeveloperDebris;
        let mut packages = crate::storage::testing::record("b", "/w/app/node_modules");
        packages.size = 300;
        packages.quarantined_unix = 200;
        packages.details.cleanup = Some(Cleanup::Download);
        let mut before = crate::storage::testing::record("c", "/w/app/old");
        before.size = 90;
        before.quarantined_unix = 50;

        let views = project_views(
            vec![project("/w/app"), project("/w/app2")],
            &Results::default(),
            &[record, packages, before],
            100,
            Path::new("/home/me"),
        );
        let figures = |view: &ProjectView| {
            (
                view.project.size,
                view.project.generated,
                view.project.dependencies,
            )
        };
        assert_eq!(figures(&views[0]), (200, 100, 0));
        assert_eq!(figures(&views[1]), (1_000, 600, 300));
    }

    #[test]
    fn what_left_a_worktree_is_not_taken_off_the_repository_around_it() {
        let mut record =
            crate::storage::testing::record("a", "/w/app/.claude/worktrees/fix/target");
        record.size = 500;
        record.quarantined_unix = 200;

        let views = project_views(
            vec![project("/w/app"), project("/w/app/.claude/worktrees/fix")],
            &Results::default(),
            &[record],
            100,
            Path::new("/home/me"),
        );
        assert_eq!(
            (views[0].project.size, views[0].project.generated),
            (1_000, 600)
        );
        assert_eq!(
            (views[1].project.size, views[1].project.generated),
            (500, 100)
        );
    }
}
