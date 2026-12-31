# Privacy

Scuttle checks selected locations on your computer. This document is about what it
does with that.

## The short version

Nothing about you or your files leaves the machine. No accounts, no cloud
analysis, no telemetry, no crash reporting.

Scuttle makes **one kind of network request**: it asks GitHub whether a newer
version exists. That request is a plain HTTPS `GET` for a small file at
`github.com/acltabontabon/scuttle/releases/…`, made shortly after Scuttle starts
and about once a day while it stays running. It carries no identifier and nothing
about your files; like any web request it reveals your IP address to GitHub and
the standard `User-Agent` of the update library. Nothing is downloaded until you
choose to, and downloading fetches a release file from the same place. You can
turn the checks off in **Settings → About**; **Check for updates** then still
works when you ask.

This is the reason the dependency tree contains an HTTP client: it is there
for updates and for nothing else, and every update it fetches is verified
against a signature before it is used.

## What Scuttle looks at

**Metadata, nearly always.** Paths, file names, sizes, timestamps, extensions,
directory structure, and information the platform already publishes about
installed applications and running processes.

Of a running process Scuttle looks at its name, where its program is, which
folder it works in and which paths it was given, to tell whether a build is
going on in *this* project. Command lines are reduced to the paths in them the
moment they are read, because people put passwords there. Where a name says too
little, the word for what a program was told to do is kept as well: `run` of
`npm run`, `pytest` of `python -m pytest`. All of it stays in memory until the
scan or the move is over.

**Contents, in these specific cases:**

1. **Your projects.** To know what a folder is, Scuttle reads the small files
   that say so: manifests and lockfiles (`Cargo.toml`, `package.json`,
   `build.gradle`, `pyproject.toml`, a Unity project version, …), the markers
   build tools leave in their output, and from Git the index, the last commit's
   list of files and the ignore rules. Source files are never opened, only
   measured. Nothing is run, not even Git. This is on unless you switch off
   **Scan projects**, and background checks do it too.
2. **Game launchers.** The records Steam, Epic, GOG and Ubisoft keep of what is
   installed and where.
3. **Duplicate detection** hashes file contents (BLAKE3) to confirm that two
   same-size files really are identical. The hash is compared and, for
   files under 128 MB that go to quarantine, stored. The contents are never
   stored.
4. **Screenshot grouping** decodes images to compute a 64-bit perceptual hash,
   to find near-identical captures. The image is decoded, hashed and dropped.
5. **Archives you may have unpacked.** The list of files at the end of a `.zip`
   is read, and if everything in it seems to be unpacked beside it, those files
   are read once to compare checksums. Nothing is stored or unpacked.
6. **Application metadata** — `Info.plist` on macOS, the uninstall registry on
   Windows — is read to find out what is installed.
7. **Dependency cache inspection**, if you switch it on, reads bounded Maven POMs and
   `_remote.repositories` origin markers, Gradle dependency lockfiles and wrapper
   properties, Node `package.json`, npm lockfiles/shrinkwrap and selected Yarn
   package manifests. It does not execute tools or scripts, read Maven/npm/Gradle
   credential settings, contact registries or inspect project `node_modules`.
   Background checks do not run it. Its report stays in memory; only preferences
   and custom locations are saved. OS-managed access timestamps may change when
   manifests are read; Scuttle never treats them as last-use evidence.
8. **Organization** uses filenames and metadata to find loose screenshots and
   installers. Opening the review decodes bounded local screenshot thumbnails;
   moving and undoing read file contents to verify integrity with BLAKE3.
   Thumbnails are not persisted or uploaded. No OCR or content classification
   is performed, and background checks never run organization.

Files that are only in the cloud are never downloaded to look at them.

Scuttle does not read documents to classify them. A folder is judged by the
shape of what is in it — extensions, names, counts — not by opening the files.
Knowing a folder holds seventeen `.sav` files is enough to be careful, and
opening them would tell us nothing more useful.

## What Scuttle never reads

The protected-path table is pruned at traversal, not just filtered from
results. These are never opened, never measured, never counted:

- SSH and GPG keys, cloud credentials, password stores
- Password vaults (`.kdbx`, `.opvault`, `.keychain`, …)
- Browser profiles
- What coding agents keep about you: conversations, memories, settings, sign-ins
- Version-control internals, apart from the read-only exception for projects
  described above
- Cloud-sync folders (Dropbox, OneDrive, iCloud Drive, Google Drive, …)
- Backups of phones and tablets, Time Machine and File History
- Sandboxed application containers
- The operating system's own directories

See [safety.md](safety.md) for the full table.

## What is stored, and where

A single SQLite database:

- macOS — `~/Library/Application Support/Scuttle/scuttle.db`
- Windows — `%LOCALAPPDATA%\Scuttle\scuttle.db`

It holds scan runs, findings, evidence, what you kept or excluded, quarantine
records, where the quarantine folders are, cleanup history and settings. Findings include
full paths — they have to, since that's what the actions operate on.

For a build it stores which project it belongs to, sizes, dates, and one
fingerprint made from the names, sizes and dates inside, so that the same thing
can be recognized before it moves. No source contents and no Git history.

It does **not** hold an index of your filesystem. Scuttle is not Spotlight.
Only files that became findings are recorded, and old scans are pruned on
launch.

What is in quarantine lies beside it under `Quarantine/`, one directory per item,
with a JSON manifest recording where each came from and why. Things from another
drive are held on that drive instead, in a hidden folder called
`.scuttle-drawer` that only your account can open where the drive supports that.

If the database is ever damaged, Scuttle sets it aside as
`scuttle-damaged-<time>.db` in the same directory and starts a new one. You can
delete the old file.

To remove everything Scuttle knows, quit it and delete that directory, and
`.scuttle-drawer` on other drives you cleaned. (Restore anything you still want
from quarantine first: deleting the folders deletes what is in them.) **Settings →
Privacy** clears the scan results or the history alone.

## Logging

File paths expose usernames, project names, client names and personal content.
So:

- **Paths are not logged at normal levels.** Scan problems are recorded as
  counts by category — "12 permission denied" — not as lists of paths.
- Non-fatal traversal errors keep only the final path component, never the
  full path.
- File contents are never logged.
- Detailed paths appear in the dry-run and dependency cache reports,
  and in what the command line prints,
  which you have to ask for explicitly, and in `SCUTTLE_LOG=debug` output.

Logs go to stderr. Scuttle does not write a log file.

## Clipboard, notifications, background activity

Scuttle does not read the clipboard.

Everything below is **off by default**. With all of it off, Scuttle behaves
exactly as it always has: closing the window quits it, and it does nothing at
all when you are not looking at it.

### Staying in the menu bar

**Keep Scuttle in the menu bar** (on Windows, in the system tray) makes closing
the window hide it instead of quitting. Quitting — from the icon's own menu,
with ⌘Q, or by logging out or shutting down — always quits, and Scuttle never
delays a shutdown. Quitting stops its background work with it: there is no
helper process, no service and no daemon.

### Background checks

**Check in the background** is a separate setting, and needs the
first one. When it is on, Scuttle scans at most once a day.

**What a background check looks at is deliberately less than a scan you start.** It
uses the same folders, the same decisions of yours and the same safety rules,
and it reads the small files that say what a project is (the first two points
above). It opens no file of your own, so it cannot find duplicates,
near-identical screenshots or archives already unpacked, all of which need
reading. The application says so, because an empty list should not be
mistaken for a place that was searched.

It never moves, deletes or selects anything. Discovery and modification stay
separate; a check that found something has found something, and that is all.

### How Scuttle decides it is a reasonable moment

It defers when the window is open, when Scuttle is already busy, when the
machine is on battery, in a low-power or battery-saving mode, reporting
thermal pressure, or (on macOS) carrying a high load average. Those come from
`pmset` and `GetSystemPowerStatus`, which need no permission and no elevation.

**This is not idle detection, and Scuttle does not claim it is.** A quiet
machine on mains power is not proof that you have stepped away. Aggregate idle
time is published without a permission prompt on both platforms, and Scuttle
deliberately does not collect it, because no honest claim can be built on a
number that cannot tell a reader from an empty chair. Every signal here is a
reason to *defer*, never evidence about you.

Scuttle does not watch the filesystem, keep a queue of missed checks, retry a
skipped one, prevent the machine sleeping, wake it, or run a check straight
after it wakes.

### Notifications

Off by default, and a third separate setting. Permission is asked for at the
moment you turn it on, and refusing it leaves everything else working.

At most one summary a day, only when something genuinely new has turned up,
and only ever counts by category — "3 old installers to review". Filenames
and paths are never in it, because a summary can appear on a lock screen.
These are ordinary system notifications, so Focus and Do Not Disturb apply
normally; Scuttle has no pop-up of its own.

### Permissions this adds

None beyond ordinary notification permission, and only if you ask for
notifications. Specifically, Scuttle does not request Accessibility, Input
Monitoring or Screen Recording, installs no keyboard or mouse hooks, reads no
window titles, records no screen, and does not enumerate running applications
to infer what you are doing. Background mode needs no administrator rights.

## Permissions

On macOS, reading Downloads, Desktop and Documents triggers the system's own
consent prompts. Scuttle asks for nothing beyond that — no Full Disk Access, no
accessibility permissions. Denying a prompt means Scuttle sees less; it will
report the places it could not read rather than failing.

On Windows, Scuttle reads the uninstall registry hives under `HKLM` and `HKCU`
for installed-application names, and those of GOG and Ubisoft for installed
games. It requires no elevation.

## Organization records

The local SQLite database also stores organization opportunities, registered
destinations, successful grouping preferences, and a separate durable move
journal. The journal contains original and destination paths, file identities,
content hashes, timestamps and per-file outcomes. It supports recovery and Undo
after a restart and is not pruned with scans or expired with quarantine. Review
plans stay in memory and must be rebuilt after restarting.
