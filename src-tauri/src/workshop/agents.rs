//! What coding agents leave behind.
//!
//! Next to every log an agent keeps are the conversations it had, what it was
//! told to remember, its sign-in and the checkpoints that undo its mistakes.
//! Those folders are in the protected table; what is opened up there again is
//! named here and there both, one folder at a time.
//!
//! Where each folder is comes from the tool's own documentation (Claude Code:
//! "Explore the .claude directory"; Codex: `log_dir`; OpenCode: "Read logs").
//! Agents tidy most of this themselves after a month. What they do not tidy is
//! what they build: that is found in their checkouts and temporary projects by
//! the same recognisers as anybody's.

use std::path::PathBuf;

use super::known::{quiet_entries, Known};
use super::{Look, Place, Unit};
use crate::evidence::EvidenceKind;
use crate::model::{Category, Cleanup};
use crate::platform::Surroundings;

pub const ID: &str = "agents";
/// How long Claude Code itself keeps a session's folder.
const SESSION_DAYS: u32 = 30;

const CLAUDE: &str = ".claude";
const CODEX: &str = ".codex";
const OPENCODE: &str = ".local/share/opencode";
const ANTIGRAVITY: &str = ".gemini/antigravity";

/// Editors with an agent built in, made from VS Code. Each run writes its logs
/// to a folder of its own, named after when it began. Next to `logs` is `User`,
/// with settings, chats and what undoes an edit; that is never looked at.
const EDITORS: [&str; 3] = ["Cursor", "Windsurf", "Antigravity"];

fn editor_data(around: &Surroundings, editor: &str) -> PathBuf {
    around.place(if cfg!(target_os = "macos") {
        around.data.join(editor)
    } else if cfg!(windows) {
        around.home.join("AppData/Roaming").join(editor)
    } else {
        around.home.join(".config").join(editor)
    })
}

/// `20260114T093055`: when a run of one of [`EDITORS`] began.
fn is_a_run(name: &str) -> bool {
    let digits = |part: &str, len| part.len() == len && part.bytes().all(|b| b.is_ascii_digit());
    name.split_once(['t', 'T'])
        .is_some_and(|(day, time)| digits(day, 8) && digits(time, 6))
}

pub fn places(around: &Surroundings) -> Vec<Known> {
    let mut places: Vec<Known> = [
        ("Claude Code", CLAUDE),
        ("Codex", CODEX),
        ("OpenCode", OPENCODE),
        ("Antigravity", ANTIGRAVITY),
    ]
    .into_iter()
    .map(|(tool, rel)| Known::tool(tool, around.place(around.home.join(rel))))
    .collect();
    places.extend(
        around
            .sessions
            .clone()
            .map(|root| Known::tool("Claude Code", root)),
    );
    places.extend(EDITORS.map(|editor| Known::tool(editor, editor_data(around, editor))));
    places
}

pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let at = |rel: &str| place.root == look.around.place(look.around.home.join(rel));
    let found: Vec<Unit> = if at(CLAUDE) {
        ["debug", "logs", "statsig"]
            .iter()
            .filter_map(|folder| logs(place, "Claude Code", folder, look))
            .collect()
    } else if at(CODEX) {
        logs(place, "Codex", "log", look).into_iter().collect()
    } else if at(OPENCODE) {
        logs(place, "OpenCode", "log", look).into_iter().collect()
    } else if at(ANTIGRAVITY) {
        recordings(place, look).into_iter().collect()
    } else if look.around.sessions.as_ref() == Some(&place.root) {
        sessions(place, look).into_iter().collect()
    } else {
        EDITORS
            .iter()
            .filter(|editor| place.root == editor_data(&look.around, editor))
            .filter_map(|editor| logs_of_runs(place, editor, look))
            .collect()
    };
    found
        .into_iter()
        .map(|unit| unit.category(Category::AgentLeftovers).independent())
        .collect()
}

fn logs(place: &Place, tool: &str, folder: &str, look: &Look<'_>) -> Option<Unit> {
    let base = place.root.join(place.dir(folder)?);
    let old = quiet_entries(&base, look.stale_days, look, |_, _| true);
    old_logs(tool, folder, base, old, look)
}

fn logs_of_runs(place: &Place, editor: &str, look: &Look<'_>) -> Option<Unit> {
    let base = place.root.join(place.dir("logs")?);
    let run = |name: &str, folder: bool| folder && is_a_run(name);
    let old = quiet_entries(&base, look.stale_days, look, run);
    old_logs(editor, "logs", base, old, look)
}

fn old_logs(
    tool: &str,
    folder: &str,
    base: PathBuf,
    old: Vec<String>,
    look: &Look<'_>,
) -> Option<Unit> {
    (!old.is_empty()).then(|| {
        Unit::new(ID, format!("logs:{folder}"), "Old logs", base, look)
            .only(old)
            .because(EvidenceKind::GeneratedBy {
                tool: tool.into(),
                proof: format!("it writes its own logs to `{folder}`"),
            })
            .because(EvidenceKind::Superseded {
                by: "these are from sessions that ended a while ago".into(),
            })
            .costs(
                Cleanup::Obsolete,
                "Nothing reads old logs again. Conversations, memory and settings are kept \
                 elsewhere and stay.",
            )
    })
}

fn recordings(place: &Place, look: &Look<'_>) -> Option<Unit> {
    let base = place.root.join(place.dir("browser_recordings")?);
    let old = quiet_entries(&base, look.stale_days, look, |_, _| true);
    (!old.is_empty()).then(|| {
        Unit::new(ID, "recordings", "Old browser recordings", base, look)
            .only(old)
            .because(EvidenceKind::GeneratedBy {
                tool: "Antigravity".into(),
                proof: "it films its own browser sessions into this folder".into(),
            })
            .because(EvidenceKind::FinishedOutput {
                what: "recordings made for you to look at".into(),
            })
            .costs(
                Cleanup::Obsolete,
                "Recordings are not made again. The conversations they belong to stay.",
            )
    })
}

/// Working folders of sessions: scratch space Claude Code hands out, one per
/// session, a level or two down.
fn sessions(place: &Place, look: &Look<'_>) -> Option<Unit> {
    fn find(place: &Place, rel: &str, depth: u32, found: &mut Vec<String>) {
        if !rel.is_empty() && place.dir("scratchpad").is_some() {
            found.push(rel.to_string());
        } else if depth > 0 {
            for name in place.dirs() {
                if let Some(below) = Place::read(&place.root.join(name)) {
                    let rel = if rel.is_empty() {
                        name.to_string()
                    } else {
                        format!("{rel}/{name}")
                    };
                    find(&below, &rel, depth - 1, found);
                }
            }
        }
    }
    let mut all = Vec::new();
    find(place, "", 3, &mut all);
    let days = look.stale_days.max(SESSION_DAYS);
    let old: Vec<String> = all
        .into_iter()
        .filter(|rel| {
            look.tree(&place.root.join(rel))
                .total()
                .idle_days(look.now_unix)
                .is_some_and(|idle| idle >= i64::from(days))
        })
        .collect();
    (!old.is_empty()).then(|| {
        Unit::new(
            ID,
            "sessions",
            "Old session folders",
            place.root.clone(),
            look,
        )
        .only(old)
        .scattered()
        .quiet_for(days)
        .because(EvidenceKind::GeneratedBy {
            tool: "Claude Code".into(),
            proof: "it gives every session a temporary folder like this".into(),
        })
        .because(EvidenceKind::FinishedOutput {
            what: "scripts, notes or results that never made it into a project".into(),
        })
        .costs(
            Cleanup::Obsolete,
            "Claude Code clears these itself after a month. The conversations stay.",
        )
    })
}
