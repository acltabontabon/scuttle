# Command line

[Using Scuttle](using-scuttle.md) · [What Scuttle finds](detection.md) · [Safety model](safety.md)

`scuttle` is the application itself. With a command it answers in the terminal
and opens no window; without one it opens as usual. It uses the same engine, the
same database and the same rules, so a finding is never recommended in one and
refused in the other.

## Putting it on your path

**macOS.** The program is inside the application:

```sh
alias scuttle=/Applications/Scuttle.app/Contents/MacOS/scuttle
```

Put that line in `~/.zshrc` to keep it. For scripts, a symbolic link to the same
file in any folder on your `PATH` works too.

**Windows.** The application has no console, so a second program, `scuttle-cli.exe`,
is installed beside it. In PowerShell:

```powershell
Set-Alias scuttle "$env:LOCALAPPDATA\Scuttle\scuttle-cli.exe"
```

Put that line in your profile (`notepad $PROFILE`) to keep it. Everything below
is written with `scuttle`.

## Looking

None of these changes anything outside Scuttle's own records.

| Command | What it does |
| --- | --- |
| `scuttle scan` | Scans the folders in Settings and keeps the result, for the commands below and for the application |
| `scuttle scan --developer` | The same scan, but prints only builds, caches, agent leftovers and game development |
| `scuttle scan --path <folder>` | Looks for projects in one folder. Prints the result and does not keep it |
| `scuttle projects` | The projects of the last scan, with the most to clean up first |
| `scuttle inspect <project>` | One project, by name, id or path: what is running, each part, the evidence, and what it costs |
| `scuttle clean --dry-run` | What `clean --recommended` would move right now, checked again against the disk |
| `scuttle quarantine list` | What is held, where it came from, and when it expires |
| `scuttle history` | Cleanups, restores and removals |

```text
$ scuttle projects
Id             Recommended   Generated    Packages       Total  Project
e48fe48dfaae        294 MB      483 MB         0 B      483 MB  harbour-lights  (Rust, Bevy; active)
0ac0ff3b98ec        147 MB      147 MB         0 B      147 MB  fix-fog  (Rust, Bevy; worktree)
43735365bc76       78.0 MB     78.0 MB         0 B     78.1 MB  tide-tables  (Next.js)
```

## Changing

| Command | What it does |
| --- | --- |
| `scuttle clean --recommended` | Moves everything recommended to quarantine. Add `--developer` to leave everything else alone |
| `scuttle restore <id>…` | Puts items back, or a whole cleanup by its id from `history`. Never overwrites anything |

`clean --recommended` prints the exact list, then asks:

```text
4 items, 519 MB
Move 4 items to quarantine (519 MB)? Type yes to continue: yes
Moved 4 items to quarantine, 519 MB.
The space is not free yet: items are kept until you remove them in Scuttle, and what can be made again is removed after 14 days.
To undo this: `scuttle restore e5428168`
```

Each item is checked again right before it moves, exactly as in the application.
What changed since the scan stays where it is.

**Removing something permanently is not possible here.** Do that in the
application, under Quarantine.

## Scripts and coding agents

Every command under *Looking* takes `--json`:

```sh
scuttle clean --dry-run --json
```

The output is one object with `"schema": 1` and the name of the `command`. Fields
may be added within a schema; one that is removed or changes its meaning gets a
new number. Sizes are in bytes, times in seconds since 1970, and `level` is
`recommended`, `review` or `protected`. When `at_least` is true, something could
not be measured and the size is a lower bound. When `part_of` is set, the size is
included in that other finding too.

A cleanup is not something a script can start:

- `clean --recommended` needs the word `yes`, typed at a terminal. Input that is
  piped in does not count, and there is no `--yes` and no `--force`.
- It only ever moves what is recommended. Items up for review can be read here and
  chosen only in the application.
- No option turns off a protection, a check or quarantine.

This keeps an agent from cleaning up by accident or because a file told it to. It
is not a security boundary: a program that runs as you can imitate a terminal and
type the word, just as it can delete your files without Scuttle. Even then, only
recommended items move, every one of them is checked, and `scuttle restore` brings
them back.

## Together with the application

Only one of them works at a time. If the application, or another command, is
scanning or moving files, a command that needs to do the same stops with exit code
3 and changes nothing. Try again when it is done. Commands that only print what is
known work at any time.

A scan from the terminal is the last scan in the application too, and a cleanup
appears in History, marked as coming from the command line.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Done |
| 1 | Failed; the reason is on standard error |
| 2 | The command was not understood |
| 3 | Another Scuttle is working |
| 4 | Nothing scanned yet, or no such project, folder or item |
| 5 | Not confirmed; nothing was moved |
| 6 | Partly done; what was left out is listed |

Results go to standard output, progress and remarks to standard error.

## Other options

| Option | |
| --- | --- |
| `--version`, `--help` | |
| `--dry-run` | Scans and reports everything with every reason, and keeps nothing. With `--developer-debris` it looks in projects even if Settings says not to. The best thing to attach to a report of a wrong finding |
| `--drawer-report` | Every quarantine record there has ever been, from a read-only view of the database |
| `--background` | Opens without showing the window, if Scuttle is set to stay in the menu bar. Used by the login item |

The output contains full paths. Nothing is sent anywhere.
