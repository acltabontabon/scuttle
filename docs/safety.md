# Safety model

The design question behind every decision here is:

> What happens if the detector is wrong?

The answer has to be "nothing irreversible", and it has to come from the
architecture rather than from the detector being careful.

## Asymmetry

A missed cleanup candidate costs a user some disk space. A destructive false
positive costs them their SSH keys, their password vault, or their thesis.
These are not comparable, so Scuttle is not tuned to balance them.

Concretely, this is why:

- Age alone never reaches high confidence. A file is not unnecessary because it
  is old.
- Being *certain* about something risky is not permission to act on it.
- Any single piece of evidence can raise risk; none can lower it.
- A category can be highly confident and still never be recommended (large
  files, screenshots).
- "Nothing Scuttle looked at uses this" is never a reason. It has not looked
  everywhere.

## Four independent layers

Each can refuse on its own. A bug in one is caught by the next.

### 1. Path arithmetic (`safety/paths.rs`)

Every containment question compares **components**, never characters. The
classic bug is `/home/alice2` matching a prefix check against `/home/alice`;
there's a test named after it.

`..` is resolved textually and clamped at the root, so
`~/Downloads/../.ssh/id_ed25519` is correctly identified as being inside
`~/.ssh` and *not* inside `~/Downloads`. Comparisons are case-folded on macOS
and Windows, because otherwise a rule protecting `~/.ssh` is bypassed by
typing `~/.SSH`.

### 2. Protected paths (`safety/protected.rs`)

A table of places Scuttle never goes, consulted in three places: traversal
(don't even look), classification (refuse to surface), and action (refuse to
perform).

It covers credentials and keys, password vaults, version-control internals,
cloud-sync folders, browser profiles, backups of devices and of the computer
itself, sandboxed app data, the memories, conversations, settings and
instructions of coding agents, Scuttle's own files, and the operating system's
territory on each platform. A protected folder that is really a link (`~/.ssh`
kept in a repository of dotfiles, say) is protected at both ends.

Being pruned at traversal matters. A password vault isn't merely excluded from
results — it is never read, never measured, never counted.

Folders that a package manager looks after (`~/.cargo`, `~/.npm`, `~/.m2` and
their like) are **kept by their tool**: no general detector may offer them or
anything in them. Only a finding that recognized exactly which part of one the
tool itself calls disposable gets through.

A file that is only in the cloud takes up nothing here, so it is never a
finding. Scuttle also tells macOS not to download anything on its behalf, so
that looking at a folder cannot fill the disk it was asked to clear.

Separately, `is_too_shallow` refuses anything that is a volume root, the home
directory, or a structural top-level folder like `~/Library` or `~/Documents`.
No evidence can override it.

A third table marks **sensitive areas** — Documents, Desktop, Pictures,
projects folders. These are not forbidden, because screenshots live on the
Desktop and Scuttle would be useless if it couldn't look there. Instead,
anything found inside one gains `USER_CONTENT_DETECTED` as evidence, which
raises risk through the normal arithmetic rather than through a special case.

### 3. The safety net (`scanning::GuardedSink`)

Between every detector and the outside world. Nothing protected, nothing too
shallow, and nothing the user has told Scuttle to keep or ignore can become a
finding, whatever the detector believes. There is a test in which a detector
deliberately tries to surface an SSH private key, and it proves the net drops
it.

### 4. The action gate (`safety/validate.rs`)

The filesystem changes. The gate assumes it has:

```
did somebody decide to keep or ignore it, or the project it is in?
        ↓
what is it, live? (stored evidence + is it, or does it hold, an application?)
        ↓
does this request's bidding allow that eligibility?
        ↓
has every caution on it been acknowledged for this request?
        ↓
for the whole of it, or for every single piece that would go:
    is the path absolute, and not structurally off-limits?
    does a protected rule match it?
    is it still inside a scanned root?
    does any component below that root pass through a link?
    is it a link itself, or no longer the same kind of thing?
        ↓
 a build, a cache or leftovers that         anything else
 a recognizer found                               ↓
        ↓                                   does a tool look after it?
 recognize it again, from nothing                 ↓
        ↓                                   is what the finding says about
 same contents, same markers, same          applications still so?
 repository state? nothing tracked,               ↓
 nothing protected inside, nothing          a file: same size and date?
 using it right now?                        a folder: nothing protected or
        ↓                                   mounted in it, nothing written,
        ↓                                   added or taken away since?
        ↓                                         ↓
        └──────────────→ into quarantine ←────────┘
```

The gate runs for each thing immediately before that thing moves, not once for
a whole batch up front, so nothing gets old while it waits its turn. Any
material change is a refusal with a specific reason ("Its contents changed
since Scuttle looked"), not a warning the user can click through. The review
then offers **Check again**: the thing is measured and weighed anew, and the
review starts over with what is true now.

**What a finding rests on is asked again** (`safety/claims.rs`). A leftover is
one only while its application is not installed, and has not been started since.
An installer is unnecessary only while what it installs is there, or the newer
copy of it is. A shared cache waits until the program it belongs to has quit. If
the list of applications cannot be read just then, nothing that rests on it
moves.

**A folder is read from top to bottom once more.** The date of every file and
folder in it is compared with the moment the scan began, so a file written deep
inside shows, and so does one that was taken away or moved in with an old date.
What Finder leaves in a folder somebody looked into does not count. A folder
with a part Scuttle cannot read does not move, because nobody could say what
would go with it. Nor does one that another drive is mounted in: the drive would
go along, and removing the folder from quarantine would empty it.

Everything that moves anything goes through it: what Scuttle recommends, a
selection, one item from its details, a set of copies, findings of an
earlier scan, findings of a background check.

## Links, junctions and reparse points

Two rules:

**Traversal never follows them.** This makes loops structurally impossible and
means a link cannot carry a scan out of its roots. Both are tested, including
a symlink pointing at its own ancestor.

The one exception is where a look starts. People move Downloads, a folder of
projects, a game library or `~/.gradle` to another drive and leave a link behind.
Such a link is followed once, at the start (`paths::elsewhere`), and from then on
only the real place counts: it has to pass the same rules, findings carry its
name, and nothing is ever moved through the link. The gate follows the link anew,
so what a link leads to by then has to be what was found. A link in the place of a
folder all applications share (`~/Library/Caches`, `%LOCALAPPDATA%`) is not
followed at all. A folder that cannot be looked at is named in the results and
never stops the rest of a scan.

**Actions refuse to pass through them.** If any component *below the scanned
root* is a symlink, junction or reparse point, Scuttle declines rather than
resolving and hoping — the thing validated and the thing moved might not be the
same object.

Link detection is scoped to below the root deliberately. On macOS `/var` and
`/tmp` are themselves symlinks; on Windows `C:\Users\Public\Documents` is a
junction. Links above the area Scuttle was asked to look at are the operating
system's business. Links below it are the dangerous kind.

Rules go by names, so a second name for a place must not get anything past them:
`/Volumes/Macintosh HD/Users/me` is `/Users/me`. The gate asks for the real place
of everything it is handed and refuses what goes by another name.

## Confidence, impact and eligibility

Three questions, answered separately (`safety/assess.rs`), because one "risk"
rating cannot say three things. It once both let an application through and
stopped people moving their own files.

**Confidence** is how sure Scuttle is about what an item *is*, from the
evidence (`evidence::weigh`). The levels the user sees are coarse — High,
Medium, Low. "Confidence: 83.742%" is a tell of software that is guessing.

**Impact** is what moving it could disrupt:

| Impact | Examples |
| --- | --- |
| Regenerable | A cache with a rule, build output |
| Redownloadable | An installer in Downloads |
| Personal file | Screenshots, archives, documents, anything large |
| Application data | Leftover app folders, anything inside app-data areas |
| Application install | Anything that is, or holds, an installed or portable application |

**Eligibility** is which requests may move it, and what the screen calls it:

| Eligibility | On screen | Everything recommended | Items you selected | One item, chosen on its own |
| --- | --- | --- | --- | --- |
| Suggested | Recommended | yes | yes | yes |
| By choice | Review | no | yes, after its cautions | yes, after its cautions |
| Explicit only | Review | no | no | yes, after its cautions |
| Blocked | Protected | no | no | no |

*Suggested* needs all of: high confidence, regenerable or redownloadable, no
caution at all, and for a build or a cache of a developer tool everything under
[Builds, caches and agent leftovers](#builds-caches-and-agent-leftovers).
Application installs are *explicit only*; application data and personal files
are *by choice*; protected paths, version-controlled files, worktrees and things
that cannot be moved safely are *blocked*.

**Cautions** are specific, and are what a person accepts instead of being
refused: *changed recently* (in the last 7 days), *may be your work*, *in use*,
*application data*, *holds something you kept*, *will likely break an
application*, *Scuttle is unsure*. They are grouped by kind and accepted once for
a whole reviewed move (`MoveRequest::acknowledged`), never file by file. The gate
refuses an item with a caution that was not accepted (`needs_acknowledgement`),
whatever the interface did.

Low confidence is a caution, not a lock. A person's own recently edited file
can always be moved after the caution; nothing old is called unused and no
download is called unnecessary for being one.

### Applications are recognized by their shape

The Discord incident on Windows (0.1.0-alpha.2) came from the installers
detector accepting any `.exe` over 512 KB anywhere under the scan roots —
including `%LOCALAPPDATA%`. Discord's own `app-1.0.x\Discord.exe` matched the
installed "Discord" and was rated a confident, low-risk installer, so *Move everything
confident* could take it (and `Update.exe`, which every Discord
shortcut launches). Moving either breaks the application.

Name, extension, age, size and location are not evidence of disposability.
Neither is missing uninstall metadata, nor a process that is not running right
now. `platform/installations.rs` recognizes installations by structure:

* an updater (`Update.exe`) beside versioned `app-x.y.z` folders or `packages`;
* an Electron `resources/app.asar`;
* a program beside the libraries it loads (installed or portable);
* its own uninstaller;
* a macOS `.app` bundle;
* anything inside a platform install location (Program Files,
  `%LOCALAPPDATA%\Programs`, /Applications) or a registry `InstallLocation`.

A game library inside one of these is open to the detector for game launchers,
since that is where Steam keeps its first library on Windows. The library's own
folder is all that opens: the launcher, every other application and every
installed game stay closed.

Structure is checked at three points: the detectors skip it, the scan's safety
net (`GuardedSink`) tags anything at, inside or above an installation with
`PartOfInstalledApplication` evidence, and the gate checks the live filesystem
again before every move — so a finding recorded before Scuttle knew better is
still caught. A cache rule may name a folder beside an application, but a
cache finding that *is* or *holds* an application is dropped: finding a cache
never promotes its application folder.

## Acting on several things at once

Doing everything one finding at a time is its own kind of failure: a tool that
turns a tidy-up into fifty separate decisions is a chore, not a help. But bulk
handling is also how cleanup software does its worst damage.

* **A sweep names a kind, not a list of findings.** `MoveRequest::Confident`
  takes a `Category`, or nothing for everything, and moves only what is
  *suggested*.
* **A batch never includes an application folder.** The interface does not
  let one be selected, and the gate refuses one under `Bidding::User`. Only
  `MoveRequest::Single` — one finding opened and chosen — can move one.
* **The same finding twice is one move; a child inside a selected parent goes
  with the parent** and is reported as included, not moved twice. Its size is
  not counted twice either.
* **A set of copies always leaves one.** Before any copy goes, the one that stays
  is looked at again. If it changed or is gone, nothing in the set moves.
* **Each item still passes the gate individually.** Being part of a batch is
  not an authorisation. If one file changed since the scan it is refused and
  reported, and the rest still go.

Every move is reviewed first (`preview_move`, the same gate run without moving
anything): exact paths, file or whole folder and how much is inside, evidence,
refusals, where it goes and how restore works.

## Quarantine first

Permanent deletion is not the primary workflow and never happens as a side
effect. If something cannot be moved to quarantine it stays where it is;
there is no code path from a failed move to a deletion.

```
found → review → quarantine → (rebuildable only) 7 / 14 / 30 days → removed
                            → (everything else) kept until a person removes it
```

Only items whose impact is *regenerable* or *redownloadable*, moved with no
caution to accept, carry `keep = 0` and may expire. A person's own files,
application data, applications and anything moved past a caution are kept
until someone removes them, so a risky move a person chose never silently
becomes permanent. On upgrade from an alpha every held record is kept except
caches and build output (migration 4).

**Each drive has its own quarantine folder.** Things are held on the drive they came from:
in Scuttle's data directory on the home drive, in a hidden `.scuttle-drawer`
folder near the top of any other (the name is from when quarantine was called the
Drawer, and stays so that nothing held there is lost). So 50 GB of build output
moves by renaming, in a moment, without needing another 50 GB anywhere. Where Scuttle may not write
to a drive it says so and moves nothing, rather than fill the main drive with a
copy. Every item sits in a folder of its own with a manifest that says what it
is and where it belongs, so it can be put back even without Scuttle. No scan
ever looks inside one.

**Moving frees nothing, and the interface says so.** What is held, what could be
freed and what has been given back are three separate figures. Removing permanently
is its own action, with its own preview of exactly what goes and how much space
comes back, and it only ever removes the items that were on that preview. If
part of an item will not go, the record says so and stays until the rest does.

Each held item keeps its original path, its size, a content hash where cheap,
and a frozen snapshot of the evidence it was shown with. If a detector changes
its mind in a later version, the record of what the user was told does not.

Restore never overwrites. If something now occupies the original path, the
restored item goes beside it as `name (restored).ext` and the caller is told.
Before anything moves back, restore re-checks the destination: no link or
junction on the way below the home folder (or the drive's root), nothing
protected, not inside a quarantine folder. It verifies the held copy against the hash
recorded when it went in and refuses — flagging the record — on a mismatch.
Journal paths that could climb out of their folder are refused.

If Scuttle's database is damaged, nothing is deleted. The damaged file is set
aside as `scuttle-damaged-<time>.db`, a new one is started, and everything held
on the built-in drives is listed again from the manifests beside it, marked to
be kept until somebody removes it. Settings and Keep decisions are lost in that
case, and Scuttle says so. What is held on a drive that can be unplugged stays
in its `.scuttle-drawer` folder, with the note that explains it.

To see what quarantine holds or held on a machine, without changing anything:

```
scuttle --drawer-report
```

or, directly: `sqlite3 -readonly <data dir>/scuttle.db "SELECT category,
status, original_path, stored_path FROM quarantine_items"`. The data directory
is `~/Library/Application Support/Scuttle` on macOS and `%LOCALAPPDATA%\Scuttle`
on Windows.

## How files actually move

A finding is a request; a move is a promise about what happens to someone's
files, and it is held to a stricter standard than the scan that suggested it.

**Rename, and copy only a single file, only across volumes, and never to recover
from a refusal.** With quarantine on every drive a cleanup is a rename. Copying
remains for sorting files into a folder on another drive, and for a file whose
drive could not be told in advance. A rename that fails because the system said
no — access denied, in use, no space — would fail a copy just as surely, and is
reported as what it is. A folder is never copied: one that would have to cross
drives is refused with a reason.

**A copy proves what it can.** It is written under a temporary name and published
with a rename that cannot replace anything; the original is removed last, and
only if it is still the object that was copied. Verification establishes that
the destination holds as many bytes as were read from the source handle, that
the source still has the same identity, size and modification time as when the
copy began, and that the copy, re-read in full from the destination, hashes
to exactly what was read from the source — at every size. A stop requested
during verification leaves the original untouched and publishes nothing.
Extended attributes, alternate data streams and ACLs are not carried across.

**Nothing is overwritten, enforced by the kernel.** Every move and every restore
is published with `renameat2(RENAME_NOREPLACE)`, `renamex_np(RENAME_EXCL)` or
`MoveFileEx` without `REPLACE_EXISTING`. Choosing a free name first is not a
guarantee — something can appear between choosing and using it — so a restore
that collides simply tries the next name.

**Acting on what was checked.** On Windows a file is opened, its identity
compared with what was recorded, and then renamed or deleted *through that
handle*, so the check and the action are about one object. Unix has no
rename-by-descriptor: the cache root is held open, children are reached through
it with `O_NOFOLLOW` (so swapping something above the root for a link cannot
redirect anything), and the moved object is checked again afterwards and put
back if it turns out to be the wrong one. A same-name swap in the instant
between check and rename is *narrowed, not closed*. Where a platform cannot
make a guarantee the file is skipped, not moved on trust.

### Shared folders are cleaned file by file

A cache root — the Windows temp directory, a shader cache — belongs to every
program on the machine. The folder is never what moves. At scan time its
eligible files are written to disk as a **reviewed set**: relative path, size,
modification time, creation time where the filesystem has one, and file
identity. A move works through that set, re-checking each file immediately
before it goes, and skips (and counts) any that changed, vanished, are in use
or are not what was recorded. A file that appeared after the scan is not in
the set, whatever timestamps it carries. Scuttle's own database, quarantine and
webview folders are excluded, and in the temp directory files touched in the
last day are left out, because a shared folder is full of files in use right
now.

The reviewed set is what makes the old "changed since the scan" refusal go away for live folders: the folder's own timestamp changes whenever
anything inside it does, so comparing it could never pass. What remains of a
folder after a partial run is marked as needing review, not given an estimated
size, and a retry only ever continues the same set.

### Builds are cleaned piece by piece

What an old compiler left in `target` lies between files the next build still
needs. Such a finding is a list of **pieces**: files, and folders that go as a
whole. The folder they share stays. All pieces are checked together, as one
finding, and each is moved under the same checkpoint as the files above. The
review and the details list them.

Scuttle only takes pieces out of a folder where the build tool treats a missing
one as something to make again. Where that is not established, the finding is the
whole output folder, with what a full rebuild means.

Restoring is a different operation and shares none of that policy: it puts back
exactly the files recorded for the item, whatever their timestamps, and only
ever refuses to overwrite.

### Interrupted moves

Every batch is written to a checkpoint in quarantine *before* it happens and settled
after. On the next start, before anything is allowed to expire, Scuttle compares
what the checkpoint intended with what is on disk. A file that is in quarantine
and gone from its place moved; one still in place did not; one present in both —
a verified copy whose original was not yet removed — is **not** counted as moved,
is kept, and flags the record for a person to look at. A half-written copy is
never presented as held content. Nothing uncertain is deleted, and a record that
needs a look is skipped by the expiry sweep. A move that was interrupted on a
drive that is not connected at the next start is settled at a later start, once
the drive is back.

### Quitting while files move

Quitting while a move, restore or empty is running asks the move to stop at its
next safe point (between files, or between chunks of a copy), shows the window
with a sentence saying so, and exits once the work has settled — within two
minutes at most. A second quit exits at once, and the journal above settles
anything that was in flight at the next start.

### One thing at a time

Moving, restoring, emptying quarantine, removing an item, scanning, refreshing
findings and keeping or ignoring a finding are mutually exclusive, enforced in
the core. Reads (the findings, the quarantine list, the storage overview) are never
blocked, so the interface stays usable while work runs. This is deliberately
coarse: proving that two operations touch unrelated files means
enforcing ownership of every record and path, which is more machinery than the
guarantee is worth yet.

The gate reaches across processes too: the application and the command line take
the same lock on the data directory, so a command that would scan or move files
stops while the application does, and the other way round.

## Profiles

A profile (Recommended, Developer, Deep review, Custom) chooses which findings
are listed. It is applied after every verdict, in `profiles.rs`, and cannot change
one: no profile makes something recommended, selects something that is up for
review, or shortens the path through the gate.

## The command line

`scuttle` in a terminal uses the same `AppState`, the same preview and the same
move worker as the window. There is no second path to the disk.

- Moving files asks for the word `yes` on a terminal. Input that is not a terminal
  is refused, and there is no option that answers for a person.
- It moves only what is *suggested*. It accepts no cautions, so everything that
  has one needs the application.
- It cannot remove anything permanently.

This protects against accidents and against an agent doing what a file told it to.
It is not a boundary against a program that means harm: anything that runs as you
can imitate a terminal, and could delete files without Scuttle. See
[cli.md](cli.md#scripts-and-coding-agents).

## What we accept

Scuttle will miss things. A cache with no rule written for it, a leftover
folder with an unrecognizable name, a duplicate below the size threshold. Those
are the right failures. The alternative — a heuristic broad enough to catch
them — is the heuristic that eventually deletes something that mattered.

## Builds, caches and agent leftovers

Everything a developer tool makes is found by one engine (`src/workshop/`).
[What Scuttle finds](detection.md) lists what it knows; this is what stands
between a folder with the right name and a recommendation.

**A name proves nothing.** A recognizer has to find what only the tool leaves
behind: Cargo's cache marker and lock files, a CMake cache that names this very
folder, a Unity asset database beside a project version. A folder called
`build`, `target`, `bin`, `dist` or `Library` without that is not a finding.

**Any of these stops it:**

- A tracked file inside, in the index or in `HEAD`, so a staged deletion counts.
  Then it is not offered, or only the untracked pieces beside it are.
- Something from the protected table inside: a key, a local database, an agent's
  instructions.
- A file inside that looks like somebody's work: a document, a project file of
  an editor, a scene, a save. Then a person decides.
- A build tool, a development server or a debugger at work in this project, or a
  lock the tool holds while it builds. That is asked per project. A compiler
  busy somewhere else changes nothing, and neither does a shell, an editor or a
  coding agent that merely has the folder open, or a server such an agent talks
  to. An MCP server is known by its name, or by its script being kept with the
  agent while nothing but its working folder ties it to the project. Any other
  `node` or `python` started in the project counts as work on it.
- Not knowing. A build tool the system will not place, or a game engine or Xcode
  that is open without saying which project it has open, could be busy with this
  one, so nothing is recommended then.

**To be recommended** it takes, on top of that: a complete measurement; nothing
in it written for 14, 30 or 60 days; nothing Git would call untracked work; a
process list that could be read; and the means to make it again still in place.
Installed packages also need a quiet project, a lockfile, and public sources
for everything in it, and nothing changed since they were installed. Output that
is finished work (an installer, a packaged game, a published site) or that takes
hours to make again is never recommended.

**Old is not obsolete.** Calling something superseded needs the tool's own
records: another compiler's fingerprint in Cargo's, the install list in
Playwright's. What has only been unused for a while is described as that, with
what it costs to make again.

**Read, never run.** Manifests, lockfiles and Git's index are read with size
limits through handles that refuse links. No build tool, package manager, hook,
script or `git` is started, and no project configuration is executed. Git is read
through gix in an isolated configuration. Folders are measured with one shared
budget (20 million entries, depth 128), and hitting it makes a finding
incomplete, which means it is not recommended.

**Worktrees, branches and repositories are never moved.** An abandoned-looking
worktree is an informational finding with what is uncommitted in it; the action
is Git's and yours. Build output inside one is judged on its own.

**An agent having written a file says nothing about whether it is needed.** Only folders a tool
documents as temporary are offered: logs, its own browser recordings, session
scratch folders. The rest of an agent's home folder is protected as a whole.

## Games

A launcher's own records decide what is installed. If one library cannot be read,
or one manifest makes no sense, what is installed there is *unknown*, and
nothing in it is called a leftover. A missing entry is never enough: the folder
must carry that launcher's mark, have been quiet for 45 days, and belong to no
other library Scuttle knows. With saves, mods, settings or screenshots inside,
the folder stays, and only caches and logs in it are offered.

## Archives that were unpacked

A zip is offered when every file in it is also unpacked beside it, compared by
name, size and checksum. It is always for a person to decide. At the gate the
comparison is made once more against what is on the disk then, contents
included: the archive only goes because everything in it stays.

## Managed dependency caches

Maven repositories, Gradle user homes and recognized npm, pnpm and Yarn stores
are protected from generic quarantine, including parent-folder moves. Configured
custom locations receive the same protection independently of preview opt-in.
This also prevents old whole-cache findings from bypassing the new policy.
Restoration of existing quarantine records retains the base credential, system and
link protections; the new eviction-only restrictions do not prevent putting
previously held cache data back. Holds still pass the complete action gate.
The read-only preview uses the ordinary protection table for credentials and
system data; it makes a narrow metadata/manifest inspection exception for the
managed stores themselves. It never creates actionable findings.

The versioned policy engine makes eligibility a conjunction: downloaded origin,
complete inventory and project coverage, trustworthy last use outside retention,
verified recovery and compatible coordination. A missing signal never means
unused. A Keep decision on either an entry or a file inside it preserves the
entire inventory unit. Keep decisions, project references, local Maven installs, snapshots and
recent use or modification preserve an entry. Comparisons include the retention
boundary and future timestamps. The same facts, policy and evaluation time give
the same decision; filesystem enumeration is sorted. Truncated inventories are
marked partial and never establish absence of references. A disappearing entry
or unknown modification time also marks aggregate totals partial, not just the
individual row.

Current adapters do not establish trustworthy last use, complete dependency
coverage, recovery or coordination. Their output is therefore kept or
insufficient evidence, never permission to move. Maven origin markers are hints,
not proof that a remote repository remains reachable. npm lockfile integrity can
protect a content-addressed blob even when its filename has no package identity.
An artifact's metadata fingerprint describes file identities and modification
state; it is not a content hash and cannot authorize a future eviction.

Reads reject linked paths and cap each manifest at 1 MiB and total manifest
content at 8 MiB. On Unix, manifest ancestors are pinned through no-follow
handles; opened-file identity is checked before and after the bounded read.
Cancellation tokens are registered before worker dispatch, so stopping a queued
preview is retained and cannot cancel a later retry. Reference-index construction
also checks cancellation and the deadline. Inspection stops between calls after
five seconds or 50,000 metadata/listing
steps, with 5,000 children per directory, 1,000 cache rows, 500 projects and depth
limits. Individual filesystem calls can take longer. No cleanup command exists
for preview rows, and no native pruning command is launched.

## Organization

Organizing is separate from cleanup eligibility and quarantine. Only supported,
recognized loose screenshots and installers are inventoried. Keep decisions,
protected paths, managed application/cache areas and links remain excluded.
The native picker registers destinations; reviews contain exact generated paths
and execution accepts a plan ID, not webview-supplied paths.

Execution rechecks source identity, current exclusions, destination ancestors
and the registered ancestor identity. Existing names receive suffixes at review;
new collisions at execution are skipped. The existing no-replace transfer
primitive verifies cross-volume copies before removing originals. Batch rows
are durably journaled before each move and settled afterward. Recovering an
ambiguous move never removes either copy. Undo verifies identity and content and
never overwrites an occupied original path. Organization records do not expire.

The [organization guide](organizing.md) explains bounded discovery, partial
results, cancellation, retries, and cross-volume metadata limitations.
