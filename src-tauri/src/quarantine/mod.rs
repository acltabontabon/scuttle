//! Quarantine: the drawer things go into before they are gone.
//!
//! Permanent deletion is not the primary workflow and never happens as a side
//! effect of anything. An item moves into a holding area, keeps a record of
//! where it came from and why it was moved, and stays recoverable until the
//! user says otherwise or its retention window closes.
//!
//! Three invariants this module is built around:
//!
//! * **Nothing is moved that has not passed [`crate::safety::authorize`].**
//!   The gate re-checks the live filesystem; a stored finding is never trusted.
//! * **Restore never overwrites.** If something now occupies the original
//!   path, the restored item is placed beside it under a new name and the
//!   caller is told where it went.
//! * **Things are held on the drive they came from**, so putting something
//!   away never needs room for a second copy. See [`drawers`].

pub mod contents;
pub mod drawers;
pub mod fsx;
mod parts;
pub mod transfer;
pub mod volume;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::ScuttleError;
use crate::model::{Category, CleanupCandidate, TargetKind};
use crate::safety::{self, ActionContext, ProtectedPaths};
use crate::scanning::measure::{self, Effort};
use crate::storage::{HistoryEntry, QuarantineRecord, QuarantineStatus, RecordMode, Store};
use crate::Result;
use transfer::{hash_file, Ctl, FailureKind};

/// Files larger than this are not hashed on the way in: the check would cost
/// minutes and the path plus size plus timestamp already identify the item.
const MAX_HASH_BYTES: u64 = 128 * 1024 * 1024;

/// A small note written next to each held item, so the drawer is still legible
/// if the database is ever lost.
#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    id: String,
    original_path: String,
    display_name: String,
    quarantined_unix: i64,
    expires_unix: i64,
    size: u64,
    reasons: Vec<String>,
    /// `whole`, or else the held files and folders lie where they lay in the
    /// original folder.
    #[serde(default)]
    mode: RecordMode,
    /// `moving` while a move is under way or was interrupted; `held` once it
    /// settled. A person reading a cell with no database can tell which.
    #[serde(default)]
    state: String,
    /// The pieces of the original folder that are held, and their sizes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pieces: Vec<(String, u64)>,
    /// All of it, for Scuttle to read back.
    #[serde(default)]
    record: Option<QuarantineRecord>,
}

const MANIFEST: &str = "scuttle-manifest.json";

pub struct Quarantine {
    root: PathBuf,
    store: Arc<Store>,
    retention_days: u32,
    /// Checked before anything is restored: a place that has become
    /// protected since the item left is not somewhere to put it back.
    protected: Option<ProtectedPaths>,
    /// What everything done through this is recorded as part of.
    session: Option<String>,
}

/// Where a restored item actually ended up.
#[derive(Debug, Clone, Serialize)]
pub struct RestoreOutcome {
    pub path: PathBuf,
    /// True when the original location was occupied and a new name was used
    /// (for a folder's files: for at least one of them).
    pub renamed: bool,
    /// Files put back. One for a whole item.
    pub restored: u64,
    /// Files that could not be put back and are still in the drawer.
    pub remaining: u64,
    /// Why, grouped, for the ones that could not.
    pub failed: Vec<transfer::IssueGroup>,
}

/// What removing things for good actually managed to do.
///
/// `bytes` is measured on the disk, right before each thing goes: files with
/// another name somewhere else do not count, and neither does what is still
/// there afterwards. It is shown as space somebody got back, so it has to be a
/// claim about the disk rather than about the database.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PurgeOutcome {
    pub removed: usize,
    pub bytes: u64,
    /// Anything that would not go, and why. One stubborn item is not a reason
    /// to abandon the rest of the drawer.
    pub failed: Vec<PurgeFailure>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PurgeFailure {
    pub display_name: String,
    pub reason: String,
}

impl Quarantine {
    pub fn new(root: PathBuf, store: Arc<Store>, retention_days: u32) -> Quarantine {
        Quarantine {
            root,
            store,
            retention_days,
            protected: None,
            session: None,
        }
    }

    /// Record whatever is done from here on as one thing.
    pub fn in_session(mut self, id: &str) -> Quarantine {
        self.session = Some(id.to_string());
        self
    }

    /// Refuse restores into anything this table protects.
    pub fn with_protected(mut self, protected: ProtectedPaths) -> Quarantine {
        self.protected = Some(protected);
        self
    }

    /// May something be put back at `destination`?
    ///
    /// The original location is re-checked, not trusted: since the item left,
    /// a folder on the way there may have been replaced by a link or junction
    /// pointing somewhere else entirely, or the place may have become one
    /// Scuttle protects. Either way Scuttle declines, and the item stays safely
    /// in the Drawer.
    pub(crate) fn check_destination(&self, destination: &Path, category: Category) -> Result<()> {
        let destination = safety::paths::normalize(destination);
        if !destination.is_absolute() {
            return Err(ScuttleError::Refused(
                "That record does not say where it came from in a way Scuttle can trust.".into(),
            ));
        }
        if self
            .drawers()
            .iter()
            .any(|drawer| safety::paths::is_within(&destination, drawer))
        {
            return Err(ScuttleError::Refused(
                "That record points back into quarantine itself.".into(),
            ));
        }
        let home = dirs::home_dir();
        let base = safety::paths::link_check_base(&destination, home.as_deref());
        if let Some(link) = safety::paths::first_link_below(&destination, &base) {
            return Err(ScuttleError::Refused(format!(
                "The way back to where this came from now passes through a link ({}). Scuttle \
                 will not follow it; the item is still safe in quarantine.",
                link.display()
            )));
        }
        if let Some(rule) = self
            .protected
            .as_ref()
            .and_then(|p| p.rule_against_return(&destination, category))
        {
            return Err(ScuttleError::Refused(format!(
                "Where this came from is now protected ({}). It is still safe in quarantine.",
                rule.name
            )));
        }
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Move a finding into the drawer.
    pub fn hold(
        &self,
        candidate: &CleanupCandidate,
        ctx: &ActionContext<'_>,
        now_unix: i64,
    ) -> Result<QuarantineRecord> {
        self.hold_controlled(candidate, ctx, now_unix, &Ctl::none())
    }

    /// [`Quarantine::hold`], stoppable: a copy across a volume boundary checks
    /// `ctl` between chunks.
    pub fn hold_controlled(
        &self,
        candidate: &CleanupCandidate,
        ctx: &ActionContext<'_>,
        now_unix: i64,
        ctl: &Ctl<'_>,
    ) -> Result<QuarantineRecord> {
        // A shared folder is never moved whole; its reviewed files are moved
        // one by one. The same goes for pieces of a folder. Reaching this with
        // either means the caller skipped that path, so refuse rather than
        // move the folder.
        if candidate.is_shared_contents() || candidate.target_kind == TargetKind::Set {
            return Err(ScuttleError::Refused(
                "Only some of what is in that folder can move, never the folder itself.".into(),
            ));
        }

        // Everything is re-derived here. The stored finding is a request, not
        // an authorisation.
        let target = safety::authorize(candidate, ctx)?;

        let content_hash =
            if target.kind == TargetKind::File && target.observed.size <= MAX_HASH_BYTES {
                hash_file(&target.path).ok()
            } else {
                None
            };

        // What the drawer holds is what was actually moved into it, which is
        // this one path — not what the finding it came from was worth.
        //
        // A group finding's `size` covers every redundant member, but holding
        // it moves only the anchor. Recording the finding's size made the
        // drawer claim bytes it did not have: a screenshot burst worth 400 MB
        // moved one 12 MB file and reported 400 MB held, so "empty the drawer
        // to free 400 MB" was a promise nothing could keep.
        //
        // Directories are the reason for the fallback: `observe` does not walk
        // them, so their observed size is zero and the finding's measured size
        // is the only real figure available.
        //
        // A file can also be longer than what it takes up, and what it takes
        // up is what the finding says.
        let size = match target.kind {
            TargetKind::File => target.observed.size.min(candidate.size),
            _ => candidate.size,
        };
        let drawer = self.drawer_for(&target.path)?;
        // A copy, when the drive could not be told, needs room for itself, and
        // for all of its length.
        if target.kind == TargetKind::File
            && !volume::same_volume_hint(&target.path, &drawer)
            && volume::free_bytes(&drawer).is_some_and(|free| free < target.observed.size)
        {
            return Err(transfer::FsFailure::new(
                FailureKind::NoSpace,
                transfer::Phase::Prepare,
                candidate.display_name.clone(),
            )
            .into());
        }
        let mut record = self.record_for(
            candidate,
            &target.path,
            &target.assessment,
            &drawer,
            now_unix,
        )?;
        record.size = size;
        record.content_hash = content_hash;
        record.item_count = 1;
        let id = record.id.clone();
        let stored_path = record.stored_path.clone();
        let cell = drawer.join(&id);
        std::fs::create_dir_all(&cell)?;
        write_manifest(&cell, &record, "moving", Vec::new());
        if let Err(err) = self.store.insert_quarantine(&record) {
            contents::remove_empty_cell(&cell);
            return Err(err);
        }

        // The move itself. Anything that fails here leaves the original in
        // place, which is the right way round to fail. Only an empty cell is
        // removed: nothing published means nothing to lose.
        if let Err(failure) = transfer::move_entry(&target.path, &stored_path, ctl) {
            let _ = self.store.delete_quarantine(&id);
            contents::remove_empty_cell(&cell);
            return Err(failure.into());
        }

        // Settle. If that fails the item is already moved, so put it back
        // rather than leaving it stranded. The cell is dropped only once the
        // item is safely home: if putting it back fails too, the cell — and its
        // manifest and its `moving` record — is the trace left, and it stays.
        record.status = QuarantineStatus::Held;
        if let Err(err) =
            self.store
                .settle_record(&id, QuarantineStatus::Held, size, 1, false, None)
        {
            if transfer::move_entry(&stored_path, &target.path, &Ctl::none()).is_ok() {
                let _ = self.store.delete_quarantine(&id);
                contents::remove_empty_cell(&cell);
            } else {
                tracing::warn!("could not undo a move after a database failure; the cell was kept");
            }
            return Err(err);
        }
        write_manifest(&cell, &record, "held", Vec::new());

        let _ = self.store.set_aside(&candidate.id, &record.id);
        self.log(now_unix, "quarantine", &record, "held");
        Ok(record)
    }

    /// The record of a move that is about to happen. It says *moving* before
    /// anything moves, so a crash in between leaves a trace of what was
    /// intended, which is what startup reconciliation reads.
    fn record_for(
        &self,
        candidate: &CleanupCandidate,
        original: &Path,
        assessment: &safety::assess::Assessment,
        drawer: &Path,
        now_unix: i64,
    ) -> Result<QuarantineRecord> {
        let name = original
            .file_name()
            .ok_or_else(|| ScuttleError::Refused("That path has no name to preserve.".into()))?;
        let id = uuid::Uuid::new_v4().to_string();
        Ok(QuarantineRecord {
            stored_path: drawer.join(&id).join(name),
            id,
            finding_id: Some(candidate.id.clone()),
            original_path: original.to_path_buf(),
            display_name: candidate.display_name.clone(),
            category: candidate.category,
            size: 0,
            content_hash: None,
            evidence: candidate.evidence.clone(),
            quarantined_unix: now_unix,
            expires_unix: now_unix + i64::from(self.retention_days) * crate::clock::DAY,
            status: QuarantineStatus::Moving,
            resolved_unix: None,
            mode: RecordMode::Whole,
            item_count: 0,
            attention: false,
            keep: keeps(assessment),
            details: crate::model::Details {
                // Checked and used up by now; what is held is in the journal.
                parts: Vec::new(),
                facts: None,
                newer: None,
                ..candidate.details.clone()
            },
        })
    }

    /// Put something back. Never overwrites.
    pub fn restore(&self, id: &str, now_unix: i64) -> Result<RestoreOutcome> {
        let record = self.store.quarantine_record(id)?;
        match record.status {
            QuarantineStatus::Held => {}
            QuarantineStatus::Moving | QuarantineStatus::Restoring => {
                return Err(ScuttleError::Refused(
                    "That item is still being moved. Try again in a moment.".into(),
                ))
            }
            QuarantineStatus::Removing => return Err(ScuttleError::Refused(
                "Part of this was already removed permanently, so restoring the rest would not \
                     bring it back."
                    .into(),
            )),
            _ => {
                return Err(ScuttleError::Refused(
                    "That item has already left quarantine.".into(),
                ))
            }
        }
        // The stored path must be inside a drawer. A record pointing
        // anywhere else is not something to act on.
        let drawer = self.connected_drawer_of(&record.stored_path)?;
        if !record.stored_path.exists() {
            return Err(ScuttleError::Stale(
                "The quarantined copy is no longer there. Nothing to restore.".into(),
            ));
        }

        if record.mode != RecordMode::Whole {
            let done = self.restore_contents(&record, now_unix, &Ctl::none())?;
            return Ok(RestoreOutcome {
                path: record.original_path.clone(),
                renamed: done.renamed > 0,
                restored: done.restored,
                remaining: done.remaining,
                failed: done.issues.into_groups(),
            });
        }

        self.check_destination(&record.original_path, record.category)?;

        // The Drawer promises to give back what it was given. When it kept a
        // fingerprint of the contents, it checks them before handing anything
        // back; a copy that no longer matches stays where it is, flagged.
        if let Some(expected) = &record.content_hash {
            if record.stored_path.is_file() {
                match hash_file(&record.stored_path) {
                    Ok(actual) if &actual == expected => {}
                    Ok(_) => {
                        let _ = self.store.set_attention(id, true);
                        return Err(ScuttleError::Refused(
                            "The copy in quarantine is not the same as what went in, so Scuttle \
                             has not restored it. It is still in quarantine; open the \
                             quarantine folder to look at it."
                                .into(),
                        ));
                    }
                    Err(e) => return Err(ScuttleError::Io(e)),
                }
            }
        }

        if let Some(parent) = record.original_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        // Marked before anything moves, so an interruption is recognisable.
        self.store.set_quarantine_restoring(id)?;
        let (destination, renamed) = match restore_into(&record.stored_path, &record.original_path)
        {
            Ok(placed) => placed,
            Err(err) => {
                // Nothing moved: it is still held.
                let _ = self.store.set_record_status(id, QuarantineStatus::Held);
                return Err(err);
            }
        };
        // Drop the emptied cell, and only ever a cell: a malformed record can
        // have its stored path directly in the drawer.
        if let Some(cell) = record.stored_path.parent() {
            if safety::paths::is_strictly_within(cell, &drawer) {
                contents::remove_empty_cell(cell);
            }
        }

        self.store
            .set_quarantine_status(id, QuarantineStatus::Restored, now_unix)?;
        self.log(
            now_unix,
            "restore",
            &record,
            if renamed {
                "restored beside an existing file"
            } else {
                "restored"
            },
        );

        Ok(RestoreOutcome {
            path: destination,
            renamed,
            restored: 1,
            remaining: 0,
            failed: Vec::new(),
        })
    }

    /// Remove something permanently because somebody asked for it, and say how
    /// much room that made.
    pub fn purge(&self, id: &str, now_unix: i64) -> Result<u64> {
        self.remove(id, now_unix, "removed permanently")
    }

    /// The only operation in Scuttle that destroys data. `done` is what the
    /// history says about it.
    fn remove(&self, id: &str, now_unix: i64, done: &str) -> Result<u64> {
        let record = self.store.quarantine_record(id)?;
        if record.status == QuarantineStatus::Removed {
            return Ok(0);
        }
        match record.status {
            QuarantineStatus::Held | QuarantineStatus::Removing => {}
            QuarantineStatus::Moving | QuarantineStatus::Restoring => {
                return Err(ScuttleError::Refused(
                    "That item is still being moved. Try again in a moment.".into(),
                ))
            }
            // Put back in the meantime, for one.
            _ => {
                return Err(ScuttleError::Refused(
                    "That is no longer in quarantine.".into(),
                ))
            }
        }
        let drawer = self.connected_drawer_of(&record.stored_path)?;
        let cell = record
            .stored_path
            .parent()
            .filter(|p| safety::paths::is_strictly_within(p, &drawer))
            .ok_or_else(|| ScuttleError::Refused("Malformed quarantine record.".into()))?;

        let (held, mounted) = on_disk(&record.stored_path);
        if mounted {
            // Deleting a folder deletes what is in it, whichever drive that
            // is on.
            return Err(ScuttleError::Refused(
                "A drive is mounted inside this folder. Eject it first, then try again.".into(),
            ));
        }
        if fsx::identity_of(cell).is_ok() {
            // Said first: what is only half there must never look whole.
            self.store
                .set_record_status(id, QuarantineStatus::Removing)?;
            if let Err(error) = remove_for_good(cell) {
                let (left, _) = on_disk(&record.stored_path);
                self.store.settle_record(
                    id,
                    QuarantineStatus::Removing,
                    left,
                    record.item_count,
                    record.attention,
                    None,
                )?;
                let part = QuarantineRecord {
                    size: held.saturating_sub(left),
                    ..record
                };
                self.log(now_unix, "remove", &part, "partly removed");
                return Err(ScuttleError::Refused(format!(
                    "Some of it would not go ({error}). What is left is still in quarantine."
                )));
            }
        }

        self.store
            .set_quarantine_status(id, QuarantineStatus::Removed, now_unix)?;
        self.log(
            now_unix,
            "remove",
            &QuarantineRecord {
                size: held,
                ..record
            },
            done,
        );
        Ok(held)
    }

    /// Purge anything past its retention window. Returns how many went.
    ///
    /// `turn` is asked for before each one and held while it goes, so somebody
    /// who wants something in the meantime waits for one item at most. `None`
    /// means it is somebody else's turn; the rest can wait for another day.
    pub fn sweep_expired<T>(&self, now_unix: i64, turn: impl Fn() -> Option<T>) -> Result<usize> {
        let expired = self.store.expired_quarantine(now_unix)?;
        let mut removed = 0;
        for record in expired {
            let Some(_turn) = turn() else {
                break;
            };
            // One failure must not stop the sweep.
            if self.remove(&record.id, now_unix, "expired").is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Permanently remove some of what is held. `told` hears after each one
    /// how many are dealt with and how much room that made.
    pub fn purge_these(
        &self,
        records: Vec<QuarantineRecord>,
        now_unix: i64,
        told: &dyn Fn(usize, u64),
    ) -> Result<PurgeOutcome> {
        let several = records.len() > 1;
        let mut outcome = PurgeOutcome::default();
        for (index, record) in records.into_iter().enumerate() {
            // Something an interrupted move could not settle is left for a
            // person to look at one by one, never swept away with the rest.
            let removed = if record.attention && several {
                Err(ScuttleError::Refused(
                    "Flagged after an interruption. Look at it on its own first.".into(),
                ))
            } else {
                self.purge(&record.id, now_unix)
            };
            match removed {
                Ok(bytes) => {
                    outcome.removed += 1;
                    outcome.bytes += bytes;
                }
                Err(error) => outcome.failed.push(PurgeFailure {
                    display_name: record.display_name,
                    reason: error.to_string(),
                }),
            }
            told(index + 1, outcome.bytes);
        }
        Ok(outcome)
    }

    /// Everything held, and whether the drive it is on is here.
    pub fn listing(&self) -> Result<Vec<(QuarantineRecord, bool)>> {
        let mut here: std::collections::HashMap<PathBuf, bool> = Default::default();
        Ok(self
            .store
            .held_quarantine()?
            .into_iter()
            .map(|record| {
                let connected = self.drawer_of(&record.stored_path).is_ok_and(|drawer| {
                    *here
                        .entry(drawer)
                        .or_insert_with_key(|drawer| self.is_connected(drawer))
                });
                (record, connected)
            })
            .collect())
    }

    fn log(&self, now_unix: i64, action: &str, record: &QuarantineRecord, outcome: &str) {
        let _ = self.store.record_history(&HistoryEntry {
            id: uuid::Uuid::new_v4().to_string(),
            action: action.to_string(),
            display_name: record.display_name.clone(),
            category: record.category,
            size: record.size,
            at_unix: now_unix,
            outcome: outcome.to_string(),
            session_id: self.session.clone(),
            item_id: Some(record.id.clone()),
            project: record
                .details
                .origin
                .as_ref()
                .map(|origin| origin.name.clone()),
        });
    }
}

/// The room something in the Drawer takes, and would give back; and whether
/// another drive is mounted somewhere in it.
fn on_disk(stored: &Path) -> (u64, bool) {
    match std::fs::symlink_metadata(stored) {
        Ok(meta) if meta.is_dir() => {
            // Without rules, a mounted drive is all that can be guarded.
            let table = ProtectedPaths::without_rules();
            let tree = measure::measure(stored, &table, Effort::Foreground, &|| false);
            let mounted = tree.guarded("").next().is_some();
            (tree.total().reclaimable, mounted)
        }
        Ok(meta) => (measure::file_totals(stored, &meta).reclaimable, false),
        Err(_) => (0, false),
    }
}

/// Delete a cell with everything in it. The standard library does this without
/// ever following a link, also when something is swapped underneath it.
fn remove_for_good(cell: &Path) -> std::io::Result<()> {
    let first = std::fs::remove_dir_all(cell);
    #[cfg(unix)]
    if first
        .as_ref()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
    {
        // Some tools write folders nobody may change, so that nobody does.
        // They are in the Drawer now, and somebody asked for them to go.
        use std::os::unix::fs::PermissionsExt;
        for folder in walkdir::WalkDir::new(cell)
            .follow_links(false)
            .into_iter()
            .filter_map(std::result::Result::ok)
            .filter(|entry| entry.file_type().is_dir())
        {
            if let Ok(meta) = std::fs::symlink_metadata(folder.path()) {
                let mode = meta.permissions().mode();
                if mode & 0o700 != 0o700 {
                    let _ = std::fs::set_permissions(
                        folder.path(),
                        std::fs::Permissions::from_mode(mode | 0o700),
                    );
                }
            }
        }
        return std::fs::remove_dir_all(cell);
    }
    first
}

/// Whether the Drawer must hold on to an item until a person removes it.
///
/// Only something rebuildable or re-downloadable, moved without any caution to
/// accept, may expire on its own. Anything a person moved past a caution —
/// their own files, an application's data, an application — stays until they
/// say otherwise, so a risky move they chose never quietly becomes permanent.
pub fn keeps(assessment: &crate::safety::assess::Assessment) -> bool {
    !(assessment.impact.may_expire() && assessment.cautions.is_empty())
}

/// The name to try for a restore. Attempt 0 is the original path itself;
/// `report.pdf` then becomes `report (restored).pdf`, `report (restored 2).pdf`
/// and so on. This only proposes names; that nothing is overwritten is
/// guaranteed by the no-replace publish that uses them.
pub(crate) fn restored_name(original: &Path, attempt: u32) -> PathBuf {
    if attempt == 0 {
        return original.to_path_buf();
    }
    let parent = original.parent().unwrap_or(Path::new("."));
    let stem = original
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "restored".into());
    let extension = original
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let suffix = if attempt == 1 {
        " (restored)".to_string()
    } else {
        format!(" (restored {attempt})")
    };
    parent.join(format!("{stem}{suffix}{extension}"))
}

/// Put `stored` back at `original`, or beside it if something has arrived
/// there in the meantime. Never overwrites: each candidate name is published
/// with a rename that fails if the name is taken, and a collision — including
/// one that appears between choosing the name and using it — moves on to the
/// next name.
fn restore_into(stored: &Path, original: &Path) -> Result<(PathBuf, bool)> {
    for attempt in 0..1000 {
        let candidate = restored_name(original, attempt);
        match transfer::move_entry(stored, &candidate, &Ctl::none()) {
            Ok(_) => return Ok((candidate, attempt > 0)),
            Err(failure) if failure.kind == FailureKind::Collision => continue,
            Err(failure) => return Err(failure.into()),
        }
    }
    // Pathological, but never overwrite.
    let candidate = original.with_file_name(format!(
        "{} (restored {})",
        original
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        uuid::Uuid::new_v4()
    ));
    transfer::move_entry(stored, &candidate, &Ctl::none())
        .map(|_| (candidate, true))
        .map_err(Into::into)
}

pub(crate) fn write_manifest(
    cell: &Path,
    record: &QuarantineRecord,
    state: &str,
    pieces: Vec<(String, u64)>,
) {
    let manifest = Manifest {
        id: record.id.clone(),
        original_path: record.original_path.to_string_lossy().into_owned(),
        display_name: record.display_name.clone(),
        quarantined_unix: record.quarantined_unix,
        expires_unix: record.expires_unix,
        size: record.size,
        reasons: record.evidence.iter().map(|e| e.summary.clone()).collect(),
        mode: record.mode,
        state: state.to_string(),
        pieces,
        record: Some(record.clone()),
    };
    if let Ok(json) = serde_json::to_string_pretty(&manifest) {
        let _ = std::fs::write(cell.join(MANIFEST), json);
    }
}

/// The record a cell was given, and the pieces that went into it, if its note
/// is there, complete and about this very cell.
fn recorded_in(cell: &Path) -> Option<(QuarantineRecord, Vec<(String, u64)>)> {
    let note = std::fs::read(cell.join(MANIFEST)).ok()?;
    let manifest: Manifest = serde_json::from_slice(&note).ok()?;
    let mut record = manifest.record?;
    if cell.file_name()?.to_str()? != record.id
        || !crate::safety::paths::is_strictly_within(&record.stored_path, cell)
    {
        return None;
    }
    record.status = match manifest.state.as_str() {
        "held" => QuarantineStatus::Held,
        _ => QuarantineStatus::Moving,
    };
    // The scan it came from is gone.
    record.finding_id = None;
    // And so is what was agreed on about it, so only a person removes it now.
    record.keep = true;
    Some((record, manifest.pieces))
}

#[cfg(test)]
mod contents_tests;
#[cfg(test)]
mod drawers_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evidence::{ev, EvidenceKind};
    use crate::model::*;
    use crate::safety::ProtectedPaths;
    use std::fs;

    struct Fixture {
        _tmp: tempfile::TempDir,
        home: PathBuf,
        roots: Vec<PathBuf>,
        protected: ProtectedPaths,
        store: Arc<Store>,
        quarantine: Quarantine,
    }

    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home/rummager");
        fs::create_dir_all(home.join("Downloads")).unwrap();
        let protected = ProtectedPaths::for_home(&home);
        let store = Arc::new(Store::in_memory().unwrap());
        let quarantine = Quarantine::new(home.join(".scuttle/quarantine"), Arc::clone(&store), 14);
        Fixture {
            _tmp: tmp,
            roots: vec![home.clone()],
            home,
            protected,
            store,
            quarantine,
        }
    }

    impl Fixture {
        fn ctx(&self) -> ActionContext<'_> {
            ActionContext {
                protected: &self.protected,
                allowed_roots: &self.roots,
                build_folders: &[],
                // File mechanics, not policy: a person's choice with every
                // caution accepted. Policy has its own tests, in
                // `safety::validate`.
                bidding: crate::safety::Bidding::User,
                acknowledged: &crate::safety::assess::CautionKind::ALL,
                installs: &crate::platform::installations::NO_INSTALL_AREAS,
                platform: None,
                cancel: None,
                glance: None,
            }
        }

        fn file(&self, rel: &str, contents: &str) -> PathBuf {
            let path = self.home.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, contents).unwrap();
            path
        }

        fn candidate(&self, path: &Path) -> CleanupCandidate {
            let fingerprint = safety::observe(path).unwrap();
            CleanupCandidate {
                id: "f1".into(),
                detector: "installers".into(),
                category: Category::Installers,
                target_kind: if fingerprint.is_dir {
                    TargetKind::Directory
                } else {
                    TargetKind::File
                },
                path: path.to_path_buf(),
                display_name: path.file_name().unwrap().to_string_lossy().into_owned(),
                associated_app: None,
                size: fingerprint.size,
                group_bytes: fingerprint.size,
                confidence: Confidence::High,
                risk: Risk::Low,
                recommended_action: RecommendedAction::Quarantine,
                evidence: vec![ev(EvidenceKind::InstallerFormat { ext: "dmg".into() })],
                remark: None,
                modified_unix: fingerprint.modified_unix,
                accessed_unix: None,
                created_unix: None,
                group: vec![],
                fingerprint,
                assessment: Default::default(),
                details: Default::default(),
                within: None,
                kept_inside: Vec::new(),
            }
        }
    }

    #[test]
    fn holding_moves_the_file_and_leaves_a_record() {
        let f = fixture();
        let path = f.file("Downloads/Chrome.dmg", "installer bytes");
        let candidate = f.candidate(&path);

        let record = f.quarantine.hold(&candidate, &f.ctx(), 1000).unwrap();

        assert!(!path.exists(), "the original should have moved");
        assert!(
            record.stored_path.exists(),
            "the copy should be in the drawer"
        );
        assert_eq!(
            fs::read_to_string(&record.stored_path).unwrap(),
            "installer bytes"
        );
        assert_eq!(record.original_path, path);
        assert_eq!(record.expires_unix, 1000 + 14 * 86_400);
        assert_eq!(f.store.held_quarantine().unwrap().len(), 1);
    }

    #[test]
    fn holding_writes_a_readable_manifest_beside_the_item() {
        let f = fixture();
        let path = f.file("Downloads/Chrome.dmg", "bytes");
        let record = f
            .quarantine
            .hold(&f.candidate(&path), &f.ctx(), 1000)
            .unwrap();

        let manifest = record
            .stored_path
            .parent()
            .unwrap()
            .join("scuttle-manifest.json");
        let text = fs::read_to_string(manifest).unwrap();
        assert!(text.contains("Chrome.dmg"));
        assert!(
            text.contains("installer package"),
            "the reasons should be legible: {text}"
        );
    }

    #[test]
    fn a_protected_path_is_refused_and_stays_exactly_where_it_is() {
        let f = fixture();
        let key = f.file(".ssh/id_ed25519", "PRIVATE KEY");
        let mut candidate = f.candidate(&key);
        candidate.category = Category::Oddments;

        let err = f.quarantine.hold(&candidate, &f.ctx(), 1000).unwrap_err();
        assert_eq!(err.code(), "refused");
        assert!(key.exists(), "a refused hold must not move anything");
        assert!(f.store.held_quarantine().unwrap().is_empty());
    }

    #[test]
    fn a_stale_finding_is_refused_and_nothing_moves() {
        let f = fixture();
        let path = f.file("Downloads/Chrome.dmg", "bytes");
        let candidate = f.candidate(&path);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        fs::write(&path, "different bytes entirely").unwrap();

        let err = f.quarantine.hold(&candidate, &f.ctx(), 1000).unwrap_err();
        assert_eq!(err.code(), "stale");
        assert!(path.exists());
    }

    #[test]
    fn restoring_puts_it_back_exactly_where_it_was() {
        let f = fixture();
        let path = f.file("Downloads/Chrome.dmg", "installer bytes");
        let record = f
            .quarantine
            .hold(&f.candidate(&path), &f.ctx(), 1000)
            .unwrap();

        let outcome = f.quarantine.restore(&record.id, 2000).unwrap();
        assert_eq!(outcome.path, path);
        assert!(!outcome.renamed);
        assert_eq!(fs::read_to_string(&path).unwrap(), "installer bytes");
        assert!(f.store.held_quarantine().unwrap().is_empty());
    }

    #[test]
    fn restoring_deletes_nothing_but_its_own_note() {
        let f = fixture();
        let path = f.file("Downloads/Chrome.dmg", "bytes");
        let hold = || {
            let candidate = f.candidate(&path);
            let record = f.quarantine.hold(&candidate, &f.ctx(), 1000).unwrap();
            let cell = record.stored_path.parent().unwrap().to_path_buf();
            (record.id, cell)
        };
        let (id, cell) = hold();
        f.quarantine.restore(&id, 2000).unwrap();
        assert!(!cell.exists());

        let (id, cell) = hold();
        fs::write(cell.join("mine.txt"), "put here by hand").unwrap();
        f.quarantine.restore(&id, 2000).unwrap();
        assert!(path.exists());
        let left: Vec<_> = fs::read_dir(&cell)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["mine.txt"]);
    }

    #[test]
    fn restoring_never_overwrites_something_that_arrived_in_the_meantime() {
        // The most dangerous moment in the whole flow.
        let f = fixture();
        let path = f.file("Downloads/report.pdf", "the original");
        let record = f
            .quarantine
            .hold(&f.candidate(&path), &f.ctx(), 1000)
            .unwrap();

        fs::write(&path, "something new and important").unwrap();

        let outcome = f.quarantine.restore(&record.id, 2000).unwrap();
        assert!(outcome.renamed);
        assert_ne!(outcome.path, path);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "something new and important",
            "the newer file must survive untouched"
        );
        assert_eq!(fs::read_to_string(&outcome.path).unwrap(), "the original");
        assert!(outcome.path.to_string_lossy().contains("(restored)"));
    }

    #[test]
    fn restoring_recreates_a_parent_folder_that_has_since_been_deleted() {
        let f = fixture();
        let path = f.file("Downloads/nested/Chrome.dmg", "bytes");
        let record = f
            .quarantine
            .hold(&f.candidate(&path), &f.ctx(), 1000)
            .unwrap();
        fs::remove_dir_all(f.home.join("Downloads/nested")).unwrap();

        let outcome = f.quarantine.restore(&record.id, 2000).unwrap();
        assert!(outcome.path.exists());
    }

    #[test]
    fn restoring_twice_is_refused_rather_than_duplicating() {
        let f = fixture();
        let path = f.file("Downloads/Chrome.dmg", "bytes");
        let record = f
            .quarantine
            .hold(&f.candidate(&path), &f.ctx(), 1000)
            .unwrap();
        f.quarantine.restore(&record.id, 2000).unwrap();

        let err = f.quarantine.restore(&record.id, 3000).unwrap_err();
        assert_eq!(err.code(), "refused");
    }

    #[test]
    fn purging_removes_the_item_and_its_cell() {
        let f = fixture();
        let path = f.file("Downloads/Chrome.dmg", "bytes");
        let record = f
            .quarantine
            .hold(&f.candidate(&path), &f.ctx(), 1000)
            .unwrap();
        let cell = record.stored_path.parent().unwrap().to_path_buf();

        f.quarantine.purge(&record.id, 2000).unwrap();
        assert!(!cell.exists());
        assert_eq!(
            f.store.quarantine_record(&record.id).unwrap().status,
            QuarantineStatus::Removed
        );
    }

    #[test]
    fn a_record_pointing_outside_the_drawer_is_refused() {
        // Defence against a corrupted or tampered-with database.
        let f = fixture();
        let elsewhere = f.file("Downloads/precious.txt", "do not delete me");
        f.store
            .insert_quarantine(&QuarantineRecord {
                id: "forged".into(),
                finding_id: None,
                original_path: "/tmp/whatever".into(),
                stored_path: elsewhere.clone(),
                display_name: "precious.txt".into(),
                category: Category::Oddments,
                size: 1,
                content_hash: None,
                evidence: vec![],
                quarantined_unix: 0,
                expires_unix: 0,
                status: QuarantineStatus::Held,
                resolved_unix: None,
                mode: crate::storage::RecordMode::Whole,
                item_count: 1,
                attention: false,
                keep: false,
                details: Default::default(),
            })
            .unwrap();

        assert_eq!(
            f.quarantine.purge("forged", 1).unwrap_err().code(),
            "refused"
        );
        assert_eq!(
            f.quarantine.restore("forged", 1).unwrap_err().code(),
            "refused"
        );
        assert!(
            elsewhere.exists(),
            "a forged record must not reach real files"
        );
    }

    #[test]
    fn a_whole_directory_can_be_held_and_restored() {
        let f = fixture();
        let dir = f.home.join("Library/Application Support/com.dead.app");
        fs::create_dir_all(dir.join("Cache")).unwrap();
        fs::write(dir.join("Cache/a.bin"), "aaa").unwrap();
        fs::write(dir.join("Cache/b.bin"), "bbb").unwrap();

        let mut candidate = f.candidate(&dir);
        candidate.category = Category::Ghosts;
        let record = f.quarantine.hold(&candidate, &f.ctx(), 1000).unwrap();
        assert!(!dir.exists());

        f.quarantine.restore(&record.id, 2000).unwrap();
        assert_eq!(fs::read_to_string(dir.join("Cache/a.bin")).unwrap(), "aaa");
        assert_eq!(fs::read_to_string(dir.join("Cache/b.bin")).unwrap(), "bbb");
    }

    #[test]
    fn the_sweep_removes_only_what_has_actually_expired() {
        let f = fixture();
        let old = f.file("Downloads/old.dmg", "old");
        let new = f.file("Downloads/new.dmg", "new");
        // Old downloads: re-downloadable, nothing to acknowledge, so they are
        // the kind of thing the Drawer may let go of on its own.
        backdate(&old, 400);
        backdate(&new, 400);

        let mut first = f.candidate(&old);
        first.id = "f1".into();
        let held_old = f.quarantine.hold(&first, &f.ctx(), 0).unwrap();

        let mut second = f.candidate(&new);
        second.id = "f2".into();
        let held_new = f.quarantine.hold(&second, &f.ctx(), 1_000_000).unwrap();

        // Just past the first item's window, nowhere near the second's.
        let removed = f
            .quarantine
            .sweep_expired(15 * 86_400, || Some(()))
            .unwrap();
        assert_eq!(removed, 1);
        assert_eq!(
            f.store.quarantine_record(&held_old.id).unwrap().status,
            QuarantineStatus::Removed
        );
        assert_eq!(
            f.store.quarantine_record(&held_new.id).unwrap().status,
            QuarantineStatus::Held
        );
        // Nobody asked for this one to go, and the history says so.
        f.quarantine.purge(&held_new.id, 15 * 86_400).unwrap();
        let said = |name: &str| {
            let all = f.store.history(10).unwrap();
            let last = |e: &HistoryEntry| e.display_name == name && e.action == "remove";
            all.into_iter().find(last).unwrap().outcome
        };
        assert_eq!(said("old.dmg"), "expired");
        assert_eq!(said("new.dmg"), "removed permanently");
    }

    fn backdate(path: &Path, days: u64) {
        let when = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_times(
            std::fs::FileTimes::new()
                .set_modified(when)
                .set_accessed(when),
        )
        .unwrap();
    }

    #[test]
    fn a_move_past_a_caution_never_expires_on_its_own() {
        let f = fixture();
        // Edited today: a person moved it knowing that.
        let fresh = f.file("Downloads/draft.dmg", "draft");
        let held = f
            .quarantine
            .hold(&f.candidate(&fresh), &f.ctx(), 0)
            .unwrap();
        assert!(held.keep);

        // A personal file, however old, is not Scuttle's to throw away later.
        let photo = f.file("Pictures/old.jpg", "photo");
        backdate(&photo, 900);
        let mut c = f.candidate(&photo);
        c.id = "f2".into();
        c.category = Category::HeavyStrays;
        let held_photo = f.quarantine.hold(&c, &f.ctx(), 0).unwrap();
        assert!(held_photo.keep);

        let removed = f
            .quarantine
            .sweep_expired(10_000 * 86_400, || Some(()))
            .unwrap();
        assert_eq!(removed, 0);
        assert!(held.stored_path.exists());
        assert!(held_photo.stored_path.exists());
    }

    #[test]
    fn a_restore_does_not_follow_a_link_planted_where_the_item_came_from() {
        let f = fixture();
        let file = f.file("Downloads/sub/thing.dmg", "bytes");
        let record = f.quarantine.hold(&f.candidate(&file), &f.ctx(), 0).unwrap();

        // While it was in the Drawer, its folder became a link to somewhere
        // else entirely.
        let elsewhere = f.home.join("Elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::remove_dir(f.home.join("Downloads/sub")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&elsewhere, f.home.join("Downloads/sub")).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(&elsewhere, f.home.join("Downloads/sub")).unwrap();

        let error = f.quarantine.restore(&record.id, 10).unwrap_err();
        assert_eq!(error.code(), "refused");
        assert!(record.stored_path.exists(), "still safe in quarantine");
        assert!(!elsewhere.join("thing.dmg").exists());
    }

    #[test]
    fn a_drawer_copy_that_changed_is_not_handed_back_as_if_it_had_not() {
        let f = fixture();
        let file = f.file("Downloads/thing.dmg", "original bytes");
        let record = f.quarantine.hold(&f.candidate(&file), &f.ctx(), 0).unwrap();
        std::fs::write(&record.stored_path, "tampered bytes").unwrap();

        let error = f.quarantine.restore(&record.id, 10).unwrap_err();
        assert_eq!(error.code(), "refused");
        assert!(!file.exists(), "nothing was put back");
        assert!(f.store.quarantine_record(&record.id).unwrap().attention);
    }

    #[test]
    fn the_drawer_records_what_it_actually_holds_not_what_the_finding_was_worth() {
        // A group finding's `size` covers every redundant member of the group,
        // but holding one moves a single file. Recording the finding's size
        // made the drawer overstate itself, and "empty the drawer to free X"
        // is a promise that has to be keepable.
        let f = fixture();
        let path = f.file("Pictures/shot-1.png", "twelve bytes");
        let mut candidate = f.candidate(&path);
        candidate.category = Category::Screenshots;
        candidate.group = vec![
            GroupMember {
                path: path.clone(),
                size: 12,
                modified_unix: None,
                suggested_keep: false,
            },
            GroupMember {
                path: f.home.join("Pictures/shot-2.png"),
                size: 400,
                modified_unix: None,
                suggested_keep: true,
            },
        ];
        // What the whole burst is worth, far more than the one file moving.
        candidate.size = 412;

        let record = f.quarantine.hold(&candidate, &f.ctx(), 1000).unwrap();

        assert_eq!(
            record.size,
            "twelve bytes".len() as u64,
            "the drawer holds one file and must say so"
        );
    }

    #[test]
    fn a_directory_still_reports_its_measured_size() {
        // The other side of the same rule: `observe` does not walk a
        // directory, so its observed size is zero and the measured size from
        // the scan is the only real figure there is.
        let f = fixture();
        f.file("Library/Caches/thing/a.bin", "aaaa");
        let dir = f.home.join("Library/Caches/thing");
        let mut candidate = f.candidate(&dir);
        candidate.size = 4096;

        let record = f.quarantine.hold(&candidate, &f.ctx(), 1000).unwrap();
        assert_eq!(record.size, 4096, "a directory keeps its measured size");
    }

    #[test]
    fn a_file_keeps_its_hash_so_a_restore_can_be_verified() {
        let f = fixture();
        let path = f.file("Downloads/Chrome.dmg", "installer bytes");
        let record = f
            .quarantine
            .hold(&f.candidate(&path), &f.ctx(), 1000)
            .unwrap();
        assert!(record.content_hash.is_some());

        f.quarantine.restore(&record.id, 2000).unwrap();
        assert_eq!(hash_file(&path).ok(), record.content_hash);
    }

    #[test]
    fn restore_names_are_proposed_in_order_and_the_first_is_the_original() {
        let original = Path::new("/somewhere/report.pdf");
        assert_eq!(restored_name(original, 0), original);
        assert!(restored_name(original, 1)
            .to_string_lossy()
            .ends_with("report (restored).pdf"));
        assert!(restored_name(original, 2)
            .to_string_lossy()
            .ends_with("report (restored 2).pdf"));
    }

    #[test]
    fn restoring_skips_every_taken_name_and_touches_none_of_them() {
        let tmp = tempfile::tempdir().unwrap();
        let original = tmp.path().join("report.pdf");
        fs::write(&original, "a").unwrap();
        fs::write(tmp.path().join("report (restored).pdf"), "b").unwrap();
        let stored = tmp.path().join("held.pdf");
        fs::write(&stored, "held").unwrap();

        let (destination, renamed) = restore_into(&stored, &original).unwrap();
        assert!(renamed);
        assert!(destination
            .to_string_lossy()
            .ends_with("report (restored 2).pdf"));
        assert_eq!(fs::read_to_string(&original).unwrap(), "a");
        assert_eq!(
            fs::read_to_string(tmp.path().join("report (restored).pdf")).unwrap(),
            "b"
        );
        assert_eq!(fs::read_to_string(&destination).unwrap(), "held");
    }

    #[test]
    #[cfg(unix)]
    fn a_move_that_cannot_finish_leaves_nothing_behind() {
        // The copy-then-remove fallback is the half of `move_across` that can
        // stop in the middle: on Windows a file another process holds open
        // copies perfectly well and then refuses to be deleted. A read-only
        // parent directory reproduces that shape here — the source can be
        // read but neither renamed nor removed.
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let locked = tmp.path().join("locked");
        fs::create_dir_all(&locked).unwrap();
        let source = locked.join("held.bin");
        fs::write(&source, "the only copy").unwrap();
        let destination = tmp.path().join("moved.bin");

        let original = fs::metadata(&locked).unwrap().permissions();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();

        let outcome = transfer::move_entry(&source, &destination, &Ctl::none());

        fs::set_permissions(&locked, original).unwrap();

        assert!(outcome.is_err(), "a move that cannot complete must say so");
        assert!(
            !destination.exists(),
            "the half-written copy must be cleaned up, not left as a duplicate"
        );
        assert_eq!(
            fs::read_to_string(&source).unwrap(),
            "the only copy",
            "the source must survive a failed move intact"
        );
    }

    #[test]
    fn a_record_pointing_at_the_drawer_root_does_not_take_the_drawer_with_it() {
        // Every real record stores its item one cell deep. A record that does
        // not — a corrupted row, a hand-edited database — must not turn a
        // single restore into an emptied drawer.
        let f = fixture();
        let root = f.quarantine.root().to_path_buf();
        fs::create_dir_all(&root).unwrap();
        let stray = root.join("stray.txt");
        fs::write(&stray, "one restore").unwrap();
        let neighbour_cell = root.join("11111111-1111-1111-1111-111111111111");
        fs::create_dir_all(&neighbour_cell).unwrap();
        fs::write(neighbour_cell.join("someone-elses.bin"), "still held").unwrap();

        f.store
            .insert_quarantine(&QuarantineRecord {
                id: "shallow".into(),
                finding_id: None,
                original_path: f.home.join("Downloads/stray.txt"),
                stored_path: stray,
                display_name: "stray.txt".into(),
                category: Category::Oddments,
                size: 11,
                content_hash: None,
                evidence: vec![],
                quarantined_unix: 0,
                expires_unix: 0,
                status: QuarantineStatus::Held,
                resolved_unix: None,
                mode: crate::storage::RecordMode::Whole,
                item_count: 1,
                attention: false,
                keep: false,
                details: Default::default(),
            })
            .unwrap();

        f.quarantine.restore("shallow", 2000).unwrap();

        assert!(root.is_dir(), "the drawer itself must still be there");
        assert_eq!(
            fs::read_to_string(neighbour_cell.join("someone-elses.bin")).unwrap(),
            "still held",
            "restoring one item must not disturb another"
        );
    }
}
