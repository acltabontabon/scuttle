//! Folders that belong to a tool, a launcher or the system instead of to a
//! project.
//!
//! Each has an address its owner documents, and holds things of very different
//! worth side by side: a coding agent keeps its logs next to every
//! conversation you had with it. So nothing here is ever about the folder as a
//! whole. The modules below name the pieces they understand, in the same terms
//! as everything else the workshop recognises, and say nothing about the rest.

use std::path::{Path, PathBuf};

use super::{agents, git, launchers, litter, stores, Look, Place, Unit};
use crate::model::{Origin, OriginKind};
use crate::platform::Surroundings;

/// One such folder, and whose it is.
#[derive(Debug, Clone)]
pub struct Known {
    pub root: PathBuf,
    pub origin: Origin,
}

impl Known {
    pub(super) fn tool(name: &str, root: PathBuf) -> Known {
        Known::of(OriginKind::Tool, name, root)
    }

    pub(super) fn of(kind: OriginKind, name: &str, root: PathBuf) -> Known {
        Known {
            origin: Origin {
                kind,
                name: name.to_string(),
                path: Some(root.clone()),
                detail: None,
                active: None,
                last_active_unix: None,
            },
            root,
        }
    }
}

/// All of them, whether or not they exist on this computer. What coding agents
/// and package managers keep only comes into it when developer cleanup is on.
pub fn places(around: &Surroundings, developer: bool) -> Vec<Known> {
    let mut places = litter::places(around);
    places.extend(launchers::places(around));
    if developer {
        places.extend(agents::places(around));
        places.extend(stores::places(around));
    }
    places
}

/// Is this one of the recognisers below, and not one for projects?
pub(super) fn speaks(recogniser: &str) -> bool {
    [agents::ID, stores::ID, litter::ID, launchers::ID].contains(&recogniser)
}

/// Whose one of these places is, for something recognised in it.
pub(super) fn owner_of(place: &Path, recogniser: &str, look: &Look<'_>) -> Option<Origin> {
    speaks(recogniser)
        .then(|| places(&look.around, true))?
        .into_iter()
        .find(|known| known.root == place)
        .map(|known| known.origin)
}

/// Everything recognised in one of them.
pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let mut units = Vec::new();
    for recogniser in [
        agents::recognise,
        stores::recognise,
        litter::recognise,
        launchers::recognise,
    ] {
        if (look.cancel)() {
            break;
        }
        units.extend(recogniser(place, look));
    }
    units
}

/// Where coding agents put checkouts, below the home folder.
const CHECKOUTS: [(&str, &str); 4] = [
    (".codex/worktrees", "Codex"),
    (".cursor/worktrees", "Cursor"),
    (".grok/worktrees", "Grok"),
    (".local/share/opencode/worktree", "OpenCode"),
];

/// Where coding agents put checkouts and throwaway projects of their own.
/// These are looked through like any folder of projects.
pub fn checkouts_of_agents(around: &Surroundings) -> Vec<PathBuf> {
    CHECKOUTS
        .iter()
        .map(|(rel, _)| around.place(around.home.join(rel)))
        .chain(around.sessions.clone())
        .filter(|folder| git::real_dir(folder))
        .collect()
}

/// The agent whose habit it is to put a checkout or a project at such a path.
pub fn agent_behind(path: &Path, around: &Surroundings) -> Option<&'static str> {
    if around
        .sessions
        .as_ref()
        .is_some_and(|sessions| crate::safety::paths::is_within(path, sessions))
    {
        return Some("Claude Code");
    }
    let in_checkouts = |(rel, _): &&(&str, &str)| {
        crate::safety::paths::is_within(path, &around.place(around.home.join(rel)))
    };
    if let Some((_, agent)) = CHECKOUTS.iter().find(in_checkouts) {
        return Some(agent);
    }
    let parts = crate::safety::paths::folded_components(path);
    parts.windows(2).find_map(|pair| {
        if !matches!(pair[1].as_str(), "worktrees" | "worktree") {
            return None;
        }
        Some(match pair[0].as_str() {
            ".claude" => "Claude Code",
            ".codex" => "Codex",
            ".cursor" => "Cursor",
            ".gemini" => "Gemini CLI",
            ".grok" => "Grok",
            "opencode" | ".opencode" => "OpenCode",
            _ => return None,
        })
    })
}

/// What is directly in `folder` and has not been written to for `days`,
/// everything inside included. `wanted` is given the name in lower case, and
/// whether it is a folder.
pub(super) fn quiet_entries(
    folder: &Path,
    days: u32,
    look: &Look<'_>,
    wanted: impl Fn(&str, bool) -> bool,
) -> Vec<String> {
    let Some(place) = Place::read(folder) else {
        return Vec::new();
    };
    let long_ago = |at: Option<i64>| {
        at.is_some_and(|at| look.now_unix - at >= i64::from(days) * crate::clock::DAY)
    };
    let mut quiet: Vec<String> = place
        .files()
        .filter(|name| wanted(&name.to_lowercase(), false))
        .filter(|name| long_ago(look.modified(&folder.join(name))))
        .map(str::to_string)
        .collect();
    let folders: Vec<&str> = place
        .dirs()
        .filter(|name| wanted(&name.to_lowercase(), true))
        .collect();
    if !folders.is_empty() {
        let tree = look.tree(folder);
        quiet.extend(
            folders
                .into_iter()
                .filter(|name| long_ago(tree.at(name).and_then(|t| t.newest_unix)))
                .map(str::to_string),
        );
    }
    quiet
}

/// Is the drive a path was on still connected? When it is not, nothing can be
/// said about what the path stood for.
pub(super) fn drive_is_there(path: &Path) -> bool {
    use std::path::Component;
    let mut parts = path.components();
    match parts.next() {
        Some(Component::Prefix(prefix)) => {
            let mut root = PathBuf::from(prefix.as_os_str());
            root.push(std::path::MAIN_SEPARATOR_STR);
            root.exists()
        }
        Some(Component::RootDir) => {
            let mount: PathBuf = match path.strip_prefix("/Volumes") {
                Ok(rest) => Path::new("/Volumes").join(
                    rest.components()
                        .next()
                        .map_or(PathBuf::new(), |name| PathBuf::from(name.as_os_str())),
                ),
                Err(_) => return true,
            };
            mount.exists()
        }
        _ => false,
    }
}
