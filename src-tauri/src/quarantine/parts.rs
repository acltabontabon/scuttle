//! Moving pieces of a folder that itself stays where it is.
//!
//! What a build left over lies between what the next one still needs, so the
//! finding is a list of pieces: files, and folders that go as a whole. They
//! are checked together, as one finding, and then moved one after another into
//! one record. The checkpoint, and what happens after a crash, are the same as
//! for the files of a shared folder; see [`super::contents`].

use std::path::Path;

use super::contents::{ContentsOutcome, MoveObserver};
use super::fsx::{EntryKind, PinnedDir, Source};
use super::transfer::{self, Ctl, FailureKind, FsFailure, IssueLog, Phase, Tally};
use super::{contents, write_manifest, Quarantine};
use crate::model::{CleanupCandidate, Part, TargetKind};
use crate::safety::{self, paths, ActionContext};
use crate::storage::{journal, RecordMode};
use crate::{Result, ScuttleError};

/// Pieces checkpointed, moved and settled together.
const BATCH: usize = 256;

impl Quarantine {
    /// Move every piece of a set into the Drawer. A piece that will not go
    /// stays where it is and is accounted for; the others still go.
    pub fn hold_parts(
        &self,
        candidate: &CleanupCandidate,
        ctx: &ActionContext<'_>,
        now_unix: i64,
        ctl: &Ctl<'_>,
        observer: &dyn MoveObserver,
    ) -> Result<ContentsOutcome> {
        let target = safety::authorize(candidate, ctx)?;
        if target.kind != TargetKind::Set {
            return Err(ScuttleError::Internal("that is not a set of pieces".into()));
        }
        let base = &target.path;
        let pinned = PinnedDir::open(base)
            .map_err(|e| FsFailure::from_io(&e, Phase::Check, candidate.display_name.clone()))?;

        let drawer = self.drawer_for(base)?;
        let mut record = self.record_for(candidate, base, &target.assessment, &drawer, now_unix)?;
        record.mode = RecordMode::Parts;
        let stored = record.stored_path.clone();
        let cell = drawer.join(&record.id);
        std::fs::create_dir_all(&stored)?;
        let going = candidate.details.parts.iter();
        let going = going.map(|part| (part.rel.clone(), part.size)).collect();
        write_manifest(&cell, &record, "moving", going);
        if let Err(error) = self.store.insert_quarantine(&record) {
            contents::remove_empty_cell(&cell);
            return Err(error);
        }

        let pieces = &candidate.details.parts;
        let mut tally = Tally::default();
        let mut issues = IssueLog::default();
        let mut cancelled = false;
        let mut unmoved = 0u64;
        let worked: Result<()> = (|| {
            for batch in pieces.chunks(BATCH) {
                let intent: Vec<(String, u64)> =
                    batch.iter().map(|p| (p.rel.clone(), p.size)).collect();
                self.store.journal_add(&record.id, &intent)?;
                let mut done = Vec::new();
                let mut dropped = Vec::new();
                for piece in batch {
                    cancelled = cancelled || ctl.cancelled();
                    let moved = if cancelled {
                        Err(FsFailure::new(
                            FailureKind::Cancelled,
                            Phase::Prepare,
                            &piece.rel,
                        ))
                    } else {
                        move_piece(piece, &pinned, &stored, ctl)
                    };
                    match moved {
                        Ok(()) => {
                            tally.processed += 1;
                            tally.moved += 1;
                            tally.moved_bytes += piece.size;
                            done.push((piece.rel.clone(), journal::DONE));
                        }
                        Err(failure) => {
                            if failure.kind == FailureKind::Cancelled {
                                cancelled = true;
                            } else {
                                tally.record_failure(&failure);
                                issues.add(&failure);
                            }
                            unmoved += 1;
                            dropped.push(piece.rel.clone());
                        }
                    }
                    observer.tally(&tally);
                }
                self.store.journal_set(&record.id, &done)?;
                self.store.journal_remove(&record.id, &dropped)?;
            }
            Ok(())
        })();

        observer.settling();
        // If the checkpoint itself failed, the record stays as it is and the
        // next start works out what happened.
        worked?;
        let held = self.settle_moved(&mut record, &cell, now_unix)?;
        // While pieces are left, so is the finding; the caller has another
        // look at what it says now.
        if held && unmoved == 0 {
            let _ = self.store.set_aside(&candidate.id, &record.id);
        }
        Ok(ContentsOutcome {
            record: held.then_some(record),
            tally,
            issues,
            cancelled,
            planned_files: pieces.len() as u64,
            planned_bytes: pieces.iter().map(|p| p.size).sum(),
            unmoved,
        })
    }
}

/// Bring one piece across, reached one step at a time from the pinned folder
/// so that nothing on the way can have become a link.
fn move_piece(
    piece: &Part,
    pinned: &PinnedDir,
    stored: &Path,
    ctl: &Ctl<'_>,
) -> std::result::Result<(), FsFailure> {
    let fail = |kind: FailureKind| FsFailure::new(kind, Phase::Check, piece.rel.clone());
    let trouble = |e: &std::io::Error| FsFailure::from_io(e, Phase::Check, piece.rel.clone());
    // Anything that could not be put back again does not leave.
    if !paths::is_contained_rel(&piece.rel) {
        return Err(fail(FailureKind::Unsafe));
    }
    let steps: Vec<&str> = piece.rel.split('/').collect();
    let Some((name, above)) = steps.split_last() else {
        return Err(fail(FailureKind::Unsafe));
    };
    let mut dir = pinned.try_clone().map_err(|e| trouble(&e))?;
    for step in above {
        dir = dir.child_dir(step).map_err(|e| trouble(&e))?;
    }
    let source = dir.file(name);
    let found = source.identity().map_err(|e| trouble(&e))?;
    match (found.kind, piece.is_dir) {
        (EntryKind::Dir, true) | (EntryKind::File, false) => {}
        (EntryKind::Link, _) => return Err(fail(FailureKind::Unsafe)),
        _ => return Err(fail(FailureKind::Replaced)),
    }

    let destination = above.iter().fold(stored.to_path_buf(), |p, s| p.join(s));
    std::fs::create_dir_all(&destination)
        .map_err(|e| FsFailure::from_io(&e, Phase::Prepare, piece.rel.clone()))?;
    let destination = destination.join(name);
    if piece.is_dir {
        transfer::move_dir_source(&source, &destination, &found, ctl).map(|_| ())
    } else {
        transfer::move_source(&source, &destination, &found, ctl).map(|_| ())
    }
}
