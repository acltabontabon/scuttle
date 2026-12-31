//! Answers, for a person and for a program.
//!
//! The JSON is an interface. Fields are added to it and not renamed, and
//! `schema` goes up if that ever has to change.

use serde_json::{json, Value};

use super::Shell;
use crate::commands::{Findings, MovePlan, MoveReport, PlannedStatus, ProjectView, PutBack};
use crate::model::{human_bytes, CleanupCandidate};
use crate::results::{level_of, only_noticed, Level, Tally, Totals};
use crate::storage::sessions::{Action, SessionSummary};
use crate::storage::QuarantineRecord;
use crate::workshop::{Worker, WorkerKind};

const SCHEMA: u32 = 1;

/// Lines of a list that a person is shown before it is cut short.
const LINES: usize = 40;

fn put(value: Value, shell: &mut dyn Shell) {
    let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".into());
    shell.print(&text);
}

fn date(unix: i64) -> String {
    crate::clock::utc_minutes(unix)
}

/// For a column. That all of them are UTC is said once, below the table.
fn column_date(unix: i64) -> String {
    date(unix).trim_end_matches(" UTC").to_string()
}

pub(super) fn items(count: u64) -> String {
    match count {
        1 => "1 item".into(),
        n => format!("{n} items"),
    }
}

/// Enough of an id to type.
fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

fn size(bytes: u64, at_least: bool) -> String {
    if at_least {
        format!("{}+", human_bytes(bytes))
    } else {
        human_bytes(bytes)
    }
}

fn tally(tally: &Tally) -> Value {
    json!({ "count": tally.count, "bytes": tally.bytes, "at_least": tally.at_least })
}

fn totals(totals: &Totals) -> Value {
    json!({
        "recommended": tally(&totals.recommended),
        "review": tally(&totals.review),
        "noticed": tally(&totals.noticed),
        "protected": tally(&totals.protected),
    })
}

fn level(finding: &CleanupCandidate) -> &'static str {
    match level_of(finding) {
        Level::Recommended => "recommended",
        Level::Review if only_noticed(finding) => "noticed",
        Level::Review => "review",
        Level::Protected => "protected",
    }
}

fn finding(found: &CleanupCandidate) -> Value {
    let reasons = |negative: bool| -> Vec<&str> {
        found
            .evidence
            .iter()
            .filter(|e| e.negative == negative)
            .map(|e| e.summary.as_str())
            .collect()
    };
    let origin = found.details.origin.as_ref();
    json!({
        "id": found.id,
        "name": found.display_name,
        "what": found.details.label,
        "path": found.path,
        "category": found.category.slug(),
        "belongs_to": origin.map(|o| &o.name),
        "bytes": found.size,
        "at_least": found.size_is_floor(),
        "level": level(found),
        "confidence": found.confidence.label(),
        "risk": found.risk.label(),
        "reasons": reasons(false),
        "against": reasons(true),
        "impact": found.details.cost,
        "part_of": found.within,
        "modified_unix": found.modified_unix,
    })
}

fn project_json(view: &ProjectView) -> Value {
    let project = &view.project;
    json!({
        "id": project.id,
        "name": project.name,
        "path": project.path,
        "drive": view.drive,
        "stack": project.stack,
        "modules": project.modules,
        "repository": project.repository,
        "worktree_of": project.worktree_of,
        "branch": project.branch,
        "agent": project.agent,
        "last_active_unix": project.last_active_unix,
        "active": project.active,
        "bytes": project.size,
        "generated_bytes": project.generated,
        "dependency_bytes": project.dependencies,
        "complete": project.complete,
        "totals": totals(&view.totals),
        "note": view.note,
    })
}

// ---- scan ---------------------------------------------------------------

pub fn scan(findings: &Findings, developer: bool, kept: bool, json: bool, shell: &mut dyn Shell) {
    let results = &findings.results;
    if json {
        let all: Vec<Value> = results
            .groups
            .iter()
            .flat_map(|group| group.items.iter().map(finding))
            .collect();
        let listed = all.len() as u64;
        let count: u64 = results.groups.iter().map(|group| group.count).sum();
        return put(
            json!({
                "schema": SCHEMA,
                "command": "scan",
                "scanned_unix": findings.finished_unix,
                "kept": kept,
                "profile": developer.then_some("developer"),
                "duration_ms": findings.duration_ms,
                "files_seen": findings.files_seen,
                "complete": findings.incomplete.is_empty() && !findings.cancelled,
                "incomplete": findings.incomplete,
                "unreadable_places": findings.hiccups.total(),
                "totals": totals(&results.totals),
                "categories": results.categories.iter().map(|c| json!({
                    "category": c.category.slug(),
                    "title": c.title,
                    "totals": totals(&c.totals),
                })).collect::<Vec<_>>(),
                "projects": findings.projects.iter().map(project_json).collect::<Vec<_>>(),
                "findings": all,
                "findings_not_listed": count.saturating_sub(listed),
            }),
            shell,
        );
    }

    let all = &results.totals;
    shell.print(&format!(
        "{} recommended, {} more to review",
        size(all.recommended.bytes, all.recommended.at_least),
        size(all.review.bytes, all.review.at_least),
    ));
    shell.print("");
    if !results.categories.is_empty() {
        shell.print(&format!(
            "{:<26}{:>13}{:>13}{:>8}",
            "Category", "Recommended", "Review", "Items"
        ));
    }
    for category in &results.categories {
        let of = &category.totals;
        let count = of.recommended.count + of.review.count + of.noticed.count + of.protected.count;
        shell.print(&format!(
            "{:<26}{:>13}{:>13}{:>8}",
            category.title,
            size(of.recommended.bytes, of.recommended.at_least),
            size(of.review.bytes, of.review.at_least),
            count,
        ));
    }
    shell.print("");
    shell.print(&format!(
        "{} files, {} projects, {:.1} s. Nothing was changed.",
        findings.files_seen,
        findings.projects.len(),
        findings.duration_ms as f64 / 1000.0
    ));
    for why in &findings.incomplete {
        shell.note(&format!("Not complete: {why}."));
    }
    if findings.hiccups.total() > 0 {
        shell.note(&format!(
            "{} places could not be read.",
            findings.hiccups.total()
        ));
    }
    if !kept {
        shell.note("This was printed and not kept. The last full scan is as it was.");
    } else if all.recommended.count > 0 {
        shell.note("Next: `scuttle projects`, or `scuttle clean --dry-run`.");
    }
}

// ---- projects -----------------------------------------------------------

pub fn projects(projects: &[ProjectView], scanned: Option<i64>, json: bool, shell: &mut dyn Shell) {
    if json {
        return put(
            json!({
                "schema": SCHEMA,
                "command": "projects",
                "scanned_unix": scanned,
                "projects": projects.iter().map(project_json).collect::<Vec<_>>(),
            }),
            shell,
        );
    }
    if projects.is_empty() {
        return shell.print("No projects were found.");
    }
    shell.print(&format!(
        "{:<14}{:>12}{:>12}{:>12}{:>12}  {}",
        "Id", "Recommended", "Generated", "Packages", "Total", "Project"
    ));
    for view in projects {
        let project = &view.project;
        let mut about = vec![project.stack.join(", ")];
        if project.worktree_of.is_some() {
            about.push("worktree".into());
        }
        if project.active == Some(true) {
            about.push("active".into());
        }
        about.retain(|part| !part.is_empty());
        shell.print(&format!(
            "{:<14}{:>12}{:>12}{:>12}{:>12}  {}{}",
            project.id,
            size(
                view.totals.recommended.bytes,
                view.totals.recommended.at_least
            ),
            human_bytes(project.generated),
            human_bytes(project.dependencies),
            size(project.size, !project.complete),
            project.name,
            if about.is_empty() {
                String::new()
            } else {
                format!("  ({})", about.join("; "))
            },
        ));
    }
    if let Some(at) = scanned {
        shell.note(&format!("As of the scan at {}.", date(at)));
    }
}

pub fn project(
    view: &ProjectView,
    findings: &[CleanupCandidate],
    workers: &[Worker],
    known: bool,
    json: bool,
    shell: &mut dyn Shell,
) {
    let project = &view.project;
    if json {
        return put(
            json!({
                "schema": SCHEMA,
                "command": "inspect",
                "project": project_json(view),
                "running": workers,
                "running_known": known,
                "findings": findings.iter().map(finding).collect::<Vec<_>>(),
            }),
            shell,
        );
    }
    shell.print(&format!("{}  {}", project.name, project.path.display()));
    let mut line = |label: &str, value: String| shell.print(&format!("  {label:<14}{value}"));
    if !project.stack.is_empty() {
        line("Stack", project.stack.join(", "));
    }
    if let Some(main) = &project.worktree_of {
        line("Worktree of", main.display().to_string());
    }
    if let Some(branch) = &project.branch {
        line("Branch", branch.clone());
    }
    if let Some(agent) = &project.agent {
        line("Made by", agent.clone());
    }
    if let Some(at) = project.last_active_unix {
        line("Last active", date(at));
    }
    line(
        "Running now",
        if !known {
            "could not be determined".into()
        } else if workers.is_empty() {
            "nothing".into()
        } else {
            workers
                .iter()
                .map(|w| match w.kind {
                    WorkerKind::Build => w.name.clone(),
                    WorkerKind::Agent => format!("{} (agent)", w.name),
                    WorkerKind::Editor => format!("{} (editor)", w.name),
                })
                .collect::<Vec<_>>()
                .join(", ")
        },
    );
    line("Total", size(project.size, !project.complete));
    line("Generated", human_bytes(project.generated));
    line("Packages", human_bytes(project.dependencies));
    for found in findings {
        shell.print("");
        shell.print(&format!(
            "  {:<13}{:>10}  {}",
            level(found),
            size(found.size, found.size_is_floor()),
            found.details.label.as_ref().unwrap_or(&found.display_name)
        ));
        shell.print(&format!("    {}", found.path.display()));
        // Its size is in the one it is part of as well.
        if let Some(around) = findings
            .iter()
            .find(|f| Some(&f.id) == found.within.as_ref())
        {
            shell.print(&format!(
                "    part of: {}",
                around
                    .details
                    .label
                    .as_ref()
                    .unwrap_or(&around.display_name)
            ));
        }
        for reason in &found.evidence {
            let mark = if reason.negative { "but" } else { "because" };
            shell.print(&format!("    {mark}: {}", reason.summary));
        }
        if let Some(cost) = &found.details.cost {
            shell.print(&format!("    afterwards: {cost}"));
        }
    }
    if findings.is_empty() {
        shell.print("");
        shell.print("  Nothing here to clean up.");
    }
}

// ---- clean --------------------------------------------------------------

pub fn plan(plan: &MovePlan, scanned: Option<i64>, json: bool, shell: &mut dyn Shell) {
    let is = |status: PlannedStatus| plan.items.iter().filter(move |i| i.status == status);
    if json {
        return put(
            json!({
                "schema": SCHEMA,
                "command": "clean",
                "dry_run": true,
                "scanned_unix": scanned,
                "items": plan.ready,
                "bytes": plan.ready_bytes,
                "retention_days": plan.retention_days,
                "would_move": is(PlannedStatus::Ready).map(|item| json!({
                    "id": item.finding_id,
                    "name": item.display_name,
                    "path": item.path,
                    "bytes": item.size,
                    "shape": item.shape,
                    "reasons": item.reasons.iter().map(|r| &r.summary).collect::<Vec<_>>(),
                    "impact": item.cost,
                    "kept_until_removed": item.kept_until_removed,
                })).collect::<Vec<_>>(),
                "would_not_move": is(PlannedStatus::Refused).map(|item| json!({
                    "id": item.finding_id,
                    "name": item.display_name,
                    "path": item.path,
                    "why": item.note,
                })).collect::<Vec<_>>(),
            }),
            shell,
        );
    }
    let mut ready: Vec<_> = is(PlannedStatus::Ready).collect();
    ready.sort_by_key(|item| std::cmp::Reverse(item.size));
    for item in ready.iter().take(LINES) {
        shell.print(&format!(
            "{:>10}  {}",
            size(item.size, item.size_is_lower_bound),
            item.path.display()
        ));
        if let Some(cost) = &item.cost {
            shell.print(&format!("{:>10}  {cost}", ""));
        }
    }
    if ready.len() > LINES {
        shell.print(&format!(
            "{:>10}  and {} smaller ones",
            "",
            ready.len() - LINES
        ));
    }
    for item in is(PlannedStatus::Refused) {
        shell.note(&format!(
            "Not moving {}: {}",
            item.display_name,
            item.note.as_deref().unwrap_or("it cannot be moved now")
        ));
    }
    if ready.is_empty() {
        shell.print("Nothing recommended can be moved right now.");
    } else {
        shell.print("");
        shell.print(&format!(
            "{}, {}",
            items(plan.ready),
            human_bytes(plan.ready_bytes)
        ));
    }
    if let Some(at) = scanned {
        shell.note(&format!(
            "From the scan at {}, checked again just now.",
            date(at)
        ));
    }
}

pub fn moved(report: &MoveReport, days: u32, shell: &mut dyn Shell) {
    let went = report.findings.iter().filter(|f| f.moved > 0).count() as u64;
    if went > 0 {
        shell.print(&format!(
            "Moved {} to quarantine, {}.",
            items(went),
            human_bytes(report.moved_bytes)
        ));
        shell.note(&format!(
            "The space is not free yet: items are kept until you remove them in Scuttle, and \
             what can be made again is removed after {days} days."
        ));
        if let Some(id) = &report.session_id {
            shell.note(&format!("To undo this: `scuttle restore {}`", short(id)));
        }
    } else {
        shell.print("Nothing was moved.");
    }
    for found in &report.findings {
        let why = found
            .refusal
            .as_ref()
            .filter(|refusal| refusal.code != "included")
            .map(|refusal| refusal.message.clone())
            .or_else(|| found.issues.first().map(|i| i.explanation.to_string()));
        if let Some(why) = why {
            shell.note(&format!("{}: {why}", found.display_name));
        }
    }
    if let Some(notice) = &report.notice {
        shell.note(notice);
    }
}

// ---- quarantine and history -----------------------------------------------

pub fn quarantine(held: &[(QuarantineRecord, bool)], json: bool, shell: &mut dyn Shell) {
    let bytes: u64 = held.iter().map(|(record, _)| record.size).sum();
    if json {
        return put(
            json!({
                "schema": SCHEMA,
                "command": "quarantine list",
                "bytes": bytes,
                "items": held.iter().map(|(record, connected)| json!({
                    "id": record.id,
                    "name": record.display_name,
                    "original_path": record.original_path,
                    "belongs_to": record.details.origin.as_ref().map(|o| &o.name),
                    "category": record.category.slug(),
                    "bytes": record.size,
                    "quarantined_unix": record.quarantined_unix,
                    "expires_unix": (!record.keep).then_some(record.expires_unix),
                    "needs_attention": record.attention,
                    "drive_connected": connected,
                })).collect::<Vec<_>>(),
            }),
            shell,
        );
    }
    if held.is_empty() {
        return shell.print("Quarantine is empty.");
    }
    shell.print(&format!(
        "{:<10}{:>10}  {:<18}{:<18}{}",
        "Id", "Size", "Moved", "Expires", "From"
    ));
    for (record, connected) in held {
        shell.print(&format!(
            "{:<10}{:>10}  {:<18}{:<18}{}{}",
            short(&record.id),
            human_bytes(record.size),
            column_date(record.quarantined_unix),
            if record.keep {
                "never".into()
            } else {
                column_date(record.expires_unix)
            },
            record.original_path.display(),
            match (record.attention, connected) {
                (_, false) => "  (drive not connected)",
                (true, _) => "  (needs attention)",
                _ => "",
            }
        ));
    }
    shell.note(&format!(
        "{} take up {}. Times are UTC.",
        items(held.len() as u64),
        human_bytes(bytes)
    ));
}

pub fn restored(done: &[PutBack], held: &[QuarantineRecord], shell: &mut dyn Shell) -> usize {
    let mut back = 0;
    for one in done {
        let name = held
            .iter()
            .find(|record| record.id == one.id)
            .map_or(one.id.as_str(), |record| record.display_name.as_str());
        match (&one.outcome, &one.refusal) {
            (Some(outcome), _) => {
                if outcome.remaining == 0 {
                    back += 1;
                }
                shell.print(&format!("Restored {name} to {}", outcome.path.display()));
                if outcome.renamed {
                    shell
                        .note("  Something was there already, so it came back under another name.");
                }
                if outcome.remaining > 0 {
                    shell.note(&format!(
                        "  {} could not go back and are still in quarantine.",
                        items(outcome.remaining)
                    ));
                }
            }
            (None, Some(refusal)) => shell.note(&format!("{name}: {}", refusal.message)),
            (None, None) => {}
        }
    }
    back
}

pub fn history(sessions: &[SessionSummary], json: bool, shell: &mut dyn Shell) {
    if json {
        return put(
            json!({
                "schema": SCHEMA,
                "command": "history",
                "sessions": sessions.iter().map(|s| json!({
                    "id": s.id,
                    "action": s.action,
                    "source": s.source,
                    "profile": s.profile,
                    "started_unix": s.started_unix,
                    "finished_unix": s.finished_unix,
                    "items": s.items,
                    "bytes": s.bytes,
                    "skipped": s.skipped,
                    "failed": s.failed,
                    "restorable": s.restorable,
                    "projects": s.projects,
                    "categories": s.categories.iter().map(|c| c.slug()).collect::<Vec<_>>(),
                    "problems": s.problems,
                })).collect::<Vec<_>>(),
            }),
            shell,
        );
    }
    if sessions.is_empty() {
        return shell.print("Nothing has been cleaned up yet.");
    }
    shell.print(&format!(
        "{:<10}{:<18}{:<22}{:>7}{:>12}  {}",
        "Id", "When", "What", "Items", "Size", "Of"
    ));
    for session in sessions {
        let what = match session.action {
            Action::Quarantine => "Moved to quarantine",
            Action::Restore => "Restored",
            Action::Remove => "Removed permanently",
        };
        let mut of: Vec<String> = session.projects.iter().take(3).cloned().collect();
        if session.projects.len() > 3 {
            of.push(format!("{} more", session.projects.len() - 3));
        }
        shell.print(&format!(
            "{:<10}{:<18}{:<22}{:>7}{:>12}  {}{}",
            // One from before there were sessions is known by its first entry.
            short(session.id.strip_prefix("before:").unwrap_or(&session.id)),
            column_date(session.finished_unix),
            what,
            session.items,
            human_bytes(session.bytes),
            of.join(", "),
            if session.failed > 0 {
                format!("  ({} failed)", session.failed)
            } else {
                String::new()
            }
        ));
    }
    shell.note(
        "Times are UTC. `scuttle restore <id>` undoes a cleanup that is still in quarantine.",
    );
}
