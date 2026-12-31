//! A small command-line surface for the dry run.
//!
//! Scuttle is a desktop application; this exists because "what would it do on
//! *this* machine, and why" is a question you want answerable from a terminal
//! — in CI, in a bug report, or while writing a detector. It classifies
//! everything and changes nothing.

use std::io::Write;

use crate::commands::DryRunReport;
use crate::model::human_bytes;
use crate::platform;
use crate::scanning::{self, ScanContext, SilentObserver};

/// Passed by the login item, so that starting with the machine does not throw
/// a window at whoever just logged in.
pub const BACKGROUND_FLAG: &str = "--background";

/// How the application was asked to start.
#[derive(Debug, Clone, Copy, Default)]
pub struct Launch {
    /// Started by the system rather than by a person. A request, not a
    /// guarantee: the window still appears unless background mode is on and
    /// there is a tray icon to get back from.
    pub background: bool,
}

/// `None` when a flag was handled and the process should exit; otherwise how
/// to start.
pub fn handle_arguments() -> Option<Launch> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return None;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("scuttle {}", env!("CARGO_PKG_VERSION"));
        return None;
    }
    if args.iter().any(|a| a == "--drawer-report") {
        drawer_report();
        return None;
    }
    if args.iter().any(|a| a == "--dry-run") {
        dry_run(args.iter().any(|a| a == "--developer-debris"));
        return None;
    }
    Some(Launch {
        background: args.iter().any(|a| a == BACKGROUND_FLAG),
    })
}

fn print_help() {
    println!(
        "Scuttle {} — your computer leaves stuff everywhere.

Run with no arguments to open the application.

  --dry-run              Rummage where Settings says and report what Scuttle
                         would do. Changes nothing.
  --developer-debris     Look in projects during the dry run even if that is
                         switched off in Settings.
  --drawer-report        List everything the Drawer has held: where it came
                         from, what Scuttle called it, whether it is still
                         held, and whether the held copy is still on disk.
                         Reads only; opens the database read-only.
  --background           Start without showing the window. Only does
                         anything when \"keep Scuttle in the menu bar\" is
                         on; otherwise the window opens as usual. This is
                         what the login item passes.
  --version              Print the version.
  --help                 This.

The dry run prints full paths. Everything else in Scuttle deliberately
does not; see docs/privacy.md.",
        env!("CARGO_PKG_VERSION")
    );
}

/// What the Drawer holds and has held, straight from the database, opened
/// read-only. For answering "what happened to X?" — including on a machine
/// where something went wrong — without changing anything.
fn drawer_report() {
    let platform = platform::current();
    let db = platform.data_dir().join("scuttle.db");
    let conn = match rusqlite::Connection::open_with_flags(
        &db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        Ok(conn) => conn,
        Err(e) => {
            eprintln!("Could not open {} read-only: {e}", db.display());
            return;
        }
    };
    let query = "SELECT id, category, status, original_path, stored_path, size,
                        quarantined_unix, expires_unix, resolved_unix, content_hash IS NOT NULL
                 FROM quarantine_items ORDER BY quarantined_unix";
    let mut statement = match conn.prepare(query) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Could not read the Drawer's records: {e}");
            return;
        }
    };
    let rows = statement.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, i64>(7)?,
            r.get::<_, Option<i64>>(8)?,
            r.get::<_, bool>(9)?,
        ))
    });
    let when = crate::clock::utc_minutes;
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let _ = writeln!(out, "Drawer records in {}\n", db.display());
    let mut count = 0;
    if let Ok(rows) = rows {
        for row in rows.flatten() {
            count += 1;
            let (id, category, status, original, stored, size, moved, expires, resolved, hashed) =
                row;
            let on_disk = std::path::Path::new(&stored).exists();
            let back_home = std::path::Path::new(&original).exists();
            let _ = writeln!(out, "{id}  [{category}] {status}");
            let _ = writeln!(out, "  from      {original}");
            let _ = writeln!(
                out,
                "  held at   {stored}  ({})",
                if on_disk { "present" } else { "not on disk" }
            );
            let _ = writeln!(
                out,
                "  size      {}  hashed: {}",
                human_bytes(size.max(0) as u64),
                if hashed { "yes" } else { "no" }
            );
            let _ = writeln!(out, "  moved     {}", when(moved));
            match resolved {
                Some(t) => {
                    let _ = writeln!(out, "  resolved  {}", when(t));
                }
                None => {
                    let _ = writeln!(
                        out,
                        "  expiry    {} (only rebuildable items expire from 0.1.0 on)",
                        when(expires)
                    );
                }
            }
            let _ = writeln!(
                out,
                "  original location currently {}",
                if back_home {
                    "has something at that path"
                } else {
                    "is empty"
                }
            );
            let _ = writeln!(out);
        }
    }
    let _ = writeln!(out, "{count} records. Nothing was changed.");
}

fn dry_run(look_in_projects: bool) {
    let platform = platform::current();
    // Read preferences without creating storage during a dry run.
    let store = crate::storage::Store::open_read_only(&platform.data_dir().join("scuttle.db")).ok();
    let mut settings = store
        .as_ref()
        .and_then(|s| s.settings().ok())
        .unwrap_or_default();
    settings.look_in_projects |= look_in_projects;
    let ignores = store
        .as_ref()
        .and_then(|s| s.ignore_set().ok())
        .unwrap_or_default();
    let options = scanning::roots::resolve(platform.as_ref(), &settings);
    if options.all_roots().is_empty() {
        if settings.dependency_caches.enabled {
            // Cache locations have their own explicit boundary. An empty
            // ordinary root list must not suppress a cache-only preview or
            // start unrelated detector probes outside the requested roots.
            let report = crate::dependency_cache::inspect_configured(
                platform.as_ref(),
                &settings,
                &ignores,
                crate::clock::now_unix(),
                &|| false,
            );
            let _ = write_cache_report(&mut std::io::stdout().lock(), &report);
        } else {
            eprintln!("Scuttle found nowhere to look on this machine.");
        }
        return;
    }

    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let ctx = ScanContext::new(
        options.clone(),
        std::sync::Arc::clone(&platform),
        ignores,
        cancel,
    );

    println!("Rummaging through:");
    for root in &options.all_roots() {
        println!("  {}", root.display());
    }
    println!("\nNothing will be modified.\n");
    let _ = std::io::stdout().flush();

    let detectors = crate::detectors::default_set(&options);
    let outcome = scanning::run("dry-run", &ctx, detectors, &SilentObserver);
    let mut report = crate::commands::dry_run::build(&options, &outcome, &ctx);
    if settings.dependency_caches.enabled {
        report.dependency_caches = Some(crate::dependency_cache::inspect_configured(
            platform.as_ref(),
            &settings,
            &ctx.ignores,
            ctx.now_unix,
            &|| false,
        ));
    }
    let _ = write_report(&mut std::io::stdout().lock(), &report);
    let summary = &outcome.summary;
    println!(
        "  walk {} ms · probe {} ms · finish {} ms · {} installed applications known",
        summary.walk_ms,
        summary.probe_ms,
        summary.finish_ms,
        ctx.apps.len()
    );
}

/// The largest few under each heading, with every reason.
fn write_report(out: &mut impl Write, report: &DryRunReport) -> std::io::Result<()> {
    const SHOWN: usize = 12;
    let sections = [
        ("Recommended", &report.recommended),
        ("For you to review", &report.review),
        ("Protected, only pointed out", &report.protected),
    ];
    let mut findings = 0;
    for (title, rows) in sections {
        findings += rows.len();
        writeln!(out, "{title}: {}", rows.len())?;
        for row in rows.iter().take(SHOWN) {
            let (name, size, kind) = (&row.display_name, &row.size_human, row.category.slug());
            writeln!(out, "\n  {name}  ({size})  [{kind}]")?;
            writeln!(out, "    {}", row.path)?;
            writeln!(
                out,
                "    confidence {} · risk {} · found by {}",
                row.confidence.label(),
                row.risk.label(),
                row.detector
            )?;
            for reason in &row.evidence {
                writeln!(out, "      ✓ {reason}")?;
            }
            for reason in &row.negative_evidence {
                writeln!(out, "      ✗ {reason}")?;
            }
            if let Some(cost) = &row.cost {
                writeln!(out, "      → {cost}")?;
            }
        }
        if rows.len() > SHOWN {
            writeln!(out, "\n  … and {} more", rows.len() - SHOWN)?;
        }
        writeln!(out)?;
    }
    if let Some(caches) = &report.dependency_caches {
        write_cache_report(out, caches)?;
    }
    for note in &report.notes {
        writeln!(out, "{note}")?;
    }
    writeln!(
        out,
        "{} files looked at in {} ms. {findings} findings. Nothing modified.",
        report.files_seen, report.duration_ms
    )
}

/// CLI output is bounded just like the desktop page. Full paths are printed
/// only because the person explicitly requested a dry run.
fn write_cache_report(
    out: &mut impl Write,
    report: &crate::dependency_cache::CacheReport,
) -> std::io::Result<()> {
    use crate::dependency_cache::policy::Decision;
    writeln!(out, "Dependency cache preview: {}{} across {} recognized entries; {} kept, {} with insufficient evidence. Nothing moved.",
        if report.complete { "" } else { "Partial inventory · at least " }, human_bytes(report.bytes),
        report.entries.len(), report.kept, report.insufficient_evidence)?;
    writeln!(out, "  Retention: {} days", report.retention_days)?;
    for entry in report.entries.iter().take(40) {
        writeln!(
            out,
            "  {} · {}{} · {}{} · {}",
            entry.kind.label(),
            entry.artifact,
            entry
                .version
                .as_ref()
                .map(|v| format!(" @ {v}"))
                .unwrap_or_default(),
            if entry.complete { "" } else { "at least " },
            human_bytes(entry.bytes),
            match entry.decision {
                Decision::Kept => "Kept",
                Decision::InsufficientEvidence => "Insufficient evidence",
                Decision::Eligible => "Eligible for review",
            }
        )?;
        writeln!(out, "    {}", entry.path.display())?;
        for reason in &entry.explanations {
            writeln!(out, "    {reason}")?;
        }
    }
    if report.entries.len() > 40 {
        writeln!(
            out,
            "  … and {} more; inspect the full report in Settings → Dependency caches.",
            report.entries.len() - 40
        )?;
    }
    for note in &report.notes {
        writeln!(out, "  {note}")?;
    }
    writeln!(out)
}

#[cfg(test)]
mod cache_report_tests {
    use super::*;
    #[test]
    fn terminal_preview_reports_partial_data_and_bounds_its_output() {
        use crate::dependency_cache::{
            policy::{Decision, Origin},
            CacheEntry, CacheKind,
        };
        let mut report = crate::dependency_cache::inspect(
            &[],
            &[],
            &crate::safety::ProtectedPaths::for_home("/fixture"),
            &crate::scanning::IgnoreSet::default(),
            90,
            2_000_000_000,
            &|| false,
        );
        report.complete = false;
        report.insufficient_evidence = 45;
        report.entries = (0..45)
            .map(|i| CacheEntry {
                id: format!("{i}"),
                kind: CacheKind::Maven,
                repository: "/fixture/repository".into(),
                path: format!("/fixture/repository/entry-{i}").into(),
                artifact: format!("entry-{i}"),
                version: Some("1.0".into()),
                bytes: 0,
                complete: false,
                metadata_fingerprint: String::new(),
                newest_modified_unix: None,
                last_used_unix: None,
                origin: Origin::Unknown,
                projects: vec![],
                decision: Decision::InsufficientEvidence,
                reasons: vec![],
                explanations: vec!["Last use is unknown.".into()],
            })
            .collect();
        let mut output = Vec::new();
        write_cache_report(&mut output, &report).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("Partial inventory · at least"));
        assert!(text.contains("entry-39"));
        assert!(!text.contains("entry-40"));
        assert!(text.contains("5 more"));
        assert!(text.contains("Nothing moved"));
        assert!(text.contains("Last use is unknown."));
    }
}
