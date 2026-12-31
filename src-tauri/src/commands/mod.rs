//! The IPC surface.
//!
//! Everything the webview can ask for is here, and the rules are the same for
//! all of it:
//!
//! * The frontend addresses things by **id**, never by path. There is no
//!   command that takes an arbitrary path and does something to it.
//! * Every destructive command re-derives its decision from the live
//!   filesystem through [`crate::safety`]. A stored finding is a request.
//! * Scans are coarse-grained: one `rummage` call, then a stream of events.
//!   React never calls into Rust per file.

pub(crate) mod dry_run;
mod lock;
mod moves;
mod organization;
pub(crate) mod overview;
mod state;
mod updates;
mod upkeep;

pub use dry_run::{DryRunReport, DryRunRow};
pub use moves::{
    CautionGroup, FindingResult, FindingStatus, KeepChoice, MovePhase, MovePlan, MoveReport,
    MoveRequest, MoveSink, MoveSnapshot, PlannedItem, PlannedShape, PlannedStatus, Refusal, Unit,
};
pub use overview::{DriveView, ProjectNow, ProjectView};
pub use state::{
    AppState, DependencyCacheInspection, InstallLease, Operation, OperationGuard, Priority,
};
pub use upkeep::PutBack;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, State};

use crate::model::CleanupCandidate;
use crate::profiles::Profile;
use crate::scanning::{roots, HiccupSummary, Phase, Progress, ScanSummary};
use crate::space::SpaceOverview;
use crate::storage::{QuarantineRecord, Settings};
use crate::{Result, ScuttleError};

/// Event names. Kept in one place so the TypeScript side can mirror them.
pub mod events {
    pub const PHASE: &str = "scuttle://phase";
    pub const PROGRESS: &str = "scuttle://progress";
    pub const FOUND: &str = "scuttle://found";
    pub const DONE: &str = "scuttle://done";
    /// Progress of a move into the Drawer. One channel, for every job.
    pub const MOVE: &str = "scuttle://move";
    /// Progress of removing things from the Drawer for good.
    pub const REMOVAL: &str = "scuttle://removal";
    /// Where background mode stands. Only sent when something changes it.
    pub const BACKGROUND: &str = "scuttle://background";
    /// The whole state of updating, sent whole whenever any of it changes.
    pub const UPDATE: &str = "scuttle://update";
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

/// Findings are never returned as one flat list: they arrive already grouped
/// the way they will be shown.
#[derive(Debug, Clone, Serialize)]
pub struct Findings {
    pub scan_id: Option<String>,
    pub finished_unix: Option<i64>,
    #[serde(flatten)]
    pub results: crate::results::Results,
    pub files_seen: u64,
    pub hiccups: HiccupSummary,
    /// What could not be looked at, in words for a person. Empty when Scuttle
    /// saw everything it was asked to.
    pub incomplete: Vec<String>,
    /// Present only when a rummage has completed at least once.
    pub has_rummaged: bool,
    /// Whether these came from a rummage or from a background check.
    ///
    /// A background check opens nobody's own files, so it cannot have found
    /// duplicates or near-identical screenshots. The screen says so rather
    /// than letting their absence read as "there are none".
    pub kind: crate::storage::ScanKind,
    /// Whether the scan that produced these was stopped before it finished.
    pub cancelled: bool,
    pub duration_ms: u64,
    /// Every project that was gone through, with what was found in it.
    pub projects: Vec<overview::ProjectView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RummageStarted {
    pub scan_id: String,
    pub roots: Vec<RootDescription>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RootDescription {
    pub label: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanEvent<T> {
    pub scan_id: String,
    #[serde(flatten)]
    pub payload: T,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IgnoreScope {
    Path,
    App,
    Category,
    /// Everything in the project, game or tool folder it belongs to.
    Origin,
}

#[derive(Debug, Clone, Serialize)]
pub struct QuarantineView {
    pub items: Vec<HeldItem>,
    /// What everything in the Drawer takes up. Moved, not freed.
    pub held_bytes: u64,
    /// Space given back by removing things for good, since the beginning.
    pub released_bytes: u64,
    pub retention_days: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct HeldItem {
    #[serde(flatten)]
    pub record: QuarantineRecord,
    /// The drive it is on is here. Without it, nothing can be done with it.
    pub connected: bool,
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// Start a rummage. Returns immediately; results arrive as events.
///
/// It looks where Settings says. The window cannot name a place of its own.
#[tauri::command]
pub fn rummage(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<RummageStarted> {
    let settings = state.store().settings()?;

    let options = roots::resolve(state.platform().as_ref(), &settings);
    let roots: Vec<RootDescription> = options
        .all_roots()
        .into_iter()
        .map(|path| RootDescription {
            label: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path,
        })
        .collect();
    if roots.is_empty() {
        return Err(options.nowhere_to_look());
    }

    let scan_id = state.start_scan(&options)?;
    let started = RummageStarted {
        scan_id: scan_id.clone(),
        roots,
    };

    // The scan itself runs on a worker so the window stays responsive and the
    // user can keep using their computer.
    let handle = app.clone();
    let state_for_worker = state.inner().clone_handle();
    let scan_id_for_worker = scan_id.clone();
    std::thread::Builder::new()
        .name("scuttle-rummage".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                state_for_worker.run_scan(&scan_id_for_worker, options, &handle)
            }))
            .unwrap_or_else(|_| {
                Err(ScuttleError::Internal(
                    "The scan stopped unexpectedly. No files were changed. Try again.".into(),
                ))
            });
            if let Err(err) = result {
                tracing::warn!(error = %err, "scan ended with an error");
                let _ = handle.emit(
                    events::DONE,
                    ScanEvent {
                        scan_id: scan_id_for_worker,
                        payload: serde_json::json!({ "error": err }),
                    },
                );
            }
        })
        .map_err(|e| {
            state.finish_scan(&scan_id);
            ScuttleError::Internal(format!("could not start scanning: {e}"))
        })?;

    Ok(started)
}

/// Ask the running scan to stop. Returns whether there was one.
#[tauri::command]
pub fn cancel_rummage(state: State<'_, AppState>) -> bool {
    state.cancel_scan()
}

/// Everything the last rummage turned up, put together by what it belongs to.
#[tauri::command]
pub async fn findings(state: State<'_, AppState>, profile: Option<Profile>) -> Result<Findings> {
    overview::away(state.inner(), move |state| state.findings_through(profile)).await
}

#[tauri::command]
pub fn finding(state: State<'_, AppState>, id: String) -> Result<CleanupCandidate> {
    state.store().candidate(&id)
}

#[tauri::command]
pub fn quarantine_list(state: State<'_, AppState>) -> Result<QuarantineView> {
    let store = state.store();
    let items: Vec<HeldItem> = state
        .quarantine()?
        .listing()?
        .into_iter()
        .map(|(record, connected)| HeldItem { record, connected })
        .collect();
    Ok(QuarantineView {
        held_bytes: items.iter().map(|i| i.record.size).sum(),
        released_bytes: store.released_bytes()?,
        retention_days: store.settings()?.quarantine_retention_days,
        items,
    })
}

/// Run something that changes files or the Drawer on a blocking thread, while
/// holding the operation gate.
///
/// A synchronous `#[tauri::command]` runs on the main thread, the thread that
/// draws the window; restoring or emptying a Drawer of a large folder's files
/// can take a long time. The gate makes it one such operation at a time, so a
/// restore cannot run underneath a move, an empty, or a scan.
async fn gated<T, F>(state: &AppState, operation: Operation, work: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> Result<T> + Send + 'static,
{
    let guard = state.begin_operation(operation)?;
    let handle = state.clone_handle();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        work(&handle)
    })
    .await
    .map_err(|e| ScuttleError::Internal(format!("that stopped unexpectedly: {e}")))?
}

#[tauri::command]
pub async fn restore(state: State<'_, AppState>, ids: Vec<String>) -> Result<Vec<PutBack>> {
    gated(state.inner(), Operation::Restore, move |state| {
        state.restore(&ids)
    })
    .await
}

/// Put back everything one cleanup moved that is still in quarantine.
#[tauri::command]
pub async fn restore_session(state: State<'_, AppState>, id: String) -> Result<Vec<PutBack>> {
    gated(state.inner(), Operation::Restore, move |state| {
        state.restore(&state.store().held_of_session(&id)?)
    })
    .await
}

/// How far removing things for good has come.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct RemovalProgress {
    pub done: usize,
    pub total: usize,
    /// Space given back so far.
    pub bytes: u64,
}

/// Remove things in the Drawer for good. The only command that destroys data,
/// and the only one that gives disk space back — moving something to the
/// Drawer is a move, so until this runs nothing has actually been freed.
///
/// `ids` are what somebody was shown and confirmed, so something that arrived
/// in the meantime is not part of it. There is no request shape here that can
/// name a path.
#[tauri::command]
pub async fn remove_permanently(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<crate::quarantine::PurgeOutcome> {
    gated(state.inner(), Operation::Remove, move |state| {
        state.remove_permanently(&ids, &|progress| {
            let _ = app.emit(events::REMOVAL, progress);
        })
    })
    .await
}

/// "Keep" — take findings out of the results, and do not bring them up again
/// unless there is something new to say about them.
#[tauri::command]
pub fn keep(state: State<'_, AppState>, ids: Vec<String>) -> Result<()> {
    ids.iter().try_for_each(|id| state.keep(id))
}

/// "Don't show me this again."
#[tauri::command]
pub fn ignore(state: State<'_, AppState>, id: String, scope: IgnoreScope) -> Result<()> {
    state.ignore(&id, scope)
}

/// What Scuttle has been told to leave alone.
///
/// Flattened into one list because the settings screen shows them together;
/// the `kind` is what `stop_ignoring` needs to find the row again.
#[derive(Debug, Clone, Serialize)]
pub struct IgnoredEntry {
    pub kind: crate::scanning::IgnoreKind,
    /// The stored value: a path, an app name, or a category slug.
    pub value: String,
    /// What to show a person. For a category this is its title.
    pub label: String,
}

#[tauri::command]
pub fn ignored(state: State<'_, AppState>) -> Result<Vec<IgnoredEntry>> {
    let set = state.store().ignore_set()?;
    let mut out = Vec::new();
    for path in set.paths {
        out.push(IgnoredEntry {
            kind: crate::scanning::IgnoreKind::Path,
            label: path.display().to_string(),
            value: path.display().to_string(),
        });
    }
    for app in set.apps {
        out.push(IgnoredEntry {
            kind: crate::scanning::IgnoreKind::App,
            label: app.clone(),
            value: app,
        });
    }
    for category in set.categories {
        out.push(IgnoredEntry {
            kind: crate::scanning::IgnoreKind::Category,
            label: format!("Everything in {}", category.title()),
            value: category.slug().to_string(),
        });
    }
    for kept in set.kept {
        out.push(IgnoredEntry {
            kind: crate::scanning::IgnoreKind::Kept,
            label: kept.display_name,
            value: kept.key,
        });
    }
    Ok(out)
}

/// Let one ignored thing be mentioned again. Touches no files.
#[tauri::command]
pub fn stop_ignoring(
    state: State<'_, AppState>,
    kind: crate::scanning::IgnoreKind,
    value: String,
) -> Result<()> {
    state.store().unignore(kind, &value)
}

#[tauri::command]
pub fn clear_ignores(state: State<'_, AppState>) -> Result<()> {
    state.store().clear_ignores()
}

/// Show a finding to the user in Finder or Explorer, or with `origin` the
/// whole project or game it belongs to.
#[tauri::command]
pub fn reveal(state: State<'_, AppState>, id: String, origin: Option<bool>) -> Result<()> {
    let candidate = state.store().candidate(&id)?;
    let whole = candidate.details.origin.and_then(|o| o.path);
    let path = whole
        .filter(|_| origin.unwrap_or(false))
        .unwrap_or(candidate.path);
    state.platform().reveal(&path)
}

#[tauri::command]
pub fn reveal_quarantined(state: State<'_, AppState>, id: String) -> Result<()> {
    let record = state.store().quarantine_record(&id)?;
    state.platform().reveal(&record.stored_path)
}

/// Open the drawer's own folder, rather than one item inside it. Settings
/// shows the location, so it needs a way to get there with nothing held.
#[tauri::command]
pub fn reveal_quarantine_root(state: State<'_, AppState>) -> Result<()> {
    let root = state.platform().quarantine_root();
    state.platform().reveal(&root)
}

/// Scuttle's pages on the web. The window names one; it never sends an address.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebPage {
    Website,
    Source,
    License,
    Issues,
}

impl WebPage {
    fn address(self) -> &'static str {
        match self {
            WebPage::Website => "https://scuttle.aclt.dev",
            WebPage::Source => "https://github.com/acltabontabon/scuttle",
            WebPage::License => "https://github.com/acltabontabon/scuttle/blob/main/LICENSE",
            WebPage::Issues => "https://github.com/acltabontabon/scuttle/issues",
        }
    }
}

#[tauri::command]
pub fn open_page(page: WebPage, state: State<'_, AppState>) -> Result<()> {
    state.platform().open_page(page.address())
}

/// Measure the volume.
///
/// `async`, and the measuring itself handed to a blocking thread, because a
/// synchronous `#[tauri::command]` runs on the main thread — the same thread
/// that draws the window. This walks real directories and takes seconds on a
/// full disk, so as a synchronous command it froze the entire interface for
/// the duration: no repaint, no animation, and no possibility of showing a
/// loading state, since the code that would draw one could not run either.
///
/// `rummage` has always known this and put its scan on a worker. This is the
/// same rule, applied to the other command that touches the whole disk.
#[tauri::command]
pub async fn space(state: State<'_, AppState>) -> Result<SpaceOverview> {
    let handle = state.clone_handle();
    tauri::async_runtime::spawn_blocking(move || handle.space_overview())
        .await
        .map_err(|e| ScuttleError::Internal(format!("measuring stopped unexpectedly: {e}")))?
}

#[tauri::command]
pub fn settings(state: State<'_, AppState>) -> Result<Settings> {
    state.store().settings()
}

#[tauri::command]
pub fn save_settings(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings> {
    let mut settings = settings;
    // Retention is a fixed set of choices, not free input.
    if ![7, 14, 30].contains(&settings.quarantine_retention_days) {
        settings.quarantine_retention_days = 14;
    }

    // Each of these depends on the one above it, and the dependency is
    // enforced here rather than trusted to the interface. A check cannot
    // happen if closing the window quits, and there is nothing to notify
    // about if no checks happen — a toggle left on in either of those states
    // would be a promise Scuttle cannot keep.
    if !settings.background_mode {
        settings.background_checks = false;
    }
    if !settings.background_checks {
        settings.background_notify = false;
    }

    let protected = state.base_protected_paths();
    if ![14, 30, 60].contains(&settings.developer_stale_days) {
        settings.developer_stale_days = 14;
    }
    let previous = state.store().settings()?;
    roots::settle_added(&mut settings, &previous, &protected)?;

    crate::dependency_cache::validate_preferences(
        &mut settings.dependency_caches,
        &previous.dependency_caches,
        &protected,
    )?;

    state.store().save_settings(&settings)?;
    if previous.appearance != settings.appearance {
        crate::window::dress(&app, &settings.appearance);
    }

    // Turning update checks on checks now rather than at the next daily wake.
    if !previous.auto_check_updates && settings.auto_check_updates {
        if let Some(switch) = app.try_state::<std::sync::Arc<crate::updater::AutoCheckSwitch>>() {
            switch.wake.notify_one();
        }
    }

    // The scheduler's existence follows the setting rather than recording
    // what was true at launch.
    if previous.background_mode != settings.background_mode {
        state.sync_scheduler(&app);
    }
    state.nudge_scheduler();
    crate::tray::refresh(&app);
    emit_background(&app, state.inner());

    Ok(settings)
}

/// The folders Scuttle would look at, so Settings can show them without
/// guessing at platform conventions.
#[tauri::command]
pub fn suggested_roots(state: State<'_, AppState>) -> Result<Vec<RootDescription>> {
    let settings = state.store().settings()?;
    Ok(roots::usual(state.platform().as_ref(), &settings)
        .into_iter()
        .map(|known| RootDescription {
            label: known.label,
            path: known.path,
        })
        .collect())
}

/// Common developer workspaces, separate from ordinary scan locations.
#[tauri::command]
pub fn developer_roots(state: State<'_, AppState>) -> Result<Vec<PathBuf>> {
    let settings = Settings {
        developer_roots: Vec::new(),
        ..state.store().settings()?
    };
    Ok(roots::projects(state.platform().as_ref(), &settings))
}

/// The native picker is exposed only through this narrow Rust command.
#[tauri::command]
pub async fn choose_folder(app: tauri::AppHandle) -> Result<Option<PathBuf>> {
    use tauri_plugin_dialog::DialogExt;
    let picked =
        tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folder())
            .await
            .map_err(|_| ScuttleError::Refused("Could not open the folder picker.".into()))?;
    picked
        .map(|p| {
            p.into_path()
                .map_err(|_| ScuttleError::Refused("Choose a local folder.".into()))
        })
        .transpose()
}

/// Classify everything and change nothing.
#[tauri::command]
pub async fn dry_run(state: State<'_, AppState>) -> Result<DryRunReport> {
    gated(state.inner(), Operation::Scan, |state| state.dry_run()).await
}

/// Where things stand, for the burrow. Reads only.
#[tauri::command]
pub fn burrow_status(state: State<'_, AppState>) -> Result<crate::burrow::BurrowStatus> {
    crate::burrow::status(&state)
}

/// Something chosen in the burrow. Each one puts the burrow away and hands
/// over to the main window; none of them moves a file.
#[tauri::command]
pub fn burrow_act(app: tauri::AppHandle, action: String) -> Result<()> {
    crate::burrow::hide(&app);
    match action.as_str() {
        "open" => crate::window::reveal(&app),
        "drawer" | "rummage" | "settings" => {
            crate::window::reveal(&app);
            crate::window::ask_frontend_to(&app, &action);
        }
        "quit" => crate::window::quit(&app),
        "close" => {}
        other => {
            return Err(ScuttleError::Refused(format!(
                "Unknown quick action: {other}."
            )))
        }
    }
    Ok(())
}

/// A one-line description of the machine, for the about panel and bug reports.
#[tauri::command]
pub fn about(state: State<'_, AppState>) -> serde_json::Value {
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "platform": state.platform().name(),
        "quarantine_root": state.platform().quarantine_root(),
        "started_over": state.started_over(),
    })
}

// ---------------------------------------------------------------------------
// Event emission
// ---------------------------------------------------------------------------

pub(crate) fn emit_phase(app: &tauri::AppHandle, scan_id: &str, phase: Phase) {
    let _ = app.emit(
        events::PHASE,
        ScanEvent {
            scan_id: scan_id.to_string(),
            payload: phase,
        },
    );
}

pub(crate) fn emit_progress(app: &tauri::AppHandle, scan_id: &str, progress: &Progress) {
    let _ = app.emit(
        events::PROGRESS,
        ScanEvent {
            scan_id: scan_id.to_string(),
            payload: progress.clone(),
        },
    );
}

pub(crate) fn emit_found(app: &tauri::AppHandle, scan_id: &str, candidate: &CleanupCandidate) {
    let _ = app.emit(
        events::FOUND,
        ScanEvent {
            scan_id: scan_id.to_string(),
            payload: candidate.clone(),
        },
    );
}

pub(crate) fn emit_done(app: &tauri::AppHandle, summary: &ScanSummary) {
    let _ = app.emit(
        events::DONE,
        ScanEvent {
            scan_id: summary.scan_id.clone(),
            payload: summary.clone(),
        },
    );
}

/// Tell the window where background mode stands.
///
/// Emitted whenever something changes it — a check finishing, a pause, the
/// tray being used. Events are not replayed, so the window also asks on
/// becoming visible; this is the same arrangement moves already use.
pub(crate) fn emit_background<R: tauri::Runtime>(app: &tauri::AppHandle<R>, state: &AppState) {
    if let Ok(status) = background_status_of(state, app) {
        let _ = app.emit(events::BACKGROUND, status);
    }
}

pub(crate) use crate::clock::now_unix;

// ---------------------------------------------------------------------------
// Background mode
// ---------------------------------------------------------------------------

/// Everything the interface needs to describe background mode honestly,
/// including the parts where the answer is "the system said no".
#[derive(Debug, Clone, Serialize)]
pub struct BackgroundStatus {
    /// Whether the tray icon actually exists. When this is false the setting
    /// may be on and yet closing the window still quits, and the interface
    /// says so rather than letting the setting read as a promise.
    pub tray_alive: bool,
    pub mode: bool,
    pub checks: bool,
    pub notify: bool,
    /// Whether the system is currently allowing notifications. `None` when it
    /// has not been asked.
    pub notifications_permitted: Option<bool>,
    /// What the operating system reports, not what was stored.
    pub launch_at_login: bool,
    /// Whether launch at login could be read or changed at all here.
    pub launch_at_login_available: bool,
    pub last_check_unix: i64,
    pub paused_until_unix: i64,
    /// The core's own clock, sent so the window never has to consult its own.
    ///
    /// Everything the interface says about background mode — whether a pause
    /// has expired, how long ago the last check was — is a comparison against
    /// a timestamp the core produced. Comparing it against a second clock
    /// would mean two answers that can disagree, and a render that is not a
    /// pure function of what it was given.
    pub now_unix: i64,
    /// A scan the user has not looked at yet.
    pub pending_review: Option<String>,
    /// Why nothing is happening at the moment, phrased for a person.
    pub waiting_because: String,
}

fn background_status_of<R: tauri::Runtime>(
    state: &AppState,
    app: &tauri::AppHandle<R>,
) -> Result<BackgroundStatus> {
    let settings = state.store().settings()?;
    let persisted = state.store().background_state()?;

    let (launch_at_login, launch_at_login_available) = match login_item_enabled(app) {
        Some(on) => (on, true),
        None => (false, false),
    };

    let moment = crate::background::Moment {
        launched_unix: state.launched_unix(),
        window_visible: state.window_visible(),
        busy: state.current_operation().is_some(),
        has_roots: !state.resolved_roots().is_empty(),
    };
    // Asking why, not deciding whether: the conditions are not read here,
    // because this runs whenever the window asks and must stay cheap.
    let waiting_because = match crate::background::schedule::decide(
        now_unix(),
        &settings,
        &persisted,
        &moment,
        Default::default,
    ) {
        crate::background::Decision::Skip(reason) => reason.say(),
        _ => "Ready to look when the machine is free.".into(),
    };

    Ok(BackgroundStatus {
        tray_alive: state.tray_alive(),
        mode: settings.background_mode,
        checks: settings.background_checks,
        notify: settings.background_notify,
        notifications_permitted: notifications_permitted(app),
        launch_at_login,
        launch_at_login_available,
        last_check_unix: persisted.last_completed_unix,
        paused_until_unix: persisted.paused_until_unix,
        now_unix: now_unix(),
        pending_review: persisted.pending_review,
        waiting_because,
    })
}

fn notifications_permitted<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<bool> {
    use tauri_plugin_notification::NotificationExt;
    app.notification()
        .permission_state()
        .ok()
        .map(|state| matches!(state, tauri_plugin_notification::PermissionState::Granted))
}

fn login_item_enabled<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<bool> {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().ok()
}

/// Where background mode stands. Cheap enough to call on every window show.
#[tauri::command]
pub fn background_status(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<BackgroundStatus> {
    background_status_of(state.inner(), &app)
}

/// Stop checking until the start of tomorrow, or start again now.
///
/// The offset comes from the window because the core has no business
/// deciding what day it is where the user lives.
#[tauri::command]
pub fn pause_background(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    paused: bool,
    utc_offset_secs: i32,
) -> Result<BackgroundStatus> {
    let mut persisted = state.store().background_state()?;
    persisted.paused_until_unix = if paused {
        crate::background::schedule::tomorrow_unix(now_unix(), utc_offset_secs)
    } else {
        0
    };
    state.store().save_background_state(&persisted)?;
    state.nudge_scheduler();
    background_status_of(state.inner(), &app)
}

/// Turn the login item on or off, and report what the system actually did.
///
/// The returned value is read back from the platform rather than assumed: a
/// setting that says "on" when the operating system disagrees is worse than
/// one that admits it could not.
#[tauri::command]
pub fn set_launch_at_login(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool> {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app.autolaunch();
    let attempt = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    if let Err(err) = attempt {
        tracing::warn!(error = %err, "the system would not change the login item");
    }

    let actual = manager.is_enabled().unwrap_or(false);
    let mut settings = state.store().settings()?;
    settings.launch_at_login = actual;
    state.store().save_settings(&settings)?;
    Ok(actual)
}

/// Ask for notification permission, at the moment the user turns them on.
///
/// Returns whether they are allowed. A refusal is not an error: everything
/// else about background mode keeps working, and the interface says what it
/// can and cannot do.
#[tauri::command]
pub async fn request_notification_permission(app: tauri::AppHandle) -> bool {
    use tauri_plugin_notification::NotificationExt;
    let notifier = app.notification();
    if let Ok(tauri_plugin_notification::PermissionState::Granted) = notifier.permission_state() {
        return true;
    }
    matches!(
        notifier.request_permission(),
        Ok(tauri_plugin_notification::PermissionState::Granted)
    )
}

/// The user has seen what the last background check turned up.
#[tauri::command]
pub fn clear_pending_review(state: State<'_, AppState>) -> Result<()> {
    let mut persisted = state.store().background_state()?;
    persisted.pending_review = None;
    state.store().save_background_state(&persisted)?;
    Ok(())
}

/// Read-only preview runs on a worker; it cannot freeze the webview.
#[tauri::command]
pub async fn dependency_cache_preview(
    state: State<'_, AppState>,
) -> Result<crate::dependency_cache::CacheReport> {
    let inspection = state.prepare_dependency_cache_inspection()?;
    tauri::async_runtime::spawn_blocking(move || inspection.run())
        .await
        .map_err(|_| {
            ScuttleError::Internal(
                "Dependency cache inspection stopped unexpectedly. Nothing was changed.".into(),
            )
        })?
}

#[tauri::command]
pub fn cancel_dependency_cache_preview(state: State<'_, AppState>) {
    state.cancel_dependency_cache_preview();
}

/// The full command list, in one place.
pub fn handlers() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        organization::organization_inventory,
        organization::organization_preference,
        organization::choose_organization_destination,
        organization::plan_organization,
        organization::start_organization,
        organization::undo_organization,
        organization::organization_history,
        organization::organization_status,
        organization::cancel_organization,
        organization::organization_thumbnail,
        organization::reveal_organization,
        rummage,
        cancel_rummage,
        findings,
        finding,
        moves::start_move,
        moves::preview_move,
        moves::cancel_move,
        moves::move_status,
        moves::dismiss_move,
        moves::refresh_findings,
        quarantine_list,
        restore,
        restore_session,
        remove_permanently,
        keep,
        ignore,
        clear_ignores,
        ignored,
        stop_ignoring,
        reveal,
        reveal_quarantined,
        reveal_quarantine_root,
        open_page,
        space,
        settings,
        save_settings,
        suggested_roots,
        developer_roots,
        choose_folder,
        overview::drives,
        overview::project_now,
        overview::reveal_project,
        overview::exclude_project,
        overview::sessions,
        overview::clear_history,
        overview::clear_scans,
        overview::data_version,
        dry_run,
        dependency_cache_preview,
        cancel_dependency_cache_preview,
        about,
        burrow_status,
        burrow_act,
        background_status,
        pause_background,
        set_launch_at_login,
        request_notification_permission,
        clear_pending_review,
        updates::update_status,
        updates::check_for_update,
        updates::download_update,
        updates::install_update,
        updates::dismiss_update,
    ]
}

/// Set up state once the app has a handle to its own data directory.
///
/// Everything here belongs to the *process*, not to the window. With a tray,
/// a window can be hidden and shown many times in one run, and none of those
/// is a launch: reopening Scuttle must never be a fresh startup that quietly
/// expires part of someone's drawer.
pub fn init(app: &tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let platform = crate::platform::current();
    let state = AppState::new(platform)?;

    if !state.claim_startup() {
        app.manage(state);
        return Ok(());
    }

    // Settle anything a crash left half-done *before* anything is allowed to
    // expire: an interrupted move must be understood, not swept.
    let settled = state.settle_interrupted()?;
    // Anything past its retention window goes on launch, quietly. This is the
    // thread that draws the window, and a large build takes minutes to delete.
    let sweeping = state.clone_handle();
    let _ = std::thread::Builder::new()
        .name("scuttle-sweep".into())
        .spawn(move || {
            // What looks interrupted is being moved right now, by a command in
            // a terminal. Its turn comes when that is done.
            let mut settled = settled;
            while !settled && !sweeping.quitting() {
                std::thread::sleep(std::time::Duration::from_secs(2));
                settled = sweeping.settle_interrupted().unwrap_or(true);
            }
            crate::background::sweep(&sweeping);
        });
    // Old scans are not an archive; keep a few for the space overview.
    let _ = state.store().prune_scans(5);

    app.manage(state);
    Ok(())
}
