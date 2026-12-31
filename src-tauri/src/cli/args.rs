//! What was typed, and what it means.

use std::path::PathBuf;

use super::{Launch, BACKGROUND_FLAG};

#[derive(Debug)]
pub enum Command {
    Window(Launch),
    Help,
    Version,
    Scan {
        developer: bool,
        path: Option<PathBuf>,
        json: bool,
    },
    Projects {
        json: bool,
    },
    Inspect {
        project: String,
        json: bool,
    },
    Clean {
        dry_run: bool,
        developer: bool,
        json: bool,
    },
    QuarantineList {
        json: bool,
    },
    Restore {
        ids: Vec<String>,
    },
    History {
        json: bool,
    },
    /// `--drawer-report` and `--dry-run`, as they have always been.
    DrawerReport,
    OldDryRun {
        developer: bool,
    },
}

/// What cannot be understood, in a sentence.
#[derive(Debug, PartialEq, Eq)]
pub struct Wrong(String);

impl std::fmt::Display for Wrong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub const HELP: &str = concat!(
    "Scuttle ",
    env!("CARGO_PKG_VERSION"),
    ": intelligent disk cleanup for developers.

Usage: scuttle [command]

With no command, the application opens.

Look (changes nothing outside Scuttle's own records)
  scan                     Scan the folders in Settings and keep the result.
  scan --developer         The same scan; print only what development left.
  scan --path <folder>     Look for projects in one folder. Printed, not kept.
  projects                 Projects from the last scan, most to clean first.
  inspect <project>        One project, by name, id or path.
  clean --dry-run          What `clean --recommended` would move right now.
  quarantine list          What is in quarantine.
  history                  What was cleaned up, restored and removed.

Change
  clean --recommended      Move everything recommended to quarantine. Shows
                           the list and asks first; there is no way to skip
                           the question. Add --developer to leave everything
                           else alone.
  restore <id>...          Put items back, or a whole cleanup by its id from
                           `history`. Never overwrites anything.

Options
  --json                   With any command under Look: print JSON.
  --version, --help

Also understood
  --dry-run                Scan and report everything, with every reason, and
                           keep nothing. --developer-debris looks in projects
                           even if Settings says not to.
  --drawer-report          Every quarantine record there has ever been.
  --background             Open without showing the window, if Scuttle is
                           set to stay in the menu bar. For the login item.

Exit codes
  0 done   1 failed   2 not understood   3 busy: another Scuttle is working
  4 nothing scanned yet, or no such item   5 not confirmed   6 partly done

Removing things permanently is only possible in the application.
Output contains full paths. Nothing is sent anywhere.
"
);

/// What is left of a command's own arguments, taken one by one.
struct Rest<'a> {
    command: &'a str,
    args: Vec<&'a str>,
}

impl<'a> Rest<'a> {
    fn flag(&mut self, name: &str) -> bool {
        let before = self.args.len();
        self.args.retain(|arg| *arg != name);
        self.args.len() != before
    }

    fn value(&mut self, name: &str) -> Result<Option<&'a str>, Wrong> {
        let Some(at) = self.args.iter().position(|arg| *arg == name) else {
            return Ok(None);
        };
        self.args.remove(at);
        if at < self.args.len() && !self.args[at].starts_with("--") {
            Ok(Some(self.args.remove(at)))
        } else {
            Err(Wrong(format!("{name} needs a value.")))
        }
    }

    /// Nothing may be left over. Guessing what somebody meant is not for
    /// something that moves files.
    fn done(self) -> Result<(), Wrong> {
        match self.args.first() {
            None => Ok(()),
            Some(extra) => Err(Wrong(format!(
                "`scuttle {}` does not take {extra}.",
                self.command
            ))),
        }
    }
}

pub fn parse(args: &[String]) -> Result<Command, Wrong> {
    let has = |names: &[&str]| args.iter().any(|arg| names.contains(&arg.as_str()));
    if has(&["--help", "-h"]) || args.first().is_some_and(|arg| arg == "help") {
        return Ok(Command::Help);
    }
    if has(&["--version", "-V"]) {
        return Ok(Command::Version);
    }
    let Some(command) = args.first().filter(|arg| !arg.starts_with('-')) else {
        // The flags from before there were commands. Anything else among them
        // is left alone: the system passes some of its own.
        if has(&["--drawer-report"]) {
            return Ok(Command::DrawerReport);
        }
        if has(&["--dry-run"]) {
            return Ok(Command::OldDryRun {
                developer: has(&["--developer-debris", "--developer"]),
            });
        }
        return Ok(Command::Window(Launch {
            background: has(&[BACKGROUND_FLAG]),
        }));
    };
    let mut rest = Rest {
        command,
        args: args[1..].iter().map(String::as_str).collect(),
    };
    let command = match command.as_str() {
        "scan" => {
            let path = rest.value("--path")?.map(PathBuf::from);
            Command::Scan {
                developer: rest.flag("--developer"),
                path,
                json: rest.flag("--json"),
            }
        }
        "projects" => Command::Projects {
            json: rest.flag("--json"),
        },
        "inspect" => {
            let json = rest.flag("--json");
            if rest.args.is_empty() {
                return Err(Wrong(
                    "Which project? `scuttle projects` lists them.".into(),
                ));
            }
            Command::Inspect {
                project: rest.args.remove(0).to_string(),
                json,
            }
        }
        "clean" => {
            let (dry_run, recommended) = (rest.flag("--dry-run"), rest.flag("--recommended"));
            let json = rest.flag("--json");
            if !dry_run && !recommended {
                return Err(Wrong(
                    "Say what to do: `scuttle clean --dry-run` or `scuttle clean --recommended`."
                        .into(),
                ));
            }
            if json && !dry_run {
                return Err(Wrong(
                    "--json is for commands that only look. Use it with --dry-run.".into(),
                ));
            }
            // With both, the one that changes nothing wins.
            Command::Clean {
                dry_run,
                developer: rest.flag("--developer"),
                json,
            }
        }
        "quarantine" => {
            if rest.args.first() == Some(&"list") {
                rest.args.remove(0);
            } else {
                return Err(Wrong("Did you mean `scuttle quarantine list`?".into()));
            }
            Command::QuarantineList {
                json: rest.flag("--json"),
            }
        }
        "restore" => {
            let ids: Vec<String> = rest.args.iter().map(|id| id.to_string()).collect();
            match ids.iter().find(|id| id.starts_with('-')) {
                Some(option) => {
                    return Err(Wrong(format!("`scuttle restore` does not take {option}.")))
                }
                None if ids.is_empty() => {
                    return Err(Wrong(
                        "Restore what? `scuttle quarantine list` shows the ids.".into(),
                    ))
                }
                None => rest.args.clear(),
            }
            Command::Restore { ids }
        }
        "history" => Command::History {
            json: rest.flag("--json"),
        },
        other => return Err(Wrong(format!("There is no command called {other}."))),
    };
    rest.done()?;
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Command, Wrong> {
        parse(
            &line
                .split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn nothing_and_what_the_system_adds_open_the_window() {
        for line in ["", "--background", "-psn_0_1234"] {
            assert!(matches!(read(line), Ok(Command::Window(_))), "{line}");
        }
        assert!(matches!(
            read("--background"),
            Ok(Command::Window(Launch { background: true }))
        ));
    }

    #[test]
    fn the_flags_from_before_still_mean_what_they_did() {
        assert!(matches!(
            read("--dry-run"),
            Ok(Command::OldDryRun { developer: false })
        ));
        assert!(matches!(
            read("--developer-debris --dry-run"),
            Ok(Command::OldDryRun { developer: true })
        ));
        assert!(matches!(read("--drawer-report"), Ok(Command::DrawerReport)));
        assert!(matches!(read("-V"), Ok(Command::Version)));
        assert!(matches!(read("scan --help"), Ok(Command::Help)));
    }

    #[test]
    fn commands_take_what_they_say_and_nothing_else() {
        assert!(matches!(
            read("scan --path ~/Code --json"),
            Ok(Command::Scan {
                path: Some(_),
                json: true,
                developer: false
            })
        ));
        assert!(matches!(
            read("clean --recommended --developer"),
            Ok(Command::Clean {
                dry_run: false,
                developer: true,
                json: false
            })
        ));
        assert!(matches!(
            read("clean --recommended --dry-run"),
            Ok(Command::Clean { dry_run: true, .. })
        ));
        for wrong in [
            "clean",
            "clean --recommended --yes",
            "clean --recommended --force",
            "clean --recommended --json",
            "clean --all",
            "scan --path",
            "scan --path --json",
            "inspect",
            "inspect one two",
            "quarantine",
            "quarantine empty",
            "restore",
            "restore --all",
            "remove abc",
            "projects extra",
        ] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
    }
}
