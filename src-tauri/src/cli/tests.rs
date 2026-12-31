use super::*;
use crate::platform::testing::FixedPlatform;
use serde_json::Value;
use std::fs;

/// Remembers what was printed, and answers what it was told to.
#[derive(Default)]
struct Script {
    out: Vec<String>,
    notes: Vec<String>,
    asked: Vec<String>,
    answer: Option<&'static str>,
}

impl Shell for Script {
    fn print(&mut self, line: &str) {
        self.out.push(line.into());
    }
    fn note(&mut self, line: &str) {
        self.notes.push(line.into());
    }
    fn progress(&mut self, _line: &str) {}
    fn ask(&mut self, question: &str) -> Option<String> {
        self.asked.push(question.into());
        self.answer.map(str::to_string)
    }
}

struct Desk {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    platform: Arc<dyn PlatformService>,
}

impl Desk {
    /// A home with one Rust project nobody has touched for months.
    fn new() -> Desk {
        #[cfg(target_os = "macos")]
        let tmp = tempfile::tempdir_in("/private/tmp").unwrap();
        #[cfg(not(target_os = "macos"))]
        let tmp = tempfile::tempdir().unwrap();
        let home = crate::safety::paths::resolved(tmp.path())
            .unwrap()
            .join("me");
        let desk = Desk {
            platform: Arc::new(
                FixedPlatform::new(&home)
                    .with_process("finder")
                    .with_app("Chat", Some("com.example.chat")),
            ),
            home,
            _tmp: tmp,
        };
        for (file, text) in [
            ("Code/tala/Cargo.toml", "[package]\nname = \"tala\"\n"),
            ("Code/tala/src/main.rs", "fn main() {}\n"),
            ("Code/tala/Cargo.lock", "version = 4\n"),
            (
                "Code/tala/target/CACHEDIR.TAG",
                "Signature: 8a477f597d28d172789f06886806bc55\n\
                 # This file is a cache directory tag created by cargo.\n",
            ),
            ("Code/tala/target/debug/.fingerprint/tala-1a/dep-bin", "x"),
            ("Code/tala/target/.rustc_info.json", "{}"),
            ("Code/tala/target/debug/.cargo-lock", ""),
        ] {
            desk.write(file, text.as_bytes());
        }
        for i in 0..4 {
            desk.write(
                &format!("Code/tala/target/debug/deps/libtala-{i}.rlib"),
                &vec![i; 8 * 1024 * 1024],
            );
        }
        desk
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.home.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        let long_ago = std::time::SystemTime::now() - Duration::from_secs(120 * 86_400);
        let file = fs::File::options().append(true).open(&path).unwrap();
        file.set_modified(long_ago).unwrap();
        let mut folder = path.parent();
        while let Some(at) = folder.filter(|at| at.starts_with(&self.home)) {
            if let Ok(open) = fs::File::open(at) {
                let _ = open.set_modified(long_ago);
            }
            folder = at.parent();
        }
    }

    fn type_in(&self, line: &str, answer: Option<&'static str>) -> (i32, Script) {
        let words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        let mut shell = Script {
            answer,
            ..Default::default()
        };
        let command = args::parse(&words).unwrap_or_else(|wrong| panic!("{line}: {wrong}"));
        let code = run(command, Arc::clone(&self.platform), &mut shell);
        (code, shell)
    }

    fn json(&self, line: &str) -> Value {
        let (code, shell) = self.type_in(line, None);
        assert_eq!(code, exit::DONE, "{line}: {:?}", shell.notes);
        serde_json::from_str(&shell.out.join("\n")).unwrap()
    }

    fn built(&self) -> bool {
        self.home.join("Code/tala/target/debug").exists()
    }
}

#[test]
fn a_question_before_the_first_scan_makes_nothing_and_says_so() {
    let desk = Desk::new();
    for line in [
        "projects",
        "inspect tala",
        "clean --dry-run",
        "clean --recommended",
        "restore abcd1234",
    ] {
        let (code, shell) = desk.type_in(line, Some("yes"));
        assert_eq!(code, exit::NOTHING, "{line}");
        assert!(shell.notes[0].contains("scuttle scan"), "{line}");
    }
    // Where nothing was ever moved, the answer is an empty list, not an error.
    assert_eq!(
        desk.json("quarantine list --json")["items"],
        serde_json::json!([])
    );
    assert_eq!(
        desk.json("history --json")["sessions"],
        serde_json::json!([])
    );
    assert!(!desk.platform.data_dir().join("scuttle.db").exists());
    assert!(desk.built());
}

#[test]
fn a_project_is_scanned_inspected_cleaned_and_restored() {
    let desk = Desk::new();
    let scan = desk.json("scan --json");
    assert_eq!(scan["schema"], 1);
    assert_eq!(scan["kept"], true);
    assert!(scan["totals"]["recommended"]["bytes"].as_u64().unwrap() > 30_000_000);

    let projects = desk.json("projects --json");
    let tala = &projects["projects"][0];
    assert_eq!(tala["name"], "tala");
    assert_eq!(tala["stack"][0], "Rust");
    let id = tala["id"].as_str().unwrap();

    for asked in ["tala", id] {
        let one = desk.json(&format!("inspect {asked} --json"));
        assert_eq!(one["project"]["id"], id);
        assert_eq!(one["findings"][0]["level"], "recommended");
        assert!(!one["findings"][0]["reasons"].as_array().unwrap().is_empty());
    }
    assert_eq!(desk.type_in("inspect nobody", None).0, exit::NOTHING);

    // Looking changes nothing, however often.
    let plan = desk.json("clean --dry-run --json");
    assert_eq!(plan["items"], 1);
    assert!(desk.built());

    // Nobody to ask, and somebody who says no.
    for answer in [None, Some("no"), Some(""), Some("y")] {
        let (code, shell) = desk.type_in("clean --recommended", answer);
        assert_eq!(code, exit::NOT_CONFIRMED, "{answer:?}");
        assert_eq!(shell.asked.len(), 1);
        assert!(desk.built(), "{answer:?}");
    }

    let (code, shell) = desk.type_in("clean --recommended", Some("yes"));
    assert_eq!(code, exit::DONE, "{:?}", shell.notes);
    assert!(!desk.built());
    assert!(desk.home.join("Code/tala/src/main.rs").exists());
    let undo = shell
        .notes
        .iter()
        .find_map(|note| note.split("scuttle restore ").nth(1))
        .unwrap()
        .trim_end_matches('`')
        .to_string();

    let held = desk.json("quarantine list --json");
    assert_eq!(held["items"].as_array().unwrap().len(), 1);
    let history = desk.json("history --json");
    assert_eq!(history["sessions"][0]["source"], "cli");
    assert_eq!(history["sessions"][0]["restorable"], 1);

    // The id of the whole cleanup, as it was printed.
    assert_eq!(desk.type_in("restore ffff0000", None).0, exit::NOTHING);
    let (code, shell) = desk.type_in(&format!("restore {undo}"), None);
    assert_eq!(code, exit::DONE, "{:?}", shell.notes);
    assert!(desk.built());
    assert_eq!(
        desk.json("quarantine list --json")["items"],
        serde_json::json!([])
    );
}

#[test]
fn one_folder_is_looked_at_and_the_last_scan_stays_as_it_was() {
    let desk = Desk::new();
    // Something of a removed application, far away from the folder.
    desk.write(
        "Library/Application Support/com.gone.editor/cache.bin",
        &vec![7; 80 * 1024 * 1024],
    );
    let folder = desk.home.join("Code");
    let found = desk.json(&format!("scan --path {} --json", folder.display()));
    assert_eq!(found["kept"], false);
    for item in found["findings"].as_array().unwrap() {
        let path = Path::new(item["path"].as_str().unwrap());
        assert!(path.starts_with(&folder), "{}", path.display());
    }
    assert_eq!(found["projects"][0]["name"], "tala");
    assert!(!desk.platform.data_dir().join("scuttle.db").exists());

    // The boundaries of a scan are the same wherever it is asked for.
    for refused in [desk.home.join("nowhere"), PathBuf::from("/")] {
        let (code, shell) = desk.type_in(&format!("scan --path {}", refused.display()), None);
        assert_ne!(code, exit::DONE, "{:?}", shell.out);
    }
}

#[test]
fn while_the_window_is_at_it_a_command_waits_its_turn() {
    let desk = Desk::new();
    desk.json("scan --json");
    let window = AppState::new(Arc::clone(&desk.platform)).unwrap();
    let guard = window.begin_operation(Operation::Organize).unwrap();
    for line in ["scan", "clean --recommended"] {
        let (code, shell) = desk.type_in(line, Some("yes"));
        assert_eq!(code, exit::BUSY, "{line}: {:?}", shell.notes);
    }
    // Reading is always possible.
    desk.json("projects --json");
    desk.json("clean --dry-run --json");
    drop(guard);
    assert_eq!(
        desk.type_in("clean --recommended", Some("yes")).0,
        exit::DONE
    );
}

#[test]
fn what_people_read_fits_and_says_that_nothing_is_free_yet() {
    let desk = Desk::new();
    let (_, shell) = desk.type_in("scan", None);
    assert!(shell.out.iter().any(|l| l.contains("Developer artifacts")));
    let (_, shell) = desk.type_in("projects", None);
    assert!(shell.out[1].contains("tala  (Rust)"), "{:?}", shell.out);
    let (_, shell) = desk.type_in("inspect tala", None);
    assert!(shell.out.iter().any(|l| l.contains("because:")));
    let (_, shell) = desk.type_in("clean --recommended", Some("yes"));
    assert!(shell.notes.iter().any(|l| l.contains("not free yet")));
    let (_, shell) = desk.type_in("history", None);
    assert!(shell.out[1].contains("  Moved to quarantine"));
    // The table says once, below it, that these are UTC.
    assert!(!shell.out[1].contains("UTC"), "{:?}", shell.out);
}

#[test]
fn what_is_inside_something_else_says_so() {
    let desk = Desk::new();
    for i in 0..4 {
        desk.write(
            &format!("Code/tala/target/debug/incremental/tala-{i}abc/s-1/query-cache.bin"),
            &vec![i; 8 * 1024 * 1024],
        );
    }
    // Built today, beside caches nothing has used for months.
    for built in [
        "deps/libtala-0.rlib",
        "incremental/tala-0abc/s-1/query-cache.bin",
    ] {
        let path = desk.home.join("Code/tala/target/debug").join(built);
        fs::write(path, vec![7; 8 * 1024 * 1024]).unwrap();
    }
    desk.type_in("scan", None);
    let (_, shell) = desk.type_in("inspect tala", None);
    assert!(
        shell.out.iter().any(|l| l == "    part of: Debug build"),
        "{:#?}",
        shell.out
    );
}
