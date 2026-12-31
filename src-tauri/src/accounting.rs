//! Adding up findings without counting any space twice.
//!
//! Findings overlap on purpose. An old incremental cache is worth offering on
//! its own, and it also sits inside the debug build that is offered as a
//! whole; a large file can be a duplicate too. Every total a person sees goes
//! through here, so none of them promises the same gigabyte twice.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::model::{CleanupCandidate, TargetKind};

/// The folders and files a finding would move, with the space each gives back.
fn shares(candidate: &CleanupCandidate) -> Vec<(PathBuf, u64)> {
    if candidate.target_kind == TargetKind::Set {
        return candidate
            .details
            .parts
            .iter()
            .map(|part| (candidate.path.join(&part.rel), part.size))
            .collect();
    }
    if candidate.group.len() > 1 {
        // One of a group always stays. Which one is the person's choice; the
        // sum is the same for identical files, and `size` already is that sum.
        let kept = candidate
            .group
            .iter()
            .position(|member| member.suggested_keep)
            .unwrap_or(0);
        return candidate
            .group
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != kept)
            .map(|(_, member)| (member.path.clone(), member.size))
            .collect();
    }
    vec![(candidate.path.clone(), candidate.size)]
}

/// Space all of these would give back together.
pub fn union_bytes<'a>(candidates: impl IntoIterator<Item = &'a CleanupCandidate>) -> u64 {
    let mut all: Vec<(PathBuf, u64)> = candidates.into_iter().flat_map(shares).collect();
    // Component order puts a folder directly before everything inside it.
    all.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut total = 0u64;
    let mut top: Option<&Path> = None;
    for (path, size) in &all {
        if top.is_some_and(|top| path.starts_with(top)) {
            continue;
        }
        total = total.saturating_add(*size);
        top = Some(path);
    }
    total
}

/// For each finding that lies entirely inside another, the closest such other.
/// Choosing the outer one already includes the inner one.
pub fn enclosing(candidates: &[CleanupCandidate]) -> HashMap<String, String> {
    let shares: Vec<Vec<(PathBuf, u64)>> = candidates.iter().map(shares).collect();
    let mut claimed: HashMap<&Path, Vec<usize>> = HashMap::new();
    for (index, paths) in shares.iter().enumerate() {
        for (path, _) in paths {
            claimed.entry(path.as_path()).or_default().push(index);
        }
    }

    let mut enclosing = HashMap::new();
    for (index, paths) in shares.iter().enumerate() {
        let mut around: Option<BTreeSet<usize>> = None;
        for (path, _) in paths {
            let here: BTreeSet<usize> = path
                .ancestors()
                .filter_map(|ancestor| claimed.get(ancestor))
                .flatten()
                .copied()
                .filter(|other| *other != index)
                .collect();
            around = Some(match around {
                Some(known) => known.intersection(&here).copied().collect(),
                None => here,
            });
            if around.as_ref().is_some_and(BTreeSet::is_empty) {
                break;
            }
        }
        let closest = around
            .unwrap_or_default()
            .into_iter()
            // Two findings about exactly the same thing would each enclose the
            // other; the larger one, or else the first, is the outer.
            .filter(|other| {
                (candidates[*other].size, std::cmp::Reverse(*other))
                    > (candidates[index].size, std::cmp::Reverse(index))
            })
            .min_by_key(|other| candidates[*other].size);
        if let Some(other) = closest {
            enclosing.insert(candidates[index].id.clone(), candidates[other].id.clone());
        }
    }
    enclosing
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{GroupMember, Part};

    fn at(id: &str, path: &str, size: u64) -> CleanupCandidate {
        CleanupCandidate {
            size,
            ..crate::model::testing::candidate(id, path)
        }
    }

    fn set(id: &str, path: &str, parts: &[(&str, u64)]) -> CleanupCandidate {
        let mut candidate = at(id, path, parts.iter().map(|p| p.1).sum());
        candidate.target_kind = TargetKind::Set;
        candidate.details.parts = parts
            .iter()
            .map(|(rel, size)| Part {
                rel: (*rel).into(),
                is_dir: true,
                size: *size,
            })
            .collect();
        candidate
    }

    #[test]
    fn a_piece_inside_a_whole_is_counted_once() {
        let all = [
            at("debug", "/w/app/target/debug", 100),
            at("incremental", "/w/app/target/debug/incremental", 40),
            at("release", "/w/app/target/release", 7),
            // Not inside `debug`, whatever the letters say.
            at("other", "/w/app/target/debug-old", 5),
        ];
        assert_eq!(union_bytes(&all), 112);
        assert_eq!(union_bytes(&all[1..]), 52);
        let inside = enclosing(&all);
        assert_eq!(inside.get("incremental").map(String::as_str), Some("debug"));
        assert_eq!(inside.len(), 1);
    }

    #[test]
    fn a_set_covers_only_its_own_parts() {
        let all = [
            set(
                "build",
                "/w/app",
                &[("target/debug/deps", 50), ("target/debug/incremental", 30)],
            ),
            at("incremental", "/w/app/target/debug/incremental", 30),
            at("bundle", "/w/app/target/debug/bundle", 9),
        ];
        assert_eq!(union_bytes(&all), 89);
        let inside = enclosing(&all);
        assert_eq!(inside.get("incremental").map(String::as_str), Some("build"));
        assert!(!inside.contains_key("bundle"));
        assert!(!inside.contains_key("build"));
    }

    #[test]
    fn the_closest_of_several_layers_is_the_one_named() {
        let all = [
            at("target", "/w/target", 100),
            at("debug", "/w/target/debug", 60),
            at("incremental", "/w/target/debug/incremental", 20),
        ];
        let inside = enclosing(&all);
        assert_eq!(inside["incremental"], "debug");
        assert_eq!(inside["debug"], "target");
        assert_eq!(union_bytes(&all), 100);
    }

    #[test]
    fn two_accounts_of_the_same_thing_do_not_enclose_each_other() {
        let all = [at("a", "/w/x", 10), at("b", "/w/x", 10)];
        let inside = enclosing(&all);
        assert_eq!(inside.len(), 1);
        assert_eq!(inside["b"], "a");
        assert_eq!(union_bytes(&all), 10);
    }

    #[test]
    fn one_of_a_group_of_copies_always_stays() {
        let member = |path: &str, suggested_keep| GroupMember {
            path: path.into(),
            size: 10,
            modified_unix: None,
            suggested_keep,
        };
        let mut copies = at("copies", "/d/a.zip", 20);
        copies.group = vec![
            member("/d/a.zip", false),
            member("/d/b.zip", true),
            member("/d/c.zip", false),
        ];
        let large = at("large", "/d/a.zip", 10);
        assert_eq!(union_bytes([&copies]), 20);
        assert_eq!(union_bytes([&copies, &large]), 20);
    }
}
