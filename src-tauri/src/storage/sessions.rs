//! What was done, put together the way somebody did it: one cleanup, one
//! restore, one removal.
//!
//! Every single thing that moves is an entry in `cleanup_history`. A session
//! is what ties the entries of one request together and adds what an entry
//! cannot say: which profile it came from, what was passed over and why.
//! Entries from before there were sessions are put together by when they
//! happened.

use std::collections::{HashMap, HashSet};

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::{HistoryEntry, Store};
use crate::model::Category;
use crate::profiles::Profile;
use crate::Result;

/// Entries with no session belong together when they are no further apart than
/// this. Moving a few hundred things takes seconds; deciding on the next lot
/// takes longer.
const TOGETHER_SECS: i64 = 120;

/// Entries read for the history. Years of ordinary use.
const MOST_ENTRIES: usize = 20_000;

/// Entries listed under one session. The figures count all of them.
const SHOWN_IN_ONE: usize = 200;

/// Who asked for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    App,
    /// Somebody at a terminal.
    Cli,
    /// Nobody: the time something was given had run out.
    Automatic,
}

/// What a session did. The slugs are the ones history has always used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Quarantine,
    Restore,
    Remove,
}

impl Action {
    pub fn as_str(&self) -> &'static str {
        match self {
            Action::Quarantine => "quarantine",
            Action::Restore => "restore",
            Action::Remove => "remove",
        }
    }

    fn parse(raw: &str) -> Action {
        match raw {
            "restore" => Action::Restore,
            "remove" => Action::Remove,
            _ => Action::Quarantine,
        }
    }
}

/// Something that did not go the way it was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    pub name: String,
    pub message: String,
}

/// What is written down about a session besides its entries.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub id: String,
    pub source: Source,
    pub profile: Option<Profile>,
    pub action: Action,
    pub started_unix: i64,
    pub finished_unix: i64,
    pub skipped: u64,
    pub failed: u64,
    pub problems: Vec<Problem>,
}

/// A session as it is shown.
#[derive(Debug, Clone, Serialize)]
pub struct SessionSummary {
    pub id: String,
    pub source: Source,
    pub profile: Option<Profile>,
    pub action: Action,
    pub started_unix: i64,
    pub finished_unix: i64,
    pub items: u64,
    /// What went into quarantine, came back, or was removed for good.
    pub bytes: u64,
    pub skipped: u64,
    pub failed: u64,
    pub problems: Vec<Problem>,
    pub projects: Vec<String>,
    pub categories: Vec<Category>,
    pub entries: Vec<SessionEntry>,
    /// How many of its things are still in quarantine and can go back.
    pub restorable: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionEntry {
    #[serde(flatten)]
    pub entry: HistoryEntry,
    /// It is in quarantine right now.
    pub held: bool,
}

impl Store {
    pub fn save_session(&self, session: &Session) -> Result<()> {
        let word = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_string();
        let source = word(&serde_json::to_value(session.source)?);
        let profile = match session.profile {
            Some(profile) => Some(word(&serde_json::to_value(profile)?)),
            None => None,
        };
        self.lock().execute(
            "INSERT OR REPLACE INTO cleanup_sessions
                (id, source, profile, started_unix, finished_unix, action, skipped, failed, problems)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                session.id,
                source,
                profile,
                session.started_unix,
                session.finished_unix,
                session.action.as_str(),
                session.skipped,
                session.failed,
                serde_json::to_string(&session.problems)?,
            ],
        )?;
        Ok(())
    }

    fn sessions_by_id(&self) -> Result<HashMap<String, Session>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT id, source, profile, started_unix, finished_unix, action, skipped, failed,
                    problems
             FROM cleanup_sessions",
        )?;
        let read = |raw: String| serde_json::Value::String(raw);
        let rows = statement.query_map([], |row| {
            Ok(Session {
                id: row.get(0)?,
                // A word from a newer version is no reason to lose the entry.
                source: serde_json::from_value(read(row.get(1)?)).unwrap_or_default(),
                profile: row
                    .get::<_, Option<String>>(2)?
                    .and_then(|raw| serde_json::from_value(read(raw)).ok()),
                started_unix: row.get(3)?,
                finished_unix: row.get(4)?,
                action: Action::parse(&row.get::<_, String>(5)?),
                skipped: row.get(6)?,
                failed: row.get(7)?,
                problems: serde_json::from_str(&row.get::<_, String>(8)?).unwrap_or_default(),
            })
        })?;
        Ok(rows
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .map(|session| (session.id.clone(), session))
            .collect())
    }

    /// Single entries, newest first.
    pub fn history(&self, limit: usize) -> Result<Vec<HistoryEntry>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT id, action, display_name, category, size, at_unix, outcome, session_id,
                    item_id, project
             FROM cleanup_history ORDER BY at_unix DESC, rowid DESC LIMIT ?1",
        )?;
        let rows = statement.query_map(params![limit as i64], |row| {
            Ok(HistoryEntry {
                id: row.get(0)?,
                action: row.get(1)?,
                display_name: row.get(2)?,
                category: Category::from_slug(&row.get::<_, String>(3)?)
                    .unwrap_or(Category::Oddments),
                size: row.get(4)?,
                at_unix: row.get(5)?,
                outcome: row.get(6)?,
                session_id: row.get(7)?,
                item_id: row.get(8)?,
                project: row.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Everything that was done, newest first.
    pub fn sessions(&self, limit: usize) -> Result<Vec<SessionSummary>> {
        let entries = self.history(MOST_ENTRIES)?;
        let mut known = self.sessions_by_id()?;
        let held: HashSet<String> = self.held_quarantine()?.into_iter().map(|r| r.id).collect();

        let mut order: Vec<(String, Session, Vec<HistoryEntry>)> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for entry in entries {
            let action = Action::parse(&entry.action);
            let found = match &entry.session_id {
                Some(id) => at.get(id).copied(),
                None => order.iter().rposition(|(_, session, together)| {
                    session.action == action
                        && together.last().is_some_and(|e| {
                            e.session_id.is_none() && e.at_unix - entry.at_unix <= TOGETHER_SECS
                        })
                }),
            };
            if let Some(index) = found {
                order[index].2.push(entry);
                continue;
            }
            let id = entry
                .session_id
                .clone()
                .unwrap_or_else(|| format!("before:{}", entry.id));
            // One that was cut off before it could be written down still has
            // its entries.
            let session = known.remove(&id).unwrap_or(Session {
                id: id.clone(),
                source: match entry.outcome.as_str() {
                    "expired" => Source::Automatic,
                    _ => Source::App,
                },
                profile: None,
                action,
                started_unix: entry.at_unix,
                finished_unix: entry.at_unix,
                skipped: 0,
                failed: 0,
                problems: Vec::new(),
            });
            at.insert(id.clone(), order.len());
            order.push((id, session, vec![entry]));
        }
        // Where nothing went at all, that is still something that happened.
        for (id, session) in known {
            if session.failed + session.skipped > 0 {
                order.push((id, session, Vec::new()));
            }
        }
        order.sort_by_key(|(_, session, _)| std::cmp::Reverse(session.finished_unix));
        order.truncate(limit);
        Ok(order
            .into_iter()
            .map(|(_, session, entries)| summed_up(session, entries, &held))
            .collect())
    }

    /// Which of a session's things are in quarantine and could go back.
    pub fn held_of_session(&self, id: &str) -> Result<Vec<String>> {
        let session = self
            .sessions(usize::MAX)?
            .into_iter()
            .find(|session| session.id == id)
            .ok_or_else(|| crate::ScuttleError::not_found("that cleanup"))?;
        let held: HashSet<String> = self.held_quarantine()?.into_iter().map(|r| r.id).collect();
        // `entries` stops at what is shown, so ask for all of them.
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT item_id FROM cleanup_history WHERE session_id = ?1 AND item_id IS NOT NULL",
        )?;
        let rows = statement.query_map(params![session.id], |row| row.get::<_, String>(0))?;
        let mut ids: Vec<String> = rows.flatten().filter(|id| held.contains(id)).collect();
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    /// Forget what was done. What is in quarantine stays there, and can still
    /// be put back.
    pub fn clear_history(&self) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM cleanup_history", [])?;
        tx.execute("DELETE FROM cleanup_sessions", [])?;
        tx.commit()?;
        Ok(())
    }
}

fn summed_up(
    session: Session,
    entries: Vec<HistoryEntry>,
    held: &HashSet<String>,
) -> SessionSummary {
    let mut projects: Vec<String> = Vec::new();
    let mut categories: Vec<Category> = Vec::new();
    let is_held = |entry: &HistoryEntry| entry.item_id.as_ref().is_some_and(|id| held.contains(id));
    for entry in &entries {
        if let Some(project) = &entry.project {
            if !projects.contains(project) {
                projects.push(project.clone());
            }
        }
        if !categories.contains(&entry.category) {
            categories.push(entry.category);
        }
    }
    projects.sort_by_key(|name| name.to_lowercase());
    SessionSummary {
        started_unix: entries
            .iter()
            .map(|e| e.at_unix)
            .chain([session.started_unix])
            .min()
            .unwrap_or_default(),
        items: entries.len() as u64,
        bytes: entries.iter().map(|e| e.size).sum(),
        restorable: if session.action == Action::Quarantine {
            entries.iter().filter(|e| is_held(e)).count() as u64
        } else {
            0
        },
        entries: entries
            .into_iter()
            .take(SHOWN_IN_ONE)
            .map(|entry| SessionEntry {
                held: is_held(&entry),
                entry,
            })
            .collect(),
        id: session.id,
        source: session.source,
        profile: session.profile,
        action: session.action,
        finished_unix: session.finished_unix,
        skipped: session.skipped,
        failed: session.failed,
        problems: session.problems,
        projects,
        categories,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, action: &str, at: i64, session: Option<&str>) -> HistoryEntry {
        HistoryEntry {
            id: id.into(),
            action: action.into(),
            display_name: id.into(),
            category: Category::DeveloperDebris,
            size: 10,
            at_unix: at,
            outcome: "held".into(),
            session_id: session.map(str::to_string),
            item_id: None,
            project: Some("silakbo".into()),
        }
    }

    #[test]
    fn what_was_asked_for_together_is_shown_together() {
        let store = Store::in_memory().unwrap();
        for (id, at) in [("a", 100), ("b", 5_000)] {
            store
                .record_history(&entry(id, "quarantine", at, Some("one")))
                .unwrap();
        }
        store
            .record_history(&entry("c", "quarantine", 5_001, Some("two")))
            .unwrap();
        store
            .save_session(&Session {
                id: "one".into(),
                source: Source::Cli,
                profile: Some(Profile::Developer),
                action: Action::Quarantine,
                started_unix: 90,
                finished_unix: 5_000,
                skipped: 1,
                failed: 0,
                problems: vec![Problem {
                    name: "target".into(),
                    message: "cargo is using it".into(),
                }],
            })
            .unwrap();

        let all = store.sessions(10).unwrap();
        assert_eq!(all.len(), 2);
        // Never written down, because something cut it off.
        assert_eq!((all[0].id.as_str(), all[0].items), ("two", 1));
        let one = &all[1];
        assert_eq!((one.items, one.bytes, one.skipped), (2, 20, 1));
        assert_eq!(one.source, Source::Cli);
        assert_eq!(one.profile, Some(Profile::Developer));
        assert_eq!(one.projects, ["silakbo"]);
        assert_eq!(one.problems[0].message, "cargo is using it");
        assert_eq!(one.started_unix, 90);
    }

    #[test]
    fn entries_from_before_sessions_go_by_when_and_what() {
        let store = Store::in_memory().unwrap();
        for (id, action, at) in [
            ("a", "quarantine", 1_000),
            ("b", "quarantine", 1_060),
            ("c", "restore", 1_070),
            ("d", "quarantine", 1_110),
            ("e", "quarantine", 9_000),
        ] {
            store.record_history(&entry(id, action, at, None)).unwrap();
        }
        let all: Vec<(Action, u64)> = store
            .sessions(10)
            .unwrap()
            .iter()
            .map(|s| (s.action, s.items))
            .collect();
        assert_eq!(
            all,
            [
                (Action::Quarantine, 1),
                (Action::Quarantine, 3),
                (Action::Restore, 1)
            ]
        );
    }

    #[test]
    fn a_request_nothing_came_of_is_still_part_of_the_history() {
        let store = Store::in_memory().unwrap();
        store
            .save_session(&Session {
                id: "none".into(),
                source: Source::App,
                profile: None,
                action: Action::Quarantine,
                started_unix: 1,
                finished_unix: 2,
                skipped: 0,
                failed: 3,
                problems: Vec::new(),
            })
            .unwrap();
        let all = store.sessions(10).unwrap();
        assert_eq!((all.len(), all[0].items, all[0].failed), (1, 0, 3));
        store.clear_history().unwrap();
        assert!(store.sessions(10).unwrap().is_empty());
    }
}
