//! What a finding says about the computer around it, asked again.
//!
//! What a build tool, an engine or a launcher made is recognised anew right
//! before it moves; see [`crate::workshop`]. Everything else rests on plainer
//! claims: this application is gone, that one is installed, the owner is not
//! running, nothing in here was touched. They were true when Scuttle looked,
//! and have to be true again when something is about to move.

use std::path::Path;

use super::{paths, ActionContext};
use crate::clock::now_ns;
use crate::detectors::naming::{display_name, product_key};
use crate::error::{Hiccup, HiccupKind, Result, ScuttleError};
use crate::evidence::EvidenceKind;
use crate::model::CleanupCandidate;
use crate::platform::apps::Attribution;
use crate::quarantine::transfer::{FailureKind, FsFailure, Phase};
use crate::workshop::Glance;

fn says(candidate: &CleanupCandidate, what: impl Fn(&EvidenceKind) -> bool) -> bool {
    candidate.evidence.iter().any(|e| what(&e.kind))
}

fn stale(why: &str) -> ScuttleError {
    ScuttleError::Stale(format!("{why} Look again before moving it."))
}

/// Which applications are installed, for whatever was found because one is or
/// is not.
pub fn check_applications(candidate: &CleanupCandidate, ctx: &ActionContext<'_>) -> Result<()> {
    let left_behind = says(candidate, |k| {
        matches!(
            k,
            EvidenceKind::ApplicationNotInstalled { .. } | EvidenceKind::Unclassified { .. }
        )
    });
    let installed = candidate.evidence.iter().find_map(|e| match &e.kind {
        EvidenceKind::InstalledAppSupersedes { app } => Some(app),
        _ => None,
    });
    if !left_behind && installed.is_none() {
        return Ok(());
    }
    let own = Glance::default();
    let apps = ctx.glance.unwrap_or(&own).apps(ctx);
    if apps.is_empty() {
        return Err(stale(
            "Scuttle could not tell which applications are installed right now.",
        ));
    }
    let path = paths::normalize(&candidate.path);
    if let Some(app) = installed {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        if !matches!(
            apps.attribute(&product_key(&stem)),
            Attribution::Installed(_)
        ) {
            return Err(stale(&format!(
                "{app} is not installed any more, so this may be needed after all."
            )));
        }
    }
    if left_behind {
        if let Attribution::Installed(app) = apps.attribute(&display_name(&path)) {
            return Err(stale(&format!(
                "{} is installed now, so nothing left this behind.",
                app.name
            )));
        }
        if let Some(app) = &candidate.associated_app {
            check_not_started(candidate, app, app, ctx)?;
        }
    }
    Ok(())
}

/// Taking files away from a program that is running is how it loses its
/// settings. One that was running already is among the cautions; one that was
/// started since is news.
pub(super) fn check_not_started(
    candidate: &CleanupCandidate,
    process: &str,
    owner: &str,
    ctx: &ActionContext<'_>,
) -> Result<()> {
    if says(candidate, |k| matches!(k, EvidenceKind::InUse { .. })) {
        return Ok(());
    }
    let own = Glance::default();
    match ctx.glance.unwrap_or(&own).processes(ctx).running(process) {
        Some(true) => Err(ScuttleError::InUse(format!(
            "{owner} is running, and this belongs to it. Quit it first, then try again."
        ))),
        None if says(candidate, |k| matches!(k, EvidenceKind::NoProcessUsingIt)) => Err(stale(
            "Scuttle could not tell whether something is using this.",
        )),
        _ => Ok(()),
    }
}

/// A folder moves with everything in it. Nothing in there may be protected, and
/// nothing may have been written, added or taken away since Scuttle looked.
pub(super) fn check_folder(
    candidate: &CleanupCandidate,
    path: &Path,
    ctx: &ActionContext<'_>,
) -> Result<()> {
    let holds = |rule: &str| {
        ScuttleError::Refused(format!(
            "This folder contains something protected ({rule}). Moving the folder would \
             move that too, so Scuttle will not."
        ))
    };
    if let Some(rule) = ctx.protected.protected_inside(path) {
        return Err(holds(rule));
    }
    let own = Glance::default();
    let tree = ctx.glance.unwrap_or(&own).tree(path, ctx);
    if ctx.cancelled() {
        let what = candidate.display_name.clone();
        return Err(FsFailure::new(FailureKind::Cancelled, Phase::Check, what).into());
    }
    if let Some(inside) = tree.guarded("").next() {
        return Err(holds(&inside.rule));
    }
    // Something that vanished meanwhile is a change, and shows as one below.
    let unseen = |trouble: &Hiccup| trouble.kind != HiccupKind::Vanished;
    if tree.cut_short || tree.trouble.iter().any(unseen) {
        return Err(ScuttleError::Refused(
            "Scuttle cannot read everything in this folder, so it cannot tell what would go \
             with it."
                .into(),
        ));
    }
    let looked = candidate.fingerprint.taken_ns;
    let Some(looked) = looked.filter(|at| *at <= now_ns()) else {
        return Err(stale("Scuttle cannot tell whether this has changed."));
    };
    if tree.total().changed_ns.is_some_and(|at| at > looked) {
        return Err(stale(&format!(
            "Something in {} changed since Scuttle looked.",
            display_name(path)
        )));
    }
    Ok(())
}
