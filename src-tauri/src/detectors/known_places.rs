//! Folders that belong to a tool, a launcher or the system instead of to a
//! project: caches, temporary files, logs, and what games and coding agents
//! left behind.
//!
//! Like projects, these are understood in [`crate::workshop`]. Each piece says
//! which program made it and why it is no longer needed.

use crate::model::Category;
use crate::safety::paths;
use crate::scanning::measure::Effort;
use crate::scanning::{CandidateSink, Detector, ScanContext};
use crate::workshop::{self, Ground, Place};

use super::workshop::{emit, look_around};

pub struct KnownPlacesDetector {
    effort: Effort,
}

impl KnownPlacesDetector {
    pub fn new() -> Self {
        Self {
            effort: Effort::Foreground,
        }
    }

    /// The same work on one quiet thread, for checks nobody is waiting for.
    pub fn unhurried() -> Self {
        Self {
            effort: Effort::Background,
        }
    }
}

impl Default for KnownPlacesDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl Detector for KnownPlacesDetector {
    fn id(&self) -> &'static str {
        "known_places"
    }

    fn category(&self) -> Category {
        Category::Temporary
    }

    fn rummaging_note(&self) -> &'static str {
        "Looking where programs forget things"
    }

    fn probe(&mut self, ctx: &ScanContext, sink: &mut dyn CandidateSink) {
        let cancel = || ctx.cancelled();
        let look = look_around(ctx, self.effort, &cancel);
        for library in &ctx.around.games {
            for gap in &library.gaps {
                ctx.note_incomplete(gap.clone());
            }
        }
        for known in workshop::known_places(&ctx.around, ctx.options.include_developer_debris) {
            if ctx.cancelled() {
                return;
            }
            let asked_for = ctx.options.everywhere || ctx.root_of(&known.root).is_some();
            if !asked_for
                || ctx.ignores.sets_aside(&known.root)
                || ctx.is_behind_a_link(&known.root)
            {
                continue;
            }
            let Some(place) = Place::read(&known.root) else {
                continue;
            };
            ctx.looking_at(known.origin.name.clone());
            let ground = Ground {
                root: known.root.clone(),
                worktree: None,
                last_active_unix: None,
            };
            for unit in workshop::recognise_known(&place, &look) {
                let base = unit.base.clone();
                if emit(unit, &place, &ground, known.origin.clone(), &look, sink)
                    && !ctx
                        .options
                        .all_roots()
                        .iter()
                        .any(|root| paths::is_strictly_within(&base, root))
                {
                    ctx.note_build_folder(&base);
                }
            }
        }
    }
}
