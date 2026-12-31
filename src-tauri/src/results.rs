//! What a person is shown after a scan.
//!
//! Findings arrive one by one, but nobody thinks in findings: they think "the
//! Silakbo project" or "that game I removed". This puts them together by what
//! they belong to and adds them up, so that no figure on screen counts the
//! same space twice and none of them calls something recommended that is not.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;

use crate::accounting::{enclosing, union_bytes};
use crate::model::{Category, Cleanup, CleanupCandidate, Origin, OriginKind, RecommendedAction};
use crate::safety::assess::Eligibility;

/// The three answers there are to "can this go?".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Strong evidence that nobody misses it, or that it can be made again.
    Recommended,
    /// May well be unnecessary, but somebody has to decide.
    Review,
    /// Scuttle will not move it.
    Protected,
}

pub fn level_of(candidate: &CleanupCandidate) -> Level {
    match candidate.assessment.eligibility {
        Eligibility::Suggested => Level::Recommended,
        Eligibility::ByChoice | Eligibility::ExplicitOnly => Level::Review,
        Eligibility::Blocked => Level::Protected,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Tally {
    pub count: u64,
    pub bytes: u64,
    /// Some of it could not be measured, so there is at least this much.
    pub at_least: bool,
}

/// `review` is what looking through the rest could add to `recommended`: a
/// whole build is worth its size less the old parts of it that are already
/// recommended. The first two together are what could be freed.
///
/// `noticed` can be chosen like anything up for review, but nothing speaks for
/// it being unnecessary: a large film is large, and that is all Scuttle knows.
/// Adding those to what could be freed would promise somebody their own files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Totals {
    pub recommended: Tally,
    pub review: Tally,
    pub noticed: Tally,
    pub protected: Tally,
}

/// Nothing speaks for it being unnecessary: it is large, old or unfamiliar,
/// and that is all Scuttle knows. What it recognised, and can say the price
/// of, is never that, however little it would vouch for it. Neither is a file
/// that is there more than once.
pub fn only_noticed(finding: &CleanupCandidate) -> bool {
    finding.recommended_action == RecommendedAction::InspectOnly
        && finding.details.cleanup.is_none()
        && finding.category != Category::Copies
}

impl Totals {
    pub(crate) fn of<'a>(findings: impl Iterator<Item = &'a CleanupCandidate>) -> Totals {
        let mut by: [Vec<&CleanupCandidate>; 4] = Default::default();
        for finding in findings {
            by[match level_of(finding) {
                Level::Recommended => 0,
                Level::Review if !only_noticed(finding) => 1,
                Level::Review => 2,
                Level::Protected => 3,
            }]
            .push(finding);
        }
        let tally = |findings: &[&CleanupCandidate], bytes: u64| Tally {
            count: findings.len() as u64,
            bytes,
            at_least: findings.iter().any(|c| c.size_is_floor()),
        };
        let [recommended, review, noticed, protected] = &by;
        let first = union_bytes(recommended.iter().copied());
        let second = union_bytes(recommended.iter().chain(review).copied());
        let third = union_bytes(recommended.iter().chain(review).chain(noticed).copied());
        Totals {
            recommended: tally(recommended, first),
            review: tally(review, second.saturating_sub(first)),
            noticed: tally(noticed, third.saturating_sub(second)),
            protected: tally(protected, union_bytes(protected.iter().copied())),
        }
    }

    /// Everything that could be freed.
    pub fn potential(&self) -> u64 {
        self.recommended.bytes.saturating_add(self.review.bytes)
    }

    /// The one figure worth showing: what could be freed, or, where that is
    /// nothing at all, how much there is to know about.
    pub fn figure(&self) -> u64 {
        if self.recommended.count + self.review.count > 0 {
            self.potential()
        } else {
            self.noticed.bytes
        }
    }

    fn count(&self) -> u64 {
        self.recommended.count + self.review.count + self.noticed.count + self.protected.count
    }

    /// Order on screen: what could be freed first, then what is merely large.
    fn weight(&self) -> (u64, u64, u64) {
        (self.potential(), self.noticed.bytes, self.protected.bytes)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CategorySummary {
    pub category: Category,
    pub title: &'static str,
    pub totals: Totals,
}

/// Everything found about one project, game, application or tool. Findings
/// that belong to nothing in particular are together with their own kind.
#[derive(Debug, Clone, Serialize)]
pub struct Group {
    /// The same for as long as the scan is.
    pub id: String,
    pub title: String,
    pub origin: Option<Origin>,
    /// The drive it is on, unless that is the one the home folder is on.
    pub drive: Option<String>,
    /// What most of it is.
    pub category: Category,
    pub last_active_unix: Option<i64>,
    /// What clearing it means for whoever uses it next.
    pub note: Option<String>,
    pub totals: Totals,
    /// How many there are. `items` has the largest of them.
    pub count: u64,
    pub items: Vec<CleanupCandidate>,
}

/// Cap on how many findings of one group cross to the window at once. Nobody
/// scrolls past two hundred screenshots, and every total is still exact.
const MAX_ITEMS: usize = 200;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Results {
    pub totals: Totals,
    pub categories: Vec<CategorySummary>,
    pub groups: Vec<Group>,
}

pub fn arrange(mut findings: Vec<CleanupCandidate>, home: &Path) -> Results {
    let around = enclosing(&findings);
    for finding in &mut findings {
        finding.within = around.get(&finding.id).cloned();
    }

    let mut categories: Vec<CategorySummary> = Category::ALL
        .into_iter()
        .map(|category| CategorySummary {
            category,
            title: category.title(),
            totals: Totals::of(findings.iter().filter(|c| c.category == category)),
        })
        .filter(|summary| summary.totals.count() > 0)
        .collect();
    categories.sort_by_key(|c| std::cmp::Reverse(c.totals.weight()));

    let totals = Totals::of(findings.iter());
    let mut order: Vec<String> = Vec::new();
    let mut together: HashMap<String, Vec<CleanupCandidate>> = HashMap::new();
    for finding in findings {
        let key = group_key(&finding);
        let members = together.entry(key.clone()).or_default();
        if members.is_empty() {
            order.push(key);
        }
        members.push(finding);
    }
    let mut groups: Vec<Group> = order
        .into_iter()
        .filter_map(|id| {
            let members = together.remove(&id)?;
            Some(group(id, members, home))
        })
        .collect();
    groups.sort_by(|a, b| {
        b.totals
            .weight()
            .cmp(&a.totals.weight())
            .then_with(|| a.title.cmp(&b.title))
    });

    Results {
        totals,
        categories,
        groups,
    }
}

fn group_key(finding: &CleanupCandidate) -> String {
    if let Some(origin) = &finding.details.origin {
        return match &origin.path {
            Some(path) => format!("at:{}", path.display()),
            None => format!("{:?}:{}", origin.kind, origin.name),
        };
    }
    match &finding.associated_app {
        Some(app) => format!("Application:{app}"),
        None => format!("kind:{}", finding.category.slug()),
    }
}

fn group(id: String, mut items: Vec<CleanupCandidate>, home: &Path) -> Group {
    items.sort_by(|a, b| {
        b.size
            .cmp(&a.size)
            .then_with(|| a.display_name.cmp(&b.display_name))
    });
    let mut weight: Vec<(Category, u64)> = Vec::new();
    for item in &items {
        // By count as well, for things that are all empty or unmeasured.
        let share = item.size.saturating_add(1);
        match weight.iter_mut().find(|(c, _)| *c == item.category) {
            Some((_, bytes)) => *bytes = bytes.saturating_add(share),
            None => weight.push((item.category, share)),
        }
    }
    let category = weight
        .iter()
        .max_by_key(|(_, bytes)| *bytes)
        .map_or(Category::Oddments, |(category, _)| *category);
    let origin = items.iter().find_map(|i| i.details.origin.clone());
    let title = match (&origin, &items[0].associated_app) {
        (Some(origin), _) => origin.name.clone(),
        (None, Some(app)) => app.clone(),
        (None, None) => category.title().to_string(),
    };
    let last_active_unix = match &origin {
        Some(origin) if matches!(origin.kind, OriginKind::Project | OriginKind::Worktree) => {
            origin.last_active_unix
        }
        _ => items.iter().filter_map(|i| i.modified_unix).max(),
    };
    let place = origin
        .as_ref()
        .and_then(|o| o.path.as_deref())
        .unwrap_or(&items[0].path);
    let drive = drive_of(place, home);
    let totals = Totals::of(items.iter());
    let note = trade_off(&items);
    let count = items.len() as u64;
    items.truncate(MAX_ITEMS);
    for item in &mut items {
        // What the gate needs to look again is in the database, and the list
        // of pieces is fetched when somebody opens one finding.
        item.details.facts = None;
        item.details.parts = Vec::new();
    }
    Group {
        id,
        title,
        origin,
        drive,
        category,
        last_active_unix,
        note,
        totals,
        count,
        items,
    }
}

/// What anyone who goes on using this will notice.
fn trade_off(items: &[CleanupCandidate]) -> Option<String> {
    let kinds: Vec<Cleanup> = items
        .iter()
        .filter(|i| level_of(i) != Level::Protected)
        .filter_map(|i| i.details.cleanup)
        .collect();
    let any = |kind: Cleanup| kinds.contains(&kind);
    let mut say = Vec::new();
    if any(Cleanup::Rebuild) {
        say.push("After removing a build, the next one starts from the beginning.");
    } else if any(Cleanup::Cache) {
        say.push("The next build or check takes a little longer while caches fill up again.");
    }
    if any(Cleanup::Download) {
        say.push("Some of it would have to be downloaded again.");
    }
    if say.is_empty() && any(Cleanup::Obsolete) {
        say.push("Nothing uses these any more.");
    }
    (!say.is_empty()).then(|| say.join(" "))
}

/// The name of the drive something is on, unless home is on it too.
#[cfg(not(windows))]
pub(crate) fn drive_of(path: &Path, home: &Path) -> Option<String> {
    let named = |path: &Path| {
        let mut parts = path.strip_prefix("/Volumes").ok()?.components();
        Some(parts.next()?.as_os_str().to_string_lossy().into_owned())
    };
    named(path).filter(|name| named(home).as_ref() != Some(name))
}

#[cfg(windows)]
pub(crate) fn drive_of(path: &Path, home: &Path) -> Option<String> {
    use std::path::{Component, Prefix};
    let letter = |path: &Path| match path.components().next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                Some(letter.to_ascii_uppercase())
            }
            _ => None,
        },
        _ => None,
    };
    letter(path)
        .filter(|found| letter(home) != Some(*found))
        .map(|found| format!("{}:", found as char))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Details, Disk, Part, TargetKind};

    fn finding(id: &str, path: &str, size: u64, level: Level) -> CleanupCandidate {
        let mut c = crate::model::testing::candidate(id, path);
        c.size = size;
        c.assessment.eligibility = match level {
            Level::Recommended => Eligibility::Suggested,
            Level::Review => Eligibility::ByChoice,
            Level::Protected => Eligibility::Blocked,
        };
        c
    }

    fn of_project(mut c: CleanupCandidate, name: &str, cleanup: Cleanup) -> CleanupCandidate {
        c.category = Category::DeveloperDebris;
        c.details = Details {
            origin: Some(Origin {
                kind: OriginKind::Project,
                name: name.into(),
                path: Some(format!("/home/me/Code/{name}").into()),
                detail: None,
                active: Some(true),
                last_active_unix: Some(900),
            }),
            cleanup: Some(cleanup),
            ..c.details
        };
        c
    }

    #[test]
    fn a_project_is_one_group_and_space_inside_other_space_counts_once() {
        let target = "/home/me/Code/silakbo/target";
        let whole = of_project(
            finding("whole", &format!("{target}/debug"), 80, Level::Review),
            "silakbo",
            Cleanup::Rebuild,
        );
        let mut old = of_project(
            finding("old", &format!("{target}/debug"), 30, Level::Recommended),
            "silakbo",
            Cleanup::Obsolete,
        );
        old.target_kind = TargetKind::Set;
        old.details.parts = vec![Part {
            rel: "build/a/1".into(),
            is_dir: true,
            size: 30,
        }];
        let release = of_project(
            finding(
                "release",
                &format!("{target}/release"),
                10,
                Level::Recommended,
            ),
            "silakbo",
            Cleanup::Rebuild,
        );
        let shot = finding("shot", "/home/me/Desktop/a.png", 5, Level::Review);
        let results = arrange(vec![shot, whole, old, release], Path::new("/home/me"));

        assert_eq!(results.groups.len(), 2);
        let silakbo = &results.groups[0];
        assert_eq!((silakbo.title.as_str(), silakbo.count), ("silakbo", 3));
        assert_eq!(silakbo.totals.recommended.bytes, 40);
        assert_eq!(silakbo.totals.review.bytes, 50, "what the rest of it adds");
        assert_eq!(silakbo.last_active_unix, Some(900));
        assert!(silakbo
            .note
            .as_ref()
            .unwrap()
            .contains("from the beginning"));
        let within = |id: &str| {
            let item = silakbo.items.iter().find(|i| i.id == id).unwrap();
            item.within.clone()
        };
        assert_eq!(within("old").as_deref(), Some("whole"));
        assert_eq!(within("release"), None);
        assert_eq!(results.totals.potential(), 95);
        assert_eq!(results.categories[0].category, Category::DeveloperDebris);
        assert_eq!(results.categories[0].totals.potential(), 90);
    }

    #[test]
    fn what_scuttle_will_not_move_is_never_part_of_what_could_be_freed() {
        let results = arrange(
            vec![
                finding("tree", "/home/me/Code/wt", 700, Level::Protected),
                finding("file", "/home/me/big.bin", 3, Level::Review),
            ],
            Path::new("/home/me"),
        );
        assert_eq!(results.totals.potential(), 3);
        assert_eq!(results.totals.protected.count, 1);
        assert_eq!(results.totals.protected.bytes, 700);
    }

    #[test]
    fn what_is_known_is_never_only_noticed_whoever_vouches_for_it() {
        let mut unsure = finding("f", "/h/thing", 5, Level::Review);
        unsure.recommended_action = RecommendedAction::InspectOnly;
        assert!(only_noticed(&unsure));

        // The build of a project without a repository, say. Scuttle is less
        // sure about it, but it knows what it is and what clearing it takes.
        let build = of_project(unsure.clone(), "app", Cleanup::Rebuild);
        assert!(!only_noticed(&build));
        let mut copies = unsure;
        copies.category = Category::Copies;
        assert!(!only_noticed(&copies));
        let results = arrange(vec![build, copies], Path::new("/h"));
        assert_eq!(
            (results.totals.review.count, results.totals.noticed.count),
            (2, 0)
        );
    }

    #[test]
    fn a_large_film_is_noticed_and_not_promised_back() {
        let mut film = finding("film", "/home/me/Movies/film.mov", 40, Level::Review);
        film.recommended_action = RecommendedAction::InspectOnly;
        film.category = Category::HeavyStrays;
        let mut copy = finding("copy", "/home/me/Downloads/a (1).zip", 2, Level::Review);
        copy.category = Category::Copies;
        let results = arrange(vec![film, copy], Path::new("/home/me"));
        assert_eq!(results.totals.potential(), 2);
        assert_eq!(
            (results.totals.noticed.count, results.totals.noticed.bytes),
            (1, 40)
        );
        assert_eq!(
            results.groups[0].items[0].id, "copy",
            "what may go comes first"
        );
    }

    #[test]
    fn a_partial_measurement_makes_every_total_with_it_a_minimum() {
        let mut half = finding("half", "/home/me/Code/x/target", 4, Level::Recommended);
        half.details.disk = Some(Disk {
            partial: true,
            ..Disk::default()
        });
        let results = arrange(vec![half], Path::new("/home/me"));
        assert!(results.totals.recommended.at_least);
        assert!(!results.totals.review.at_least);
    }

    #[test]
    fn a_long_list_is_cut_short_and_its_totals_are_not() {
        let shots: Vec<_> = (0..450)
            .map(|i| {
                finding(
                    &format!("{i}"),
                    &format!("/home/me/{i}.png"),
                    2,
                    Level::Review,
                )
            })
            .collect();
        let results = arrange(shots, Path::new("/home/me"));
        let group = &results.groups[0];
        assert_eq!((group.count, group.items.len()), (450, MAX_ITEMS));
        assert_eq!(group.totals.review.bytes, 900);
    }

    #[cfg(not(windows))]
    #[test]
    fn another_drive_is_named_and_the_one_with_home_on_it_is_not() {
        let home = Path::new("/Users/me");
        assert_eq!(
            drive_of(Path::new("/Volumes/Work/a"), home).as_deref(),
            Some("Work")
        );
        assert_eq!(drive_of(Path::new("/Users/me/a"), home), None);
        let external = Path::new("/Volumes/Home/me");
        assert_eq!(drive_of(Path::new("/Volumes/Home/x"), external), None);
    }

    #[cfg(windows)]
    #[test]
    fn another_drive_is_named_and_the_one_with_home_on_it_is_not() {
        let home = Path::new(r"C:\Users\me");
        assert_eq!(
            drive_of(Path::new(r"D:\Code\a"), home).as_deref(),
            Some("D:")
        );
        assert_eq!(drive_of(Path::new(r"c:\Code\a"), home), None);
    }
}
