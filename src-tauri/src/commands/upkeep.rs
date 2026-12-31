//! Keeping the list of findings true.
//!
//! A finding describes the disk as a scan saw it. When something goes to the
//! Drawer or comes back, others around it say things that are not so any more:
//! a build that lost its old caches is smaller, and a cache inside a build
//! that went has gone along. Whatever overlaps with such a change is looked at
//! again right away. Otherwise its size would promise space that is in the
//! Drawer already, and choosing it would be refused because it changed.
//!
//! Nothing here moves anything but [`AppState::restore`], which moves things
//! back.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::moves::{needs_newer, refusal_of, still_there, Refusal};
use super::state::{ActionScope, AppState};
use crate::clock::{now_ns, DAY};
use crate::evidence::{ev, EvidenceKind};
use crate::model::{group_footprint, CleanupCandidate, TargetKind};
use crate::quarantine::RestoreOutcome;
use crate::safety::{ActionContext, Bidding};
use crate::scanning::measure::{measure, Effort};
use crate::scanning::{self, snapshot, walk};
use crate::storage::sessions::{Action, Problem};
use crate::{Result, ScuttleError};

/// What just went to the Drawer, or came back from it.
#[derive(Default)]
pub(super) struct Changed {
    /// Every file and folder, with its record in the Drawer.
    paths: HashMap<PathBuf, String>,
    /// Where they were recognised. Anything else that was recognised there
    /// can rest on the same evidence.
    places: Looked,
}

impl Changed {
    pub(super) fn went(&mut self, finding: &CleanupCandidate, record: &str) {
        for path in finding.moving_paths() {
            self.paths.insert(path, record.to_string());
        }
        self.places.extend(place_of(finding));
    }
}

/// Places that were looked at again, and by which recogniser. One look answers
/// for everything that was recognised there.
type Looked = HashSet<(PathBuf, String)>;

/// What became of one thing that was to go back.
#[derive(Debug, Clone, Serialize)]
pub struct PutBack {
    pub id: String,
    /// `None` when none of it could go back; `refusal` says why.
    pub outcome: Option<RestoreOutcome>,
    pub refusal: Option<Refusal>,
}

impl AppState {
    /// Put things back where they came from. They are findings again, and
    /// whatever they were taken out of is as large as it was.
    pub fn restore(&self, ids: &[String]) -> Result<Vec<PutBack>> {
        let mut session = self.begin_session(Action::Restore, None);
        let quarantine = self.quarantine()?.in_session(&session.id);
        let now = super::now_unix();
        let mut problems = Vec::new();
        let mut whole = Vec::new();
        let mut changed = Changed::default();
        let mut all = Vec::new();
        for id in ids {
            let done = self.store().quarantine_record(id).and_then(|record| {
                let outcome = quarantine.restore(id, now)?;
                Ok((record, outcome))
            });
            let (outcome, refusal) = match done {
                Ok((record, outcome)) => {
                    if outcome.restored > 0 {
                        let path = record.original_path.clone();
                        changed.paths.insert(path, id.clone());
                    }
                    // Under another name it is not what the finding was about.
                    if outcome.remaining == 0 && !outcome.renamed {
                        whole.push(record);
                    }
                    (Some(outcome), None)
                }
                Err(error) => {
                    session.failed += 1;
                    problems.push(Problem {
                        name: self
                            .store()
                            .quarantine_record(id)
                            .map_or_else(|_| "Something".into(), |record| record.display_name),
                        message: error.to_string(),
                    });
                    (None, Some(refusal_of(&error)))
                }
            };
            all.push(PutBack {
                id: id.clone(),
                outcome,
                refusal,
            });
        }
        if !all.is_empty() {
            self.end_session(session, problems);
        }
        // The files are back either way; the next scan would find out too.
        let listed: Result<()> = (|| {
            let mut back = HashSet::new();
            for record in &whole {
                back.extend(self.store().list_again(record)?);
            }
            self.look_around(&changed, &back)
        })();
        if let Err(error) = listed {
            tracing::warn!(%error, "could not bring the findings around something put back up to date");
        }
        Ok(all)
    }

    /// Take a fresh reviewed set of the files each finding covers, and
    /// re-measure it, so it can be looked at and chosen again. Never moves
    /// anything, and never starts a move.
    ///
    /// For a shared folder that is a new set of its eligible files; for
    /// something Scuttle recognised, a new account of it from the beginning;
    /// for anything else, what is there now and whatever of its evidence still
    /// holds. Either way the finding is returned as it now stands, and it is
    /// the person's call whether to choose it again. What is no longer so
    /// leaves the list.
    pub fn refresh_findings(&self, ids: &[String]) -> Result<Vec<CleanupCandidate>> {
        let scope = self.action_scope();
        let mut looked = Looked::new();
        let mut seen = Vec::new();
        for id in ids {
            // The one before it can have taken this one off the list.
            if let Ok(candidate) = self.store().candidate(id) {
                seen.extend(self.look_again(&candidate, &scope, &mut looked, true)?);
            }
        }
        seen.sort();
        seen.dedup();
        if let Some(scan) = self.store().latest_scan()? {
            self.store().forget_decided(&scan.id)?;
        }
        Ok(seen
            .iter()
            .filter_map(|id| self.store().candidate(id).ok())
            .collect())
    }

    /// Look again at everything on the list that holds one of these places,
    /// or lies in one. `back` are the findings that were just listed again.
    pub(super) fn look_around(&self, changed: &Changed, back: &HashSet<String>) -> Result<()> {
        let Some(scan) = self.store().latest_scan()? else {
            return Ok(());
        };
        if changed.paths.is_empty() {
            return Ok(());
        }
        let around: HashSet<&Path> = changed.paths.keys().flat_map(|p| p.ancestors()).collect();
        let mut still_so = Vec::new();
        for finding in self.store().candidates_for_scan(&scan.id)? {
            // Only unnecessary beside a newer copy, it waits for that to be
            // back.
            let newer = finding.details.newer.as_deref();
            if let Some(newer) = newer.filter(|copy| needs_newer(&finding) && !still_there(copy)) {
                if let Some(record) = changed.paths.get(&newer.path) {
                    self.store().set_aside(&finding.id, record)?;
                    continue;
                }
            }
            let places = places_of(&finding);
            let in_one = places
                .iter()
                .flat_map(|place| place.ancestors())
                .find_map(|place| changed.paths.get(place));
            let holds_one = places.iter().any(|place| around.contains(place.as_path()));
            let beside_one = place_of(&finding).is_some_and(|at| changed.places.contains(&at));
            if in_one.is_none() && !holds_one && !beside_one {
                continue;
            }
            let returned = back.contains(&finding.id);
            let as_found = returned
                || if finding.details.facts.is_some() {
                    places.iter().any(|place| exists(place))
                } else {
                    is_there(&finding) && (in_one.is_some() || !is_for_size(&finding))
                };
            if as_found {
                // Which files a shared folder stands for was reviewed. That
                // holds until somebody asks for another look, or all of them
                // are back.
                if returned || !finding.is_shared_contents() {
                    still_so.push(finding);
                }
                continue;
            }
            let inside = || {
                changed
                    .paths
                    .iter()
                    .find(|(path, _)| places.iter().any(|place| path.starts_with(place)))
                    .map(|(_, record)| record)
            };
            if let Some(record) = in_one.or_else(inside) {
                self.store().set_aside(&finding.id, record)?;
            }
        }
        let scope = self.action_scope();
        let mut looked = Looked::new();
        for finding in &still_so {
            // One that will not be read is no reason to leave the rest wrong.
            if let Err(error) = self.look_again(finding, &scope, &mut looked, false) {
                tracing::warn!(%error, finding = %finding.id, "could not look again");
            }
        }
        self.store().forget_decided(&scan.id)
    }

    /// Bring one finding up to date, and return the ids of what is listed in
    /// its place now: most often the same one. `asked` when a person wants to
    /// know, rather than because Scuttle itself moved something nearby.
    fn look_again(
        &self,
        candidate: &CleanupCandidate,
        scope: &ActionScope,
        looked: &mut Looked,
        asked: bool,
    ) -> Result<Vec<String>> {
        let now = self.look_at(candidate, scope, looked, asked)?;
        // Nothing of it is there any more, whoever took it.
        if now.is_empty() && places_of(candidate).iter().all(|place| is_gone(place)) {
            self.store().forget_candidate(&candidate.id)?;
        }
        Ok(now)
    }

    fn look_at(
        &self,
        candidate: &CleanupCandidate,
        scope: &ActionScope,
        looked: &mut Looked,
        asked: bool,
    ) -> Result<Vec<String>> {
        let ctx = scope.ctx(Bidding::User, &[]);
        let same = || Ok(vec![candidate.id.clone()]);
        if candidate.is_shared_contents() {
            // Structural checks only: the reviewed set replaces the freshness
            // comparison. Its owner may be running while somebody looks.
            match crate::safety::authorize_contents(candidate, &ctx) {
                Ok(_) | Err(ScuttleError::InUse(_)) => {}
                Err(_) => return Ok(Vec::new()),
            }
            let policy = snapshot::SnapshotPolicy {
                protected: ctx.protected,
                cancelled: &|| false,
                limit: snapshot::MAX_ENTRIES,
            };
            snapshot::record(self.store(), &candidate.id, &candidate.path, &policy)?;
            return same();
        }
        if candidate.is_recognised() {
            let new = place_of(candidate).is_none_or(|at| looked.insert(at));
            return if new {
                self.recognise_again(candidate, &ctx)
            } else {
                same()
            };
        }
        if candidate.group.len() > 1 {
            // Copies are only that for as long as they are the same.
            if is_there(candidate) {
                return same();
            }
            self.store().forget_candidate(&candidate.id)?;
            return Ok(Vec::new());
        }
        if crate::safety::authorize_path(&candidate.path, candidate.target_kind, &ctx).is_err() {
            return Ok(Vec::new());
        }
        let mut fresh = candidate.clone();
        fresh.fingerprint = crate::safety::observe(&candidate.path)?;
        fresh.size = walk::measure_again(&candidate.path, ctx.protected).unwrap_or(candidate.size);
        fresh.group_bytes = group_footprint(&fresh.group, fresh.size);
        if asked {
            if let Err(ScuttleError::Stale(_)) = crate::safety::check_applications(&fresh, &ctx) {
                self.store().forget_candidate(&candidate.id)?;
                return Ok(Vec::new());
            }
        }
        keep_what_holds(&mut fresh, candidate, asked, &ctx);
        let scan_id = self.store().scan_of(&candidate.id)?;
        self.store().forget_candidate(&candidate.id)?;
        self.store().save_candidates(&scan_id, &[fresh])?;
        same()
    }

    /// Replace everything known about the place a finding came from with what
    /// is true there now. What is still the same finding keeps its id.
    fn recognise_again(
        &self,
        candidate: &CleanupCandidate,
        ctx: &ActionContext<'_>,
    ) -> Result<Vec<String>> {
        let began = now_ns();
        let found = match crate::workshop::again(candidate, ctx) {
            Ok(found) => found,
            Err(error) => {
                tracing::debug!(%error, finding = %candidate.id, "could not look again");
                return Ok(Vec::new());
            }
        };
        let here = place_of(candidate);
        let scan_id = self.store().scan_of(&candidate.id)?;
        let mut before: Vec<CleanupCandidate> = self
            .store()
            .candidates_for_scan(&scan_id)?
            .into_iter()
            .filter(|other| place_of(other) == here)
            .collect();
        let mut now = Vec::new();
        for (n, (finding, large)) in found.into_iter().enumerate() {
            // Ids from a scan end in a number of its own.
            let id = format!("{}-again-{n}", candidate.id);
            let mut fresh = scanning::judged(id, finding, super::now_unix(), began);
            let key = crate::kept::key_of(&fresh);
            match before.iter().position(|b| crate::kept::key_of(b) == key) {
                // Listed already, however little is left of it.
                Some(at) => {
                    fresh.id = before.swap_remove(at).id;
                    self.store().forget_candidate(&fresh.id)?;
                }
                None if !large => continue,
                None => {}
            }
            now.push(fresh);
        }
        for outdated in before {
            self.store().forget_candidate(&outdated.id)?;
        }
        self.store().save_candidates(&scan_id, &now)?;
        Ok(now.into_iter().map(|c| c.id).collect())
    }
}

/// How large something is and how long it was left alone, as that is now.
fn keep_what_holds(
    fresh: &mut CleanupCandidate,
    old: &CleanupCandidate,
    asked: bool,
    ctx: &ActionContext<'_>,
) {
    let now = super::now_unix();
    let touched = if fresh.target_kind == TargetKind::Directory {
        let tree = measure(&fresh.path, ctx.protected, Effort::Foreground, &|| false);
        // When something was taken away nothing was written, but somebody was
        // here. Unless that was Scuttle, which is why it looks unasked.
        let since = old.fingerprint.taken_ns.and_then(|looked| {
            let changed = tree.total().changed_ns.filter(|at| *at > looked)?;
            asked.then(|| changed.div_euclid(1_000_000_000))
        });
        tree.total().newest_unix.max(since)
    } else {
        fresh.fingerprint.modified_unix
    };
    fresh.modified_unix = touched.or(fresh.modified_unix);
    let idle = touched.map_or(0, |at| (now - at).max(0) / DAY);
    fresh.evidence.retain(|e| match e.kind {
        EvidenceKind::UntouchedFor { days } => idle >= i64::from(days),
        _ => true,
    });
    for e in &mut fresh.evidence {
        if matches!(e.kind, EvidenceKind::LargeSize { .. }) {
            *e = ev(EvidenceKind::LargeSize { bytes: fresh.size });
        }
    }
    if (asked && fresh.size != old.size) || fresh.evidence.len() != old.evidence.len() {
        // It told of the size or the age.
        fresh.remark = None;
    }
    scanning::weighed_again(fresh, now);
}

/// Where a finding was recognised, and by what.
fn place_of(finding: &CleanupCandidate) -> Option<(PathBuf, String)> {
    let facts = finding.details.facts.as_ref()?;
    Some((facts.place.clone(), facts.recogniser.clone()))
}

/// Every file and folder a finding is about.
fn places_of(finding: &CleanupCandidate) -> Vec<PathBuf> {
    if finding.group.len() > 1 {
        return finding.group.iter().map(|m| m.path.clone()).collect();
    }
    finding.moving_paths()
}

fn is_there(finding: &CleanupCandidate) -> bool {
    if finding.group.len() > 1 {
        return finding.group.iter().all(still_there);
    }
    exists(&finding.path)
}

fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Known not to be there, which is more than not being able to see it.
fn is_gone(path: &Path) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    std::fs::symlink_metadata(path).is_err_and(|e| matches!(e.kind(), NotFound | NotADirectory))
}

/// Listed for how large it is. Once something is taken out of it, that is not
/// what there is to say about it any more.
fn is_for_size(finding: &CleanupCandidate) -> bool {
    finding
        .evidence
        .iter()
        .any(|e| matches!(e.kind, EvidenceKind::LargeSize { .. }))
}
