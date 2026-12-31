//! Archives that have already been unpacked right beside themselves.
//!
//! A zip file ends with a list of what is in it, so finding out whether all of
//! that is also next to it takes one short read and a look at each file. Only
//! when every name and every size matches are the unpacked files read, and
//! compared with the checksums in the list. Nothing is ever unpacked.
//!
//! It is still somebody's file, so this is something to look at and never
//! something Scuttle suggests by itself.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::naming::display_name;
use crate::evidence::EvidenceKind;
use crate::model::{Category, Risk};
use crate::quarantine::fsx::{self, EntryKind, Stat};
use crate::scanning::{CandidateSink, Detector, FileEntry, Finding, ScanContext};
use crate::workshop::git;

const WORTH_MENTIONING: u64 = 5 * 1024 * 1024;
/// More than this is not an archive somebody unpacked into their Downloads.
const MAX_FILES: usize = 200_000;
const MAX_LIST_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Default)]
pub struct UnpackedArchiveDetector {
    archives: Vec<FileEntry>,
}

impl UnpackedArchiveDetector {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Detector for UnpackedArchiveDetector {
    fn id(&self) -> &'static str {
        "archives"
    }

    fn category(&self) -> Category {
        Category::Installers
    }

    fn rummaging_note(&self) -> &'static str {
        "Checking for archives already unpacked"
    }

    fn observe(&mut self, entry: &FileEntry, ctx: &ScanContext) {
        if !entry.is_dir
            && entry.extension() == Some("zip")
            && entry.on_disk >= WORTH_MENTIONING
            && !ctx.is_application_managed(&entry.path)
        {
            self.archives.push(entry.clone());
        }
    }

    fn finish(&mut self, ctx: &ScanContext, sink: &mut dyn CandidateSink) {
        for entry in std::mem::take(&mut self.archives) {
            if ctx.cancelled() {
                return;
            }
            // In a repository it is part of a project, unpacked or not.
            let folder = entry.path.parent().unwrap_or(&entry.path);
            if git::boundary_of(folder) != git::Boundary::None {
                continue;
            }
            let Some(files) = unpacked_beside(&entry.path, true, &|| ctx.cancelled()) else {
                continue;
            };
            let mut finding = Finding::new(
                "archives",
                Category::Installers,
                &entry,
                display_name(&entry.path),
            )
            .risk(Risk::Moderate)
            .classified()
            .with(EvidenceKind::AlreadyUnpacked { files });
            if let Some(days) = entry.idle_days(ctx.now_unix).filter(|days| *days >= 30) {
                finding = finding.with(EvidenceKind::UntouchedFor { days });
            }
            sink.emit(finding.saying("Already unpacked, in the folder next to it.".to_string()));
        }
    }
}

/// How many files the archive holds, if every one of them is also in the folder
/// it is in, or in a folder of its own name there. With `contents`, they are
/// read and compared; without, names and sizes have to do.
pub fn unpacked_beside(archive: &Path, contents: bool, cancel: &dyn Fn() -> bool) -> Option<u32> {
    let listed = list(&mut fsx::open_no_follow(archive).ok()?)?;
    let folder = archive.parent()?;
    let own = folder.join(archive.file_stem()?);
    let place = [own.as_path(), folder]
        .into_iter()
        .find(|place| listed.iter().all(|file| file.is_in(place)))?;
    if contents && !listed.iter().all(|file| file.matches(place, cancel)) {
        return None;
    }
    u32::try_from(listed.len()).ok().filter(|files| *files > 0)
}

/// One file an archive says it holds.
#[derive(Debug, PartialEq, Eq)]
struct Listed {
    name: String,
    size: u64,
    checksum: u32,
}

impl Listed {
    fn is_in(&self, place: &Path) -> bool {
        std::fs::symlink_metadata(place.join(&self.name)).is_ok_and(|meta| {
            meta.kind() == EntryKind::File && meta.len() == self.size && !meta.is_placeholder()
        })
    }

    fn matches(&self, place: &Path, cancel: &dyn Fn() -> bool) -> bool {
        let Ok(mut file) = fsx::open_no_follow(&place.join(&self.name)) else {
            return false;
        };
        let mut sum = crc32fast::Hasher::new();
        let mut buffer = vec![0u8; 256 * 1024];
        loop {
            match file.read(&mut buffer) {
                _ if cancel() => return false,
                Ok(0) => return sum.finalize() == self.checksum,
                Ok(read) => sum.update(&buffer[..read]),
                Err(_) => return false,
            }
        }
    }
}

fn number<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..at + N)?.try_into().ok()
}

fn short(bytes: &[u8], at: usize) -> Option<usize> {
    number(bytes, at).map(|b| usize::from(u16::from_le_bytes(b)))
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    number(bytes, at).map(u32::from_le_bytes)
}

fn long(bytes: &[u8], at: usize) -> Option<u64> {
    number(bytes, at).map(u64::from_le_bytes)
}

/// The files in a zip archive, from the list at its end. Nothing at all when it
/// is damaged, or when it says anything that is not plainly understood.
fn list(archive: &mut (impl Read + Seek)) -> Option<Vec<Listed>> {
    const END: usize = 22;
    let length = archive.seek(SeekFrom::End(0)).ok()?;
    let tail_length = length.min((END + usize::from(u16::MAX)) as u64);
    let tail = read_at(archive, length - tail_length, tail_length)?;
    // The end record is last, followed only by a comment it gives the length of.
    let end = (0..=tail.len().checked_sub(END)?).rev().find(|&at| {
        tail[at..].starts_with(b"PK\x05\x06")
            && short(&tail, at + 20).is_some_and(|comment| at + END + comment == tail.len())
    })?;
    let mut size = u64::from(word(&tail, end + 12)?);
    let mut start = u64::from(word(&tail, end + 16)?);
    if size == u64::from(u32::MAX) || start == u64::from(u32::MAX) {
        // Too large for the original format: another record says where.
        let pointer = end.checked_sub(20)?;
        let at = long(&tail, pointer + 8).filter(|_| tail[pointer..].starts_with(b"PK\x06\x07"))?;
        let record = read_at(archive, at, 56).filter(|r| r.starts_with(b"PK\x06\x06"))?;
        (size, start) = (long(&record, 40)?, long(&record, 48)?);
    }
    if size > MAX_LIST_BYTES {
        return None;
    }
    let entries = read_at(archive, start, size)?;
    let mut files = Vec::new();
    let mut at = 0;
    while at < entries.len() {
        if !entries[at..].starts_with(b"PK\x01\x02") || files.len() >= MAX_FILES {
            return None;
        }
        let (name_length, extra_length) = (short(&entries, at + 28)?, short(&entries, at + 30)?);
        let name_at = at + 46;
        let extra_at = name_at + name_length;
        let next = extra_at + extra_length + short(&entries, at + 32)?;
        let name = std::str::from_utf8(entries.get(name_at..extra_at)?).ok()?;
        let extra = entries.get(extra_at..extra_at + extra_length)?;
        let size = match word(&entries, at + 24)? {
            u32::MAX => large_size(extra)?,
            size => u64::from(size),
        };
        // Archives made on Unix and macOS say what kind of thing each entry is.
        let is_link = matches!(entries.get(at + 5)?, 3 | 19)
            && (word(&entries, at + 38)? >> 16) & 0o170_000 == 0o120_000;
        if !(name.ends_with('/') || is_link || is_furniture(name)) {
            if !is_plain(name) {
                return None;
            }
            files.push(Listed {
                name: name.to_string(),
                size,
                checksum: word(&entries, at + 16)?,
            });
        }
        at = next;
    }
    Some(files)
}

fn read_at(archive: &mut (impl Read + Seek), at: u64, length: u64) -> Option<Vec<u8>> {
    archive.seek(SeekFrom::Start(at)).ok()?;
    let mut bytes = vec![0; usize::try_from(length).ok()?];
    archive.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

/// The size of a file too large for the original format.
fn large_size(mut extra: &[u8]) -> Option<u64> {
    while !extra.is_empty() {
        let (kind, length) = (short(extra, 0)?, short(extra, 2)?);
        if kind == 1 {
            return long(extra, 4).filter(|_| length >= 8);
        }
        extra = extra.get(4 + length..)?;
    }
    None
}

/// What Finder adds to an archive and takes out again when it is opened.
fn is_furniture(name: &str) -> bool {
    name.starts_with("__MACOSX/") || name.rsplit('/').next() == Some(".DS_Store")
}

/// A name that can only mean a file somewhere below the archive's own folder.
fn is_plain(name: &str) -> bool {
    !name.contains(['\\', ':', '\0'])
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::test_support::*;
    use crate::model::{Confidence, RecommendedAction};
    use crate::safety::assess::{CautionKind, Eligibility, Impact};
    use crate::safety::{authorize, ActionContext, Bidding};

    /// A zip archive that stores its files as they are.
    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut list) = (Vec::new(), Vec::new());
        for (name, contents) in files {
            let at = out.len() as u32;
            let size = (contents.len() as u32).to_le_bytes();
            let length = (name.len() as u16).to_le_bytes();
            let sum = crc32fast::hash(contents).to_le_bytes();
            out.extend(b"PK\x03\x04\x14\0\0\x08\0\0\0\0\0\0");
            for part in [&sum[..], &size, &size, &length, &[0, 0], name.as_bytes()] {
                out.extend(part);
            }
            out.extend(*contents);
            list.extend(b"PK\x01\x02\x14\x03\x14\0\0\x08\0\0\0\0\0\0");
            for part in [&sum[..], &size, &size, &length, &[0; 12]] {
                list.extend(part);
            }
            list.extend(at.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let count = (files.len() as u16).to_le_bytes();
        let start = (out.len() as u32).to_le_bytes();
        let size = (list.len() as u32).to_le_bytes();
        out.extend(list);
        out.extend(b"PK\x05\x06\0\0\0\0");
        for part in [&count[..], &count, &size, &start, &[0, 0]] {
            out.extend(part);
        }
        out
    }

    fn big() -> Vec<u8> {
        (0..6 * 1024 * 1024u32).map(|n| (n / 7) as u8).collect()
    }

    /// `trip.zip` in Downloads, unpacked under `place` there.
    fn unpacked(place: &str) -> Harness {
        let h = Harness::new();
        let big = big();
        let files: [(&str, &[u8]); 5] = [
            ("trip/", b""),
            ("trip/day one.mov", &big),
            ("trip/notes/über.txt", b"rain"),
            ("trip/.DS_Store", b"finder"),
            ("__MACOSX/trip/._day one.mov", b"finder"),
        ];
        let downloads = format!("Downloads/{place}");
        h.materialise(&[
            fixture_file("Downloads/trip.zip", 60, zip(&files)),
            fixture_file(&format!("{downloads}trip/day one.mov"), 90, big.clone()),
            fixture_file(
                &format!("{downloads}trip/notes/über.txt"),
                90,
                b"rain".to_vec(),
            ),
        ]);
        h
    }

    fn found(h: &Harness) -> Vec<crate::model::CleanupCandidate> {
        h.run_bare(UnpackedArchiveDetector::new())
    }

    #[test]
    fn an_archive_unpacked_beside_itself_is_offered_and_never_suggested() {
        // Beside it, as macOS does; in a folder of its own name, as Windows does.
        for place in ["", "trip/"] {
            let h = unpacked(place);
            let found = only(found(&h));
            assert_eq!(found.path, h.path("Downloads/trip.zip"));
            assert_eq!(found.confidence, Confidence::High);
            assert_eq!(found.recommended_action, RecommendedAction::Review);
            assert_eq!(found.assessment.eligibility, Eligibility::ByChoice);
            assert_eq!(found.assessment.impact, Impact::PersonalFile);
            assert!(found.evidence[0].summary.contains("2 files"));
        }
    }

    #[test]
    fn one_file_missing_or_different_is_enough_to_leave_it_alone() {
        type Change = fn(&Path);
        let changes: [Change; 3] = [
            |file| std::fs::remove_file(file).unwrap(),
            |file| std::fs::write(file, "sunshine").unwrap(),
            // The same length, and something else.
            |file| std::fs::write(file, "snow").unwrap(),
        ];
        for change in changes {
            let h = unpacked("");
            change(&h.path("Downloads/trip/notes/über.txt"));
            assert!(found(&h).is_empty());
        }
    }

    #[test]
    fn the_archive_stays_when_what_was_unpacked_from_it_changes_after_the_scan() {
        let h = unpacked("");
        let found = only(found(&h));
        let scan = h.context();
        let previewed = crate::workshop::Glance::default();
        let ask = |glance| {
            let ctx = ActionContext {
                protected: &scan.protected,
                allowed_roots: &scan.options.roots,
                build_folders: &[],
                bidding: Bidding::User,
                acknowledged: &CautionKind::ALL,
                installs: &crate::platform::installations::NO_INSTALL_AREAS,
                platform: None,
                cancel: None,
                glance,
            };
            authorize(&found, &ctx).map_err(|e| e.code())
        };
        assert!(ask(Some(&previewed)).is_ok() && ask(None).is_ok());
        let notes = h.path("Downloads/trip/notes/über.txt");
        std::fs::write(&notes, "snow").unwrap();
        assert!(ask(None).is_err_and(|code| code == "stale"));
        std::fs::remove_file(&notes).unwrap();
        assert!(ask(Some(&previewed)).is_err_and(|code| code == "stale"));
    }

    #[test]
    fn an_archive_in_a_repository_belongs_to_the_project() {
        let h = unpacked("");
        std::fs::create_dir_all(h.path("Downloads/.git")).unwrap();
        assert!(found(&h).is_empty());
    }

    #[test]
    fn a_list_that_is_not_plainly_understood_is_no_list() {
        let listed = |bytes: Vec<u8>| list(&mut std::io::Cursor::new(bytes));
        assert_eq!(listed(zip(&[("a/b.txt", b"abc")])).unwrap().len(), 1);
        for name in ["../b", "/b", "a//b", "a/./b", "c:b", "a\\b"] {
            assert!(listed(zip(&[(name, b"abc")])).is_none(), "{name}");
        }
        let whole = zip(&[("a.txt", b"abc"), ("b.txt", b"defg")]);
        for length in 0..whole.len() {
            assert!(listed(whole[..length].to_vec()).is_none(), "{length}");
        }
        let mut commented = whole.clone();
        let end = commented.len();
        commented[end - 2] = 5;
        commented.extend(b"hello");
        assert_eq!(listed(commented).unwrap().len(), 2);
        // Nothing a damaged list can say makes it crash or read forever.
        for at in 0..whole.len() {
            for value in [0, 1, 0x7f, 0xff] {
                let mut damaged = whole.clone();
                damaged[at] = value;
                let _ = listed(damaged);
            }
        }
    }
}
