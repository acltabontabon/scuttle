//! The protected-path table.
//!
//! A missed cleanup candidate costs a user some disk space. A destructive
//! false positive costs them their SSH keys, their password vault or their
//! thesis. The table below is written with that asymmetry in mind, and it is
//! consulted in three places: traversal (don't even look), classification
//! (refuse to recommend) and action (refuse to perform).

use std::path::{Path, PathBuf};

use super::paths::{self, is_within};
use crate::model::Category;

/// Why a path is off limits, in words a user can read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub name: &'static str,
    pub scope: Scope,
}

impl Rule {
    /// The same rule for where its folder really is, if that is somewhere else.
    fn behind_link(&self, home: &Path) -> Option<Rule> {
        let real = |root: &Path| {
            // A link back to the home folder must not put all of it off limits.
            paths::elsewhere(root, home).filter(|real| !is_within(home, real))
        };
        let scope = match &self.scope {
            Scope::Subtree(root) if is_within(root, home) => Scope::Subtree(real(root)?),
            Scope::SubtreeExcept(root, open) if is_within(root, home) => {
                let real = real(root)?;
                let open = open
                    .iter()
                    .filter_map(|inside| Some(real.join(inside.strip_prefix(root).ok()?)))
                    .collect();
                Scope::SubtreeExcept(real, open)
            }
            _ => return None,
        };
        Some(Rule {
            name: self.name,
            scope,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// This path and everything beneath it.
    Subtree(PathBuf),
    /// The same, apart from these folders inside it.
    SubtreeExcept(PathBuf, Vec<PathBuf>),
    /// Any path having this exact component anywhere in it.
    AnyComponent(&'static str),
    /// A file whose name matches exactly.
    FileNameExact(&'static str),
    /// A file whose name ends with this (already lowercased).
    FileNameSuffix(&'static str),
}

/// The rule table, pre-folded for matching.
///
/// Rules are grouped by how they match, so a query touches only the
/// comparisons that can possibly apply, and every rule's own path is folded
/// once at construction rather than once per file examined. This is checked
/// for every entry in a scan; when it re-folded each rule's path per file it
/// was comfortably the hottest code in the program.
#[derive(Debug, Clone, Default)]
struct Compiled {
    /// (folded components of the root, of what is exempt, index into `rules`)
    subtrees: Vec<(Vec<String>, Vec<Vec<String>>, usize)>,
    components: Vec<(String, usize)>,
    exact_names: Vec<(String, usize)>,
    suffixes: Vec<(String, usize)>,
}

impl Compiled {
    fn add(&mut self, rule: &Rule, index: usize) {
        match &rule.scope {
            Scope::Subtree(root) => {
                self.subtrees
                    .push((paths::folded_components(root), Vec::new(), index));
            }
            Scope::SubtreeExcept(root, open) => self.subtrees.push((
                paths::folded_components(root),
                open.iter().map(|p| paths::folded_components(p)).collect(),
                index,
            )),
            Scope::AnyComponent(name) => self.components.push((name.to_lowercase(), index)),
            Scope::FileNameExact(name) => self.exact_names.push((name.to_lowercase(), index)),
            Scope::FileNameSuffix(suffix) => self.suffixes.push((suffix.to_lowercase(), index)),
        }
    }

    /// The rules that recognise a thing by its own name, wherever it is.
    fn name_match(&self, name_lower: &str) -> Option<usize> {
        self.components
            .iter()
            .chain(&self.exact_names)
            .find(|(needle, _)| name_lower == needle)
            .or_else(|| {
                self.suffixes
                    .iter()
                    .find(|(needle, _)| name_lower.ends_with(needle.as_str()))
            })
            .map(|(_, index)| *index)
    }

    /// The index of the first matching rule, if any, leaving out `except`.
    fn first_match(
        &self,
        folded: &[String],
        name_lower: &str,
        except: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        for (root, open, index) in &self.subtrees {
            if folded.starts_with(root)
                && !open.iter().any(|exempt| folded.starts_with(exempt))
                && !except(*index)
            {
                return Some(*index);
            }
        }
        for (needle, index) in &self.components {
            if folded.iter().any(|component| component == needle) {
                return Some(*index);
            }
        }
        for (needle, index) in &self.exact_names {
            if name_lower == needle {
                return Some(*index);
            }
        }
        for (needle, index) in &self.suffixes {
            if name_lower.ends_with(needle) {
                return Some(*index);
            }
        }
        None
    }
}

/// Areas that are not forbidden, but where anything Scuttle finds is presumed
/// to be the user's own work until proven otherwise.
#[derive(Debug, Clone)]
pub struct SensitiveArea {
    pub reason: &'static str,
    pub root: PathBuf,
}

/// The resolved rule table for this machine.
#[derive(Debug, Clone)]
pub struct ProtectedPaths {
    rules: Vec<Rule>,
    compiled: Compiled,
    sensitive: Vec<SensitiveArea>,
    home: PathBuf,
    /// Folded folders that were named explicitly, below a liftable rule.
    approved: Vec<Vec<String>>,
    /// Folded folders among the installed applications that hold games.
    libraries: Vec<Vec<String>>,
    /// Folders a developer tool manages by itself, and whose they are.
    tools: Vec<(&'static str, PathBuf)>,
}

/// What people write for their coding agents. Packages ship their own.
pub const AGENT_INSTRUCTIONS: &str = "Instructions for a coding agent";

/// Where coding agents keep what they know, and which folders in there hold
/// only logs, recordings or checkouts.
const AGENT_FOLDERS: &[(&str, &[&str])] = &[
    (".claude", &["debug", "logs", "statsig"]),
    (".codex", &["log", "worktrees"]),
    (".gemini", &["antigravity/browser_recordings"]),
    (".cursor", &["worktrees"]),
    (".local/share/opencode", &["log", "worktree"]),
    (".grok", &["worktrees"]),
    (".config/opencode", &[]),
    (".config/goose", &[]),
    (".local/share/goose", &[]),
    (".config/amp", &[]),
    (".agents", &[]),
    (".aider", &[]),
    (".codeium", &[]),
    (".continue", &[]),
    (".copilot", &[]),
    (".factory", &[]),
    (".kiro", &[]),
    (".qwen", &[]),
    (".roo", &[]),
    (".windsurf", &[]),
    #[cfg(target_os = "macos")]
    (
        "Library/Application Support/Claude",
        &["Cache", "Code Cache", "GPUCache", "logs"],
    ),
    #[cfg(target_os = "macos")]
    ("Library/Application Support/Code/User", &[]),
    #[cfg(target_os = "macos")]
    ("Library/Application Support/Cursor/User", &[]),
    #[cfg(target_os = "macos")]
    ("Library/Application Support/Antigravity/User", &[]),
    #[cfg(target_os = "macos")]
    ("Library/Application Support/Windsurf/User", &[]),
    #[cfg(target_os = "windows")]
    (
        "AppData/Roaming/Claude",
        &["Cache", "Code Cache", "GPUCache", "logs"],
    ),
    #[cfg(target_os = "windows")]
    ("AppData/Roaming/Code/User", &[]),
    #[cfg(target_os = "windows")]
    ("AppData/Roaming/Cursor/User", &[]),
    #[cfg(target_os = "windows")]
    ("AppData/Roaming/Antigravity/User", &[]),
    #[cfg(target_os = "windows")]
    ("AppData/Roaming/Windsurf/User", &[]),
];

/// Other drives are left alone until somebody points at a folder on one.
const OTHER_VOLUMES: &str = "Other volumes";
/// Where macOS keeps each user's temporary files, among other things that are
/// nobody's business.
const PER_USER_FILES: &str = "Working files of macOS";
/// The rules that give way to a folder named explicitly; see
/// [`ProtectedPaths::approve`]. No other rule ever does.
const LIFTABLE: [&str; 2] = [OTHER_VOLUMES, PER_USER_FILES];
/// Installed software itself. Scuttle finds leftovers, it does not uninstall
/// applications. Only a game launcher's library is opened again in there; see
/// [`ProtectedPaths::open_library`].
const PROGRAMS: &str = "Installed applications";

impl ProtectedPaths {
    /// A table without a single rule, for measuring what is Scuttle's own.
    pub(crate) fn without_rules() -> ProtectedPaths {
        ProtectedPaths {
            rules: Vec::new(),
            compiled: Compiled::default(),
            sensitive: Vec::new(),
            home: PathBuf::new(),
            approved: Vec::new(),
            libraries: Vec::new(),
            tools: Vec::new(),
        }
    }

    /// Build the table for a given home directory. Taking `home` as an
    /// argument rather than reading it from the environment is what makes
    /// this testable on any machine.
    pub fn for_home(home: impl Into<PathBuf>) -> ProtectedPaths {
        let home = home.into();
        let mut rules = Vec::new();
        let sub = |base: &Path, rel: &str| Scope::Subtree(base.join(rel));

        // ---- Credentials and keys, every platform -------------------------
        rules.push(Rule {
            name: "SSH keys",
            scope: sub(&home, ".ssh"),
        });
        rules.push(Rule {
            name: "GnuPG keyring",
            scope: sub(&home, ".gnupg"),
        });
        rules.push(Rule {
            name: "Cloud credentials",
            scope: sub(&home, ".aws"),
        });
        rules.push(Rule {
            name: "Cloud credentials",
            scope: sub(&home, ".azure"),
        });
        rules.push(Rule {
            name: "Cloud credentials",
            scope: sub(&home, ".config/gcloud"),
        });
        rules.push(Rule {
            name: "Kubernetes credentials",
            scope: sub(&home, ".kube"),
        });
        rules.push(Rule {
            name: "Container registry credentials",
            scope: sub(&home, ".docker"),
        });
        rules.push(Rule {
            name: "Password store",
            scope: sub(&home, ".password-store"),
        });
        rules.push(Rule {
            name: "Stored credentials",
            scope: Scope::FileNameExact(".netrc"),
        });
        rules.push(Rule {
            name: "Stored credentials",
            scope: Scope::FileNameExact("_netrc"),
        });
        rules.push(Rule {
            name: "Stored credentials",
            scope: Scope::FileNameExact(".git-credentials"),
        });
        rules.push(Rule {
            name: "Private key",
            scope: Scope::FileNameExact("id_rsa"),
        });
        rules.push(Rule {
            name: "Private key",
            scope: Scope::FileNameExact("id_ecdsa"),
        });
        rules.push(Rule {
            name: "Private key",
            scope: Scope::FileNameExact("id_ed25519"),
        });
        rules.push(Rule {
            name: "Private key",
            scope: Scope::FileNameSuffix(".pem"),
        });
        rules.push(Rule {
            name: "Private key",
            scope: Scope::FileNameSuffix(".key"),
        });
        rules.push(Rule {
            name: "Certificate bundle",
            scope: Scope::FileNameSuffix(".p12"),
        });
        rules.push(Rule {
            name: "Certificate bundle",
            scope: Scope::FileNameSuffix(".pfx"),
        });
        rules.push(Rule {
            name: "Password vault",
            scope: Scope::FileNameSuffix(".kdbx"),
        });
        rules.push(Rule {
            name: "Password vault",
            scope: Scope::FileNameSuffix(".kdb"),
        });
        rules.push(Rule {
            name: "Password vault",
            scope: Scope::FileNameSuffix(".opvault"),
        });
        rules.push(Rule {
            name: "Password vault",
            scope: Scope::FileNameSuffix(".agilekeychain"),
        });
        rules.push(Rule {
            name: "Password vault",
            scope: Scope::FileNameSuffix(".keychain"),
        });
        rules.push(Rule {
            name: "Password vault",
            scope: Scope::FileNameSuffix(".keychain-db"),
        });
        rules.push(Rule {
            name: "Encrypted volume",
            scope: Scope::FileNameSuffix(".sparsebundle"),
        });
        rules.push(Rule {
            name: "Wallet data",
            scope: sub(&home, ".electrum"),
        });
        rules.push(Rule {
            name: "Wallet data",
            scope: Scope::FileNameExact("wallet.dat"),
        });

        // ---- Version control internals ------------------------------------
        rules.push(Rule {
            name: "Repository internals",
            scope: Scope::AnyComponent(".git"),
        });
        rules.push(Rule {
            name: "Repository internals",
            scope: Scope::AnyComponent(".hg"),
        });
        rules.push(Rule {
            name: "Repository internals",
            scope: Scope::AnyComponent(".svn"),
        });
        rules.push(Rule {
            name: "Repository internals",
            scope: Scope::AnyComponent(".jj"),
        });

        // ---- What systems keep on every drive -------------------------------
        for name in [
            ".trashes",
            ".trash",
            ".spotlight-v100",
            ".fseventsd",
            ".documentrevisions-v100",
            ".temporaryitems",
            ".timemachine",
            "backups.backupdb",
            "filehistory",
            "windowsimagebackup",
            "system volume information",
            "$recycle.bin",
            "windowsapps",
        ] {
            rules.push(Rule {
                name: "Kept by the system",
                scope: Scope::AnyComponent(name),
            });
        }
        rules.push(Rule {
            name: "Kept by the system",
            scope: Scope::FileNameSuffix(".backupbundle"),
        });
        // Backups of iPhones and iPads. Where they are differs between macOS,
        // iTunes and the Microsoft Store, and people move them to other drives.
        rules.push(Rule {
            name: "Device backups",
            scope: Scope::AnyComponent("mobilesync"),
        });

        // Its Drawers on other drives; the one at home is added by path.
        rules.push(Rule {
            name: "Scuttle's own files",
            scope: Scope::AnyComponent(crate::quarantine::drawers::FOLDER),
        });

        // ---- What a person and their coding agents told each other ----------
        //
        // Conversations, memories, checkpoints, skills, sign-ins and settings
        // all live side by side in these. Only the folders named here hold
        // anything else.
        for (rel, open) in AGENT_FOLDERS {
            let root = home.join(rel);
            rules.push(Rule {
                name: "Conversations, memory and settings of a coding agent",
                scope: Scope::SubtreeExcept(
                    root.clone(),
                    open.iter().map(|inside| root.join(inside)).collect(),
                ),
            });
        }
        for name in [
            "agents.md",
            "claude.md",
            "claude.local.md",
            "gemini.md",
            "skill.md",
            ".mcp.json",
            ".cursorrules",
            ".windsurfrules",
        ] {
            rules.push(Rule {
                name: AGENT_INSTRUCTIONS,
                scope: Scope::FileNameExact(name),
            });
        }

        // ---- Sync and backup infrastructure --------------------------------
        for dir in [
            "Dropbox",
            "OneDrive",
            "Google Drive",
            "Nextcloud",
            "Sync",
            "pCloud Drive",
        ] {
            rules.push(Rule {
                name: "Cloud sync folder",
                scope: Scope::Subtree(home.join(dir)),
            });
        }

        #[cfg(target_os = "macos")]
        {
            // OS-owned territory.
            for root in [
                "/System",
                "/bin",
                "/sbin",
                "/usr",
                "/private/etc",
                "/private/var/db",
                "/Library/Apple",
                "/Library/Keychains",
                "/Library/LaunchDaemons",
                "/Library/LaunchAgents",
                "/Library/Extensions",
                "/cores",
                "/Network",
                "/.vol",
                "/dev",
            ] {
                rules.push(Rule {
                    name: "Part of macOS",
                    scope: Scope::Subtree(PathBuf::from(root)),
                });
            }
            for root in [PathBuf::from("/Applications"), home.join("Applications")] {
                rules.push(Rule {
                    name: PROGRAMS,
                    scope: Scope::Subtree(root),
                });
            }
            rules.push(Rule {
                name: "Package manager",
                scope: Scope::Subtree(PathBuf::from("/opt/homebrew")),
            });
            rules.push(Rule {
                name: "Package manager",
                scope: Scope::Subtree(PathBuf::from("/nix")),
            });
            rules.push(Rule {
                name: PER_USER_FILES,
                scope: Scope::Subtree(PathBuf::from("/private/var/folders")),
            });
            rules.push(Rule {
                name: OTHER_VOLUMES,
                scope: Scope::Subtree(PathBuf::from("/Volumes")),
            });

            for rel in [
                "Library/Keychains",
                "Library/Cookies",
                "Library/Mail",
                "Library/Messages",
                "Library/Safari",
                "Library/Calendars",
                "Library/Reminders",
                "Library/Suggestions",
                "Library/Accounts",
                "Library/IdentityServices",
                "Library/Mobile Documents", // iCloud Drive
                "Library/CloudStorage",     // iCloud/Dropbox/OneDrive providers
                "Library/Photos",
                "Library/Application Support/AddressBook",
                "Library/Application Support/com.apple.TCC",
                "Library/Application Support/1Password",
                "Library/Application Support/Bitwarden",
                "Library/Application Support/KeePassXC",
                "Library/Group Containers",
                "Library/Containers",
            ] {
                rules.push(Rule {
                    name: system_rule_name(rel),
                    scope: sub(&home, rel),
                });
            }

            // Browser profiles hold sessions, passwords and history. Their
            // *caches* are handled by specific cache rules; the profiles are
            // not ours.
            for rel in [
                "Library/Application Support/Google/Chrome",
                "Library/Application Support/Firefox/Profiles",
                "Library/Application Support/BraveSoftware",
                "Library/Application Support/Microsoft Edge",
                "Library/Application Support/Arc",
            ] {
                rules.push(Rule {
                    name: "Browser profile",
                    scope: sub(&home, rel),
                });
            }
        }

        #[cfg(target_os = "windows")]
        {
            let system_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
            let d = |rel: &str| Scope::Subtree(PathBuf::from(format!("{system_drive}\\{rel}")));
            for rel in ["Program Files", "Program Files (x86)"] {
                rules.push(Rule {
                    name: PROGRAMS,
                    scope: d(rel),
                });
            }
            for rel in [
                "Windows",
                "ProgramData\\Microsoft",
                "$Recycle.Bin",
                "System Volume Information",
                "Recovery",
                "PerfLogs",
                "Boot",
            ] {
                rules.push(Rule {
                    name: "Part of Windows",
                    scope: d(rel),
                });
            }
            for name in [
                "pagefile.sys",
                "hiberfil.sys",
                "swapfile.sys",
                "ntuser.dat",
                "bootmgr",
            ] {
                rules.push(Rule {
                    name: "Part of Windows",
                    scope: Scope::FileNameExact(name),
                });
            }
            for rel in [
                "AppData\\Local\\Microsoft\\Credentials",
                "AppData\\Roaming\\Microsoft\\Credentials",
                "AppData\\Roaming\\Microsoft\\Crypto",
                "AppData\\Roaming\\Microsoft\\Protect",
                "AppData\\Roaming\\Microsoft\\SystemCertificates",
                "AppData\\Local\\Packages",
                "AppData\\Local\\Microsoft\\Windows\\SchCache",
            ] {
                rules.push(Rule {
                    name: "Windows credential storage",
                    scope: sub(&home, rel),
                });
            }
            for rel in [
                "AppData\\Local\\Google\\Chrome\\User Data",
                "AppData\\Roaming\\Mozilla\\Firefox\\Profiles",
                "AppData\\Local\\Microsoft\\Edge\\User Data",
                "AppData\\Local\\BraveSoftware",
            ] {
                rules.push(Rule {
                    name: "Browser profile",
                    scope: sub(&home, rel),
                });
            }
            rules.push(Rule {
                name: "Password vault",
                scope: sub(&home, "AppData\\Local\\1Password"),
            });
            rules.push(Rule {
                name: "Password vault",
                scope: sub(&home, "AppData\\Roaming\\Bitwarden"),
            });
        }

        // Areas that belong to the user rather than to their software.
        let mut sensitive = user_content_areas(&home);
        let mut tools =
            crate::workshop::tool_folders(&crate::platform::Surroundings::of(home.clone()));

        // All of this holds as well for where a link says these really are.
        // `.ssh` and `.claude` often live in a folder of dotfiles, `Documents`
        // and `.cargo` on another drive.
        let linked: Vec<Rule> = rules.iter().filter_map(|r| r.behind_link(&home)).collect();
        rules.extend(linked);
        let linked: Vec<SensitiveArea> = sensitive
            .iter()
            .filter_map(|area| {
                Some(SensitiveArea {
                    reason: area.reason,
                    root: paths::elsewhere(&area.root, &home)?,
                })
            })
            .collect();
        sensitive.extend(linked);
        let linked: Vec<(&'static str, PathBuf)> = tools
            .iter()
            .filter_map(|(tool, folder)| Some((*tool, paths::elsewhere(folder, &home)?)))
            .collect();
        tools.extend(linked);

        let mut compiled = Compiled::default();
        for (index, rule) in rules.iter().enumerate() {
            compiled.add(rule, index);
        }

        ProtectedPaths {
            rules,
            compiled,
            sensitive,
            tools,
            home,
            approved: Vec::new(),
            libraries: Vec::new(),
        }
    }

    /// Build the table for the current user.
    pub fn for_current_user() -> ProtectedPaths {
        ProtectedPaths::for_home(dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")))
    }

    /// Add a rule at runtime. Used for Scuttle's own data directory, which
    /// lives inside an area Scuttle scans and must never appear in results.
    pub fn also_protect(&mut self, name: &'static str, path: impl Into<PathBuf>) {
        self.protect_except(name, path, Vec::new());
    }

    /// The same, leaving `open` folders inside it to their own rules.
    pub fn protect_except(
        &mut self,
        name: &'static str,
        path: impl Into<PathBuf>,
        open: Vec<PathBuf>,
    ) {
        let rule = Rule {
            name,
            scope: Scope::SubtreeExcept(path.into(), open),
        };
        self.compiled.add(&rule, self.rules.len());
        self.rules.push(rule);
    }

    /// This folder was named explicitly: a person chose it, or it is this
    /// user's own temporary folder. That lifts the blanket rules about other
    /// drives and macOS's working files, and only from here down. Everything
    /// else in the table still applies there.
    pub fn approve(&mut self, root: &Path) {
        let root = paths::normalize(root);
        // Naming `/Volumes`, or anything above it, opens nothing up.
        let below_a_blanket = self.rules.iter().any(|rule| {
            LIFTABLE.contains(&rule.name)
                && matches!(&rule.scope, Scope::Subtree(all) if paths::is_strictly_within(&root, all))
        });
        let folded = paths::folded_components(&root);
        if below_a_blanket && !self.approved.contains(&folded) {
            self.approved.push(folded);
        }
    }

    /// A launcher's own records call this folder its library. On Windows those
    /// lie among the installed applications, and what a removed game left in
    /// one is no application. Everything else in the table still applies.
    pub fn open_library(&mut self, folder: &Path) {
        let among_programs = self.rules.iter().any(|rule| {
            rule.name == PROGRAMS
                && matches!(&rule.scope, Scope::Subtree(all) if paths::is_strictly_within(folder, all))
        });
        let folded = paths::folded_components(folder);
        if among_programs && !self.libraries.contains(&folded) {
            self.libraries.push(folded);
        }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The tool that manages this place by itself: a package cache, a store, a
    /// registry. Taking single files or whole folders out of one because of
    /// their size or age breaks it, so only the workshop, which knows each
    /// tool's rules, may propose anything here. The same goes for a folder
    /// with such a place somewhere inside.
    pub fn kept_by_tool(&self, path: &Path) -> Option<&'static str> {
        self.tools
            .iter()
            .find(|(_, folder)| {
                is_within(path, folder)
                    || (is_within(folder, path) && std::fs::symlink_metadata(folder).is_ok())
            })
            .map(|(tool, _)| *tool)
    }

    /// A protected place *inside* `dir`, if there is one that can be named
    /// without walking: a protected subtree, or the home folder itself.
    ///
    /// Moving a folder moves everything in it, so a folder that contains
    /// something protected is refused just as firmly as the protected thing.
    /// Rules that match by name anywhere (`.git`, `*.kdbx`) need a walk; see
    /// [`crate::scanning::measure`].
    pub fn protected_inside(&self, dir: &Path) -> Option<&'static str> {
        let dir = paths::normalize(dir);
        if paths::is_within(&self.home, &dir) {
            return Some("your home folder");
        }
        self.rules.iter().find_map(|rule| match &rule.scope {
            Scope::Subtree(root) | Scope::SubtreeExcept(root, _)
                if paths::is_strictly_within(root, &dir) =>
            {
                Some(rule.name)
            }
            _ => None,
        })
    }

    /// The rule that recognises something by its own lowercased name.
    ///
    /// For a walk that already knows the folder it started in is not
    /// protected and holds no protected location: what is left to check is
    /// each name it meets, without taking its whole path apart again.
    pub fn name_rule(&self, name_lower: &str) -> Option<&'static str> {
        self.compiled
            .name_match(name_lower)
            .map(|index| self.rules[index].name)
    }

    /// The first rule that forbids this path, if any.
    ///
    /// Called for every entry in a scan, so the candidate path is folded once
    /// and compared against the pre-folded table.
    pub fn rule_for(&self, path: &Path) -> Option<&Rule> {
        self.first_rule(path, false)
    }

    /// The rule against putting something back here, if there is one. What was
    /// taken out of a game library goes back into it, also when the launcher
    /// whose library it was has gone since.
    pub fn rule_against_return(&self, path: &Path, category: Category) -> Option<&Rule> {
        self.first_rule(path, category == Category::Games)
    }

    fn first_rule(&self, path: &Path, was_library: bool) -> Option<&Rule> {
        let folded = paths::folded_components(path);
        let name_lower = folded.last().cloned().unwrap_or_default();
        let below_one_of = |roots: &[Vec<String>]| roots.iter().any(|r| folded.starts_with(r));
        let chosen = below_one_of(&self.approved);
        let library = was_library || below_one_of(&self.libraries);
        self.compiled
            .first_match(&folded, &name_lower, |index| {
                let name = self.rules[index].name;
                chosen && LIFTABLE.contains(&name) || library && name == PROGRAMS
            })
            .map(|index| &self.rules[index])
    }

    /// Protected places below this folder, for something about to take the
    /// folder as a whole: why, and where from here.
    pub fn places_inside(&self, folder: &Path) -> Vec<(&'static str, String)> {
        let depth = paths::folded_components(folder).len();
        self.rules
            .iter()
            .filter_map(|rule| match &rule.scope {
                Scope::Subtree(path) | Scope::SubtreeExcept(path, _) => Some((rule.name, path)),
                _ => None,
            })
            .filter(|(_, path)| {
                paths::is_strictly_within(path, folder) && path.symlink_metadata().is_ok()
            })
            .map(|(name, path)| {
                let normalized = paths::normalize(path);
                let below: Vec<String> = normalized
                    .components()
                    .skip(depth)
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                (name, below.join("/"))
            })
            .collect()
    }

    pub fn is_protected(&self, path: &Path) -> bool {
        self.rule_for(path).is_some()
    }

    /// Why this path counts as the user's own content, if it does.
    pub fn sensitivity(&self, path: &Path) -> Option<&'static str> {
        self.sensitive
            .iter()
            .find(|a| is_within(path, &a.root))
            .map(|a| a.reason)
    }

    /// Paths so close to a root that acting on them is never sensible,
    /// regardless of what any detector thinks.
    ///
    /// Removing `~/Library` or `C:\Users\me\AppData` would be catastrophic and
    /// no evidence could justify it.
    pub fn is_too_shallow(&self, path: &Path) -> bool {
        let normalized = paths::normalize(path);
        // Named folders only: a drive prefix (`C:`) and the root separator
        // are not depth. Counting them made `C:\Users` and `C:\Windows` three
        // components deep on Windows, one more than the limit below — so the
        // limit that holds `/Users` never held them.
        let depth = normalized
            .components()
            .filter(|c| matches!(c, std::path::Component::Normal(_)))
            .count();
        // A filesystem root or anything directly beneath one: `/`, `/Users`,
        // `C:\`, `C:\Users`, `D:\Games`.
        if depth <= 1 {
            return true;
        }
        // The root of a mounted drive is as structural as `C:\`.
        if is_drive_top(&normalized) {
            return true;
        }
        match paths::depth_below(&normalized, &self.home) {
            // The home directory itself, or a direct child of it that is a
            // well-known top-level folder.
            Some(0) => true,
            Some(1) => TOP_LEVEL_HOME_FOLDERS
                .iter()
                .any(|f| paths::file_name_lower(&normalized) == *f),
            _ => false,
        }
    }

    #[cfg(test)]
    pub(crate) fn rule_names(&self) -> Vec<&'static str> {
        self.rules.iter().map(|r| r.name).collect()
    }
}

/// `/Volumes/Work`, `/mnt/data`: a mounted drive, rather than something on it.
fn is_drive_top(normalized: &Path) -> bool {
    let mut named = normalized.components().filter_map(|c| match c {
        std::path::Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
        _ => None,
    });
    named
        .next()
        .is_some_and(|first| matches!(first.as_str(), "volumes" | "mnt" | "media" | "run"))
        && named.next().is_some()
        && named.next().is_none()
}

/// Direct children of home that are structural, not disposable.
const TOP_LEVEL_HOME_FOLDERS: [&str; 12] = [
    "library",
    "documents",
    "desktop",
    "downloads",
    "pictures",
    "movies",
    "music",
    "videos",
    "public",
    "appdata",
    "applications",
    "sites",
];

fn user_content_areas(home: &Path) -> Vec<SensitiveArea> {
    let mut areas = vec![
        ("it is in Documents", home.join("Documents")),
        ("it is on the Desktop", home.join("Desktop")),
        ("it is in Pictures", home.join("Pictures")),
        ("it is in Music", home.join("Music")),
        ("it is in Movies", home.join("Movies")),
        ("it is in Videos", home.join("Videos")),
    ];
    // Windows lets people move these. What the system says comes on top.
    type Known = fn() -> Option<PathBuf>;
    let known: [(&str, Known, &str); 5] = [
        ("it is in Documents", dirs::document_dir, "Documents"),
        ("it is on the Desktop", dirs::desktop_dir, "Desktop"),
        ("it is in Pictures", dirs::picture_dir, "Pictures"),
        ("it is in Music", dirs::audio_dir, "Music"),
        ("it is in Videos", dirs::video_dir, "Videos"),
    ];
    for (reason, known, name) in known {
        let place = crate::platform::util::personal(home, known, name);
        areas.push((reason, place));
    }
    for name in ["Projects", "Workspace", "Developer", "src", "code"] {
        areas.push(("it is in a projects folder", home.join(name)));
    }
    areas
        .into_iter()
        .filter(|(_, root)| !is_within(home, root))
        .map(|(reason, root)| SensitiveArea { reason, root })
        .collect()
}

#[cfg(target_os = "macos")]
fn system_rule_name(rel: &str) -> &'static str {
    if rel.contains("1Password") || rel.contains("Bitwarden") || rel.contains("KeePass") {
        "Password vault"
    } else if rel.contains("Mobile Documents") || rel.contains("CloudStorage") {
        "Cloud sync folder"
    } else if rel.contains("Containers") {
        "Sandboxed application data"
    } else {
        "Personal data managed by macOS"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> ProtectedPaths {
        ProtectedPaths::for_home("/Users/testuser")
    }

    #[test]
    fn credentials_are_protected_on_every_platform() {
        let t = table();
        for p in [
            "/Users/testuser/.ssh/id_ed25519",
            "/Users/testuser/.ssh",
            "/Users/testuser/.gnupg/secring.gpg",
            "/Users/testuser/.aws/credentials",
            "/Users/testuser/.kube/config",
            "/Users/testuser/.password-store/site.gpg",
            "/Users/testuser/Downloads/vault.kdbx",
            "/Users/testuser/Downloads/server.pem",
            "/Users/testuser/Downloads/.netrc",
            "/Users/testuser/anywhere/wallet.dat",
        ] {
            assert!(t.is_protected(Path::new(p)), "{p} should be protected");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_folder_on_another_drive_is_looked_at_only_once_somebody_chose_it() {
        let mut t = table();
        let work = Path::new("/Volumes/Work/Projects/app/target");
        assert!(t.is_protected(work));
        t.approve(Path::new("/Volumes/Work/Projects"));
        assert!(!t.is_protected(work));
        assert!(t.is_protected(Path::new("/Volumes/Work/Photos")));
        assert!(t.is_protected(Path::new("/Volumes/Other/Projects")));
        // Everything else still holds there.
        assert!(t.is_protected(Path::new("/Volumes/Work/Projects/app/.git")));
        assert!(t.is_protected(Path::new("/Volumes/Work/Projects/deploy.pem")));

        // A whole drive can be looked at, but not moved, and choosing it does
        // not open up what the system keeps on every drive.
        let mut t = table();
        t.approve(Path::new("/Volumes/Work"));
        assert!(!t.is_protected(work));
        assert!(t.is_too_shallow(Path::new("/Volumes/Work")));
        assert!(t.is_protected(Path::new("/Volumes/Work/.Trashes/501/x")));
        assert!(t.is_protected(Path::new("/Volumes/Work/Backups.backupdb/Mac/x")));

        // There is no choosing all of them, or anything a firmer rule covers.
        let mut t = table();
        for greedy in ["/Volumes", "/", "/System", "/Users/testuser/.ssh"] {
            t.approve(Path::new(greedy));
        }
        assert!(t.is_protected(work));
        assert!(t.is_protected(Path::new("/System/Library/x")));
        assert!(t.is_protected(Path::new("/Users/testuser/.ssh/id_rsa")));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn only_the_named_temporary_folder_is_opened_up() {
        let mut t = table();
        let base = Path::new("/private/var/folders/ab/cdef");
        assert!(t.is_protected(&base.join("T/cargo-install")));
        t.approve(&base.join("T"));
        assert!(!t.is_protected(&base.join("T/cargo-install")));
        assert!(t.is_protected(&base.join("C/com.apple.nsurlsessiond")));
        assert!(t.is_protected(Path::new("/private/var/folders/zz/other/T/x")));
    }

    #[test]
    fn repository_internals_are_protected_wherever_they_live() {
        let t = table();
        assert!(t.is_protected(Path::new("/Users/testuser/code/proj/.git/objects/ab/cd")));
        assert!(t.is_protected(Path::new("/tmp/whatever/.hg/store")));
        // ...but the working tree itself is not blanket-protected, or we could
        // never surface a stale build directory.
        assert!(!t.is_protected(Path::new("/Users/testuser/code/proj/target")));
    }

    #[test]
    fn cloud_sync_folders_are_protected() {
        let t = table();
        assert!(t.is_protected(Path::new("/Users/testuser/Dropbox/taxes/2019.pdf")));
        assert!(t.is_protected(Path::new("/Users/testuser/OneDrive/x")));
    }

    #[test]
    fn a_protected_rule_reports_why() {
        let t = table();
        let rule = t
            .rule_for(Path::new("/Users/testuser/.ssh/config"))
            .unwrap();
        assert_eq!(rule.name, "SSH keys");
    }

    #[test]
    fn ordinary_rummaging_ground_is_not_protected() {
        let t = table();
        for p in [
            "/Users/testuser/Downloads/Chrome.dmg",
            "/Users/testuser/Downloads/old-game-cache",
            "/Users/testuser/Library/Caches/com.example.app",
        ] {
            assert!(!t.is_protected(Path::new(p)), "{p} should be reachable");
        }
    }

    #[test]
    fn structural_folders_are_too_shallow_to_act_on() {
        let t = table();
        for p in [
            "/",
            "/Users",
            "/Users/testuser",
            "/Users/testuser/Library",
            "/Users/testuser/Downloads",
            "/Users/testuser/Documents",
        ] {
            assert!(t.is_too_shallow(Path::new(p)), "{p} must never be a target");
        }
        assert!(!t.is_too_shallow(Path::new("/Users/testuser/Downloads/thing.dmg")));
        assert!(!t.is_too_shallow(Path::new("/Users/testuser/Library/Caches/x")));
    }

    /// A home folder whose dotfiles live in a repository, as many do.
    #[cfg(unix)]
    #[test]
    fn a_protected_place_stays_protected_where_a_link_says_it_is() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let home = paths::resolved(temp.path()).unwrap().join("me");
        let dotfiles = home.join("Code/dotfiles");
        let drive = home.parent().unwrap().join("drive");
        for folder in ["ssh", "claude/projects", "claude/debug"] {
            std::fs::create_dir_all(dotfiles.join(folder)).unwrap();
        }
        std::fs::create_dir_all(drive.join("cargo/registry")).unwrap();
        std::fs::create_dir_all(drive.join("Papers")).unwrap();
        symlink(dotfiles.join("ssh"), home.join(".ssh")).unwrap();
        symlink(dotfiles.join("claude"), home.join(".claude")).unwrap();
        symlink(drive.join("cargo"), home.join(".cargo")).unwrap();
        symlink(drive.join("Papers"), home.join("Documents")).unwrap();
        // Everything in one place, and that place is home.
        symlink(&home, home.join("Sync")).unwrap();

        let mut table = ProtectedPaths::for_home(&home);
        table.approve(home.parent().unwrap());
        assert!(table.is_protected(&dotfiles.join("ssh/config")));
        assert!(table.is_protected(&dotfiles.join("claude/projects/chat.jsonl")));
        assert_eq!(table.rule_for(&dotfiles.join("bin/tool")), None);
        assert_eq!(table.rule_for(&home.join("Code/app/target")), None);
        assert!(table
            .kept_by_tool(&drive.join("cargo/registry/x"))
            .is_some());
        assert!(table.sensitivity(&drive.join("Papers/thesis")).is_some());
        // What is open to some detectors at its own place is open here too.
        for (folder, open) in AGENT_FOLDERS {
            if *folder == ".claude" {
                for inside in *open {
                    assert!(!table.is_protected(&dotfiles.join("claude").join(inside)));
                }
            }
        }
    }

    #[test]
    fn backups_are_recognised_on_any_drive() {
        let mut table = ProtectedPaths::for_home("/Users/testuser");
        table.approve(Path::new("/Volumes/Big/Everything"));
        for backup in [
            "MobileSync/Backup/00008101/Manifest.db",
            "Mac.backupbundle",
            "FileHistory/me/PC/Data/C/thesis.docx",
            "Backups.backupdb/Mac/Latest",
        ] {
            let path = Path::new("/Volumes/Big/Everything").join(backup);
            assert!(table.is_protected(&path), "{backup}");
        }
        assert!(!table.is_protected(Path::new("/Volumes/Big/Everything/Old/x.zip")));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn only_a_launchers_own_library_is_open_among_the_applications() {
        let mut table = ProtectedPaths::for_home("/Users/testuser");
        // Somebody installed a game right among the applications.
        table.open_library(Path::new("/Applications"));
        // Not among the applications: nothing to open.
        table.open_library(Path::new("/Users/testuser/.ssh"));
        assert!(table.is_protected(Path::new("/Applications/Steam/steamapps/common/Old")));
        table.open_library(Path::new("/Applications/Steam/steamapps"));
        assert!(!table.is_protected(Path::new("/Applications/Steam/steamapps/common/Old")));
        for closed in [
            "/Applications/Steam/appcache",
            "/Applications/Editor.app",
            "/Applications/Steam/steamapps/common/Old/.git/config",
            "/Applications/Steam/steamapps/common/Old/license.key",
            "/Users/testuser/.ssh/config",
        ] {
            assert!(table.is_protected(Path::new(closed)), "{closed}");
        }
        // A person cannot open it up by choosing a folder in there.
        table.approve(Path::new("/Applications/Editor.app/Contents"));
        assert!(table.is_protected(Path::new("/Applications/Editor.app/Contents/x")));
        // What came out of a library goes back, and nothing else does.
        let gone = Path::new("/Applications/Epic/Old/data.pak");
        assert!(table.rule_against_return(gone, Category::Games).is_none());
        assert!(table.rule_against_return(gone, Category::Caches).is_some());
        let key = Path::new("/Applications/Epic/Old/id_rsa");
        assert!(table.rule_against_return(key, Category::Games).is_some());
    }

    #[test]
    fn user_content_areas_are_flagged_but_reachable() {
        let t = table();
        assert_eq!(
            t.sensitivity(Path::new("/Users/testuser/Desktop/Screenshot.png")),
            Some("it is on the Desktop")
        );
        assert_eq!(
            t.sensitivity(Path::new("/Users/testuser/Documents/thesis.docx")),
            Some("it is in Documents")
        );
        assert_eq!(
            t.sensitivity(Path::new("/Users/testuser/Library/Caches/x")),
            None
        );
        // Flagged, not forbidden — the screenshot detector still needs to see it.
        assert!(!t.is_protected(Path::new("/Users/testuser/Desktop/Screenshot.png")));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn macos_system_territory_is_protected() {
        let t = table();
        for p in [
            "/System/Library/CoreServices",
            "/usr/bin/env",
            "/Applications/Safari.app",
            "/Library/Keychains/System.keychain",
            "/Users/testuser/Library/Mobile Documents/com~apple~CloudDocs/x",
            "/Users/testuser/Library/Containers/com.apple.Notes",
            "/Users/testuser/Library/Application Support/MobileSync/Backup",
            "/Users/testuser/Library/Application Support/Google/Chrome/Default/Login Data",
            "/Volumes/Backup/anything",
        ] {
            assert!(t.is_protected(Path::new(p)), "{p} should be protected");
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn case_variations_do_not_defeat_the_table() {
        let t = table();
        assert!(t.is_protected(Path::new("/Users/TestUser/.SSH/ID_RSA")));
        assert!(t.is_protected(Path::new("/SYSTEM/Library")));
    }

    #[test]
    fn a_runtime_rule_protects_scuttles_own_drawer() {
        let mut t = table();
        let drawer = "/Users/testuser/Library/Application Support/Scuttle";
        assert!(!t.is_protected(Path::new(drawer)));
        t.also_protect("Scuttle's own files", drawer);
        assert!(t.is_protected(Path::new(drawer)));
        assert!(t.is_protected(Path::new(&format!("{drawer}/Quarantine/abc/thing.dmg"))));
    }

    #[test]
    fn no_rule_is_nameless() {
        assert!(table().rule_names().iter().all(|n| !n.is_empty()));
    }

    #[cfg(windows)]
    #[test]
    fn a_drive_and_its_top_folders_are_structural_on_windows() {
        let table = ProtectedPaths::for_home(r"C:\Users\tester");
        for path in [r"C:\", r"C:\Users", r"C:\Windows", r"D:\Games", r"c:\users"] {
            assert!(table.is_too_shallow(Path::new(path)), "{path}");
        }
        assert!(!table.is_too_shallow(Path::new(r"D:\Games\Old")));
    }

    #[cfg(unix)]
    #[test]
    fn a_mounted_drive_root_is_structural() {
        let table = ProtectedPaths::for_home("/Users/tester");
        assert!(table.is_too_shallow(Path::new("/Volumes/Backup")));
        assert!(table.is_too_shallow(Path::new("/Users")));
        assert!(!table.is_too_shallow(Path::new("/Volumes/Backup/old")));
    }

    #[test]
    fn a_folder_holding_something_protected_is_known_to() {
        let table = ProtectedPaths::for_home("/home/tester");
        assert!(table.protected_inside(Path::new("/home")).is_some());
        assert!(table
            .protected_inside(Path::new("/home/tester/Downloads"))
            .is_none());
    }
}
