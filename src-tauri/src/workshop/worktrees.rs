//! Extra checkouts of a repository, and whether anybody is still in them.
//!
//! Agents make a worktree per task and rarely take it down again. Scuttle
//! never does either: a worktree is somebody's checkout, with a branch and
//! perhaps the only copy of an afternoon's work. What it built is judged like
//! any other project's output; the checkout itself is only pointed out, with
//! what is known about it.

use super::facts::{Facts, RepositoryState, VERSION};
use super::{Ground, Look};
use crate::evidence::EvidenceKind;
use crate::model::{Category, Details, Disk, Risk};
use crate::scanning::{FileEntry, Finding};

pub const RECOGNISER: &str = "worktrees";

/// Mention a worktree nobody has touched for a while.
pub fn finding(ground: &Ground, look: &Look<'_>) -> Option<Finding> {
    let tree = ground.worktree.as_ref()?;
    let quiet = ground.quiet_days(look.now_unix)?;
    if quiet < look.stale_days {
        return None;
    }
    let main = tree
        .main
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let unsaved = look
        .repo(&ground.root)
        .and_then(|repo| repo.unsaved_work(look.protected, &|| (look.cancel)()));
    let state = match unsaved {
        None => "Scuttle could not check it for unsaved work".to_string(),
        Some(work) if work.any() => format!(
            "It holds work that is not committed: {} changed and {} new files",
            work.changed, work.untracked
        ),
        Some(_) => "Everything in it is committed".to_string(),
    };
    let measured = look.tree(&ground.root);
    let total = measured.total();
    let entry = FileEntry::for_directory(
        &ground.root,
        total.reclaimable,
        ground.last_active_unix.unwrap_or_default(),
    );
    let mut finding = Finding::new(
        super::DETECTOR,
        match super::agent_behind(&ground.root, &look.around) {
            Some(_) => Category::AgentLeftovers,
            None => Category::Oddments,
        },
        &entry,
        format!("{}: worktree", ground.name()),
    )
    .risk(Risk::Protected)
    .classified()
    .with(EvidenceKind::ProjectQuiet { days: quiet })
    .with(EvidenceKind::ForYouToDecide {
        why: format!(
            "{state}. Scuttle never removes a worktree. If you are done with it, `git worktree \
             remove` in {main} takes it down properly"
        ),
    });
    finding.modified_unix = ground.last_active_unix;
    finding.details = Details {
        label: Some(if tree.locked {
            "Quiet worktree (locked)".into()
        } else {
            "Quiet worktree".into()
        }),
        origin: Some(super::origin_of(ground, "", look)),
        disk: Some(Disk {
            logical: total.logical,
            allocated: total.allocated,
            reclaimable: total.reclaimable,
            partial: !total.complete,
        }),
        // Enough to look at it again, and never enough to act on.
        facts: Some(Box::new(Facts {
            version: VERSION,
            recogniser: RECOGNISER.into(),
            unit: "worktree".into(),
            place: ground.root.clone(),
            digest: String::new(),
            proof: String::new(),
            repository: RepositoryState::Unknown,
            newest_unix: None,
            settle_days: look.stale_days,
            stale_days: look.stale_days,
            quiet_project: false,
            project_unix: None,
            complete: false,
        })),
        ..Default::default()
    };
    Some(finding)
}
