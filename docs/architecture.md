# Architecture

## The shape of it

```
┌─ React / TypeScript ─────────────────────────────────┐
│  presentation, interaction, motion, accessibility    │
│  addresses everything by id, never by path           │
└──────────────────────┬───────────────────────────────┘
                       │  Tauri IPC
                       │  coarse commands + event streams
┌──────────────────────▼───────────────────────────────┐
│  Rust core                                           │
│                                                      │
│  commands/   the IPC surface and app state           │
│  cli/        the same operations, at a terminal      │
│  scanning/   traversal, measuring, the safety net    │
│  detectors/  one question each, evidence only        │
│  workshop/   projects, builds, tool caches, games    │
│  evidence/   observations → confidence, risk, action │
│  safety/     path arithmetic, protected paths, gate  │
│  results.rs  findings → groups, levels and totals    │
│  profiles.rs which findings somebody wants listed    │
│  accounting.rs every byte counted once               │
│  kept.rs     what somebody decided to keep           │
│  quarantine/ move, restore, remove, per drive        │
│  dependency_cache/ inventory, references and policy  │
│  organization/ inventory, reviewed moves, undo       │
│  storage/    SQLite behind a repository boundary     │
│  platform/   OS discovery and the fixture platform   │
│  space/      the storage explanation                 │
└──────────────────────────────────────────────────────┘
```

## Why this stack

**Tauri 2** rather than Electron: Scuttle is a filesystem utility that should
be small and start instantly. Bundling a browser to walk directories is the
wrong trade, and the security-sensitive half of this app wants to be in Rust
regardless.

**Rust owns everything trust-sensitive.** Traversal, detection, evidence,
confidence, risk, path safety, quarantine, restore, deletion, hashing,
installed-app discovery. The webview cannot perform a filesystem operation, and
there is no command that accepts a path and acts on it. Not even a scan does: it
looks where Settings says. (`scuttle scan --path`, at a terminal, names a folder
to look in; what it finds is printed and cannot be acted on.)

**React owns presentation only.** No cleanup logic lives in TypeScript. The
frontend does not decide what a file is, how confident to be, whether something
may be removed, or what a selection adds up to — it renders decisions the core
already made and sends requests back by id.

## Three properties everything else follows from

### 1. Detectors produce evidence, not verdicts

A detector emits a `Finding`. Look at what a `Finding` deliberately *cannot*
contain: a confidence level, a risk level, or a recommended action. Those are
computed centrally in `evidence::weigh` from the same evidence list the user
can read. A detector author cannot mark their own work as high confidence, and
a buggy detector cannot promote itself.

### 2. Everything passes through the safety net

`GuardedSink` sits between every detector and the outside world. Before a
finding exists it is checked against the protected-path table, the
too-shallow rule, what the user chose to keep or ignore, and the sensitive-area
rules. There
is a test that takes a detector deliberately trying to surface an SSH private
key and proves the net drops it.

### 3. A finding is a request, not an authorization

Between a scan and an action the world moves. `safety::authorize` re-derives
every decision against the live filesystem, for each thing right before it
moves: the path is re-normalised, re-checked against the protected table,
re-checked for containment within the scanned roots, re-checked for symlinks
below those roots, and compared against the state captured at scan time, for a
folder with everything in it. What a recognizer found is recognized again from
nothing; what a detector said about installed applications is asked again. Any
material change is a refusal, not a warning.

## Scanning

```
prepare   read installed apps, game libraries and running processes once
   │
walk      one streaming pass over the folders for loose files; every entry
   │      offered to every stream detector, none of which walks the tree itself
   │
probe     targeted lookups: known caches, launchers, tool folders, and the
   │      workshop (below), which looks for projects
   │
finish    deferred expensive work: hashing, perceptual grouping
   │
guard     every candidate re-checked before it is allowed to exist
   │
arrange   grouped by what things belong to; every byte counted once
```

The single shared traversal is the main performance decision. Nine detectors
each walking the disk would be nine times the I/O for the same answers.
Detectors that genuinely need to look somewhere specific use `probe` instead.
Roots that lie inside one another are looked at once.

Which folders those are is decided in one place, `scanning/roots.rs`, for
scans, background checks and dry runs alike. It settles links people left when
they moved a folder, applies the rules for a scanned folder, and turns whatever
cannot be looked at into a sentence for the results instead of an error.

The walker never follows links, which makes traversal loops structurally
impossible and means a link cannot carry the scan outside the roots the user
chose. macOS bundles and a small set of leaf directories (`node_modules`,
`.git`) are reported as single objects rather than opened — except when the
walker is pointed directly at one, so their size can still be measured.

### The workshop

Everything that understands a developer tool or a game launcher is one engine:

```
discover    names only, in parallel: where are projects, repositories, worktrees
   │
recognize   one module per ecosystem turns a folder into units: "this is what
   │        Cargo built in debug, here is how I know, here is what it costs"
   │
check       the same questions for every unit: how big, how old, tracked,
            ignored, in use, protected inside, somebody's work inside
```

A recognizer (`cargo.rs`, `web.rs`, `jvm.rs`, `engines.rs`, …) only says what
something is. Whether that is worth recommending is decided in one place for all
of them, so a new ecosystem cannot be laxer than the others. Units of one place
are either nested or apart, never overlapping, which is what lets the interface
offer both "the debug build" and "the part of it another compiler made".

The gate runs the same recognizer and the same check again before anything
moves. There is no second, simpler version of the rules to drift apart from the
first.

### Projects

While the workshop measures what tools made, `workshop/projects.rs` keeps the sums
by project: its own files, what was generated, what was installed, when somebody
last worked on it, which tools it uses, and whether it is a worktree and whose. It
costs one more pass over the files nothing else measured. A project inside another
is counted as itself, so no byte is in two of them.

What is running in a project is asked when a page shows it, not stored: an answer
from the last scan would be wrong by now.

### Measuring

A folder is measured once per scan, by up to eight threads that share the work
folder by folder, and every question about it is answered from that one pass:
size on disk, newest change, protected names, files that look like work, and a
digest of names, sizes and times that the gate compares later. Nothing is
hashed for this.

`scanning/measure.rs` keeps three numbers apart: what files say their size is,
what they take up, and what removing them would give back. Hard links and, on
macOS, copy-on-write clones are counted once, and only where the folder holds
all of them. See [What a size means](detection.md#what-a-size-means).

There is deliberately **no memory of earlier measurements**. The tempting
shortcut is to skip a folder whose own timestamp has not changed, but rewriting
a file in place does not change it. A build tool that is busy doing exactly that
would look idle, and idle is what makes a build recommended. Measuring again
costs seconds. What Scuttle does remember between scans is what it found, what
it already told you about, and what you decided.

### When a look is not complete

Permission errors, files that vanish mid-walk and unreadable directories are
**hiccups**: counted, reported as totals, and stepped over. None of them abort
a scan. They're also counted rather than logged, because a log of every
unreadable path is a map of someone's home directory.

What a person should know about is said in words (`ScanSummary::incomplete`): a
drive that is away, a launcher whose records make no sense, a folder too large
to finish. The interface shows it above the results, and a dry run
prints it. A finding that could not be measured completely says "at least" and is
never recommended.

## Dependency cache inspection

Dependency cache inspection is separate from the ordinary detector pipeline. It
has its own bounded metadata/manifest reader and deterministic policy engine;
its rows are inspection data, never cleanup candidates. Managed stores are
pruned from ordinary scans and protected at the move gate even when preview is
off. Existing restores from quarantine keep their original credential/link protection
rules, without the restrictions on evicting managed stores.

Desktop and terminal dry runs share the configured inspection entry point.
The desktop preview registers its operation gate, immutable preferences and
per-run cancellation token before dispatching a blocking worker. A Stop request
while the task is queued survives until execution; a dropped or panicking task
releases its registration and gate. The desktop dry run also runs off the main
thread and holds the operation gate.

Project coordinates and npm integrity hashes are indexed once with cancellation
and deadline checks. Per-row matching uses those indexes instead of rescanning
all lockfile entries. Filesystem enumeration remains sorted; disappearing or
unmeasurable entries propagate partial status to row, repository and report.
Sizes describe recognized logical bytes and never promise reclaimable space.

## Communication

One `rummage` command (a scan had that name first, and the commands and events
keep it) starts a scan and returns immediately. Results arrive as
events (`scuttle://phase`, `progress`, `found`, `done`), each tagged with the
scan id so a superseded scan's events are discarded. Progress is sent a few times
a second at most, and carries counts, the place being looked at and what has been
found so far. React never calls into Rust per file.

Operations are `start_move(request)`, `restore(id)`, `keep(ids)`,
`ignore(id, scope)` — ids throughout. There is one way to move something: a
single finding, a selection, a set of copies and "everything recommended" are
variants of the same request, reviewed by the same preview and run by the same
worker.

`start_move` does almost nothing itself: it claims the operation gate, records a
job, starts a worker thread and returns. Progress arrives on `scuttle://move`.
Every snapshot carries a **job id** and a **revision** that only rise, so a late,
repeated or reordered event cannot overwrite newer state, and `move_status`
lets a listener that missed events catch up. Updates are counts, not lists, and
are sent at most every 100 ms. A synchronous Tauri command runs on the main
thread, which is the thread that draws the window, so anything that touches the
disk for long is a worker or a blocking-pool task, never a plain command.

## Storage

SQLite via `rusqlite`, behind the `Store` repository. Every SQL statement for
cleanup is in `storage/`.

Scuttle stores scans, findings, evidence, projects, what was kept or excluded,
quarantine records and folders, cleanup sessions and history, and settings. It does **not**
build an index of the filesystem. Old scans are pruned on launch; this is not an
archive.

Migrations exist from the first release, applied by `PRAGMA user_version`
inside a transaction. Shipped migrations are never edited. Migration 7 adds what
a finding belongs to and which pieces it stands for, Keep decisions on single
findings, and the list of quarantine folders. Migration 8 adds the projects of a
scan and cleanup sessions: one row for each request, with its profile, what was
passed over and why. Older findings, settings, history and quarantine records are
read as they are; history from before there were sessions is grouped by time.

A database that turns out to be damaged is set aside, never deleted, and a new
one is begun; see [safety.md](safety.md#quarantine-first).

Two details worth knowing:

- **Evidence gets its own table.** It is the part a person reads when deciding
  whether to trust a finding, so it should be queryable rather than buried in
  a JSON blob.
- **Unreadable enum values fail closed.** A risk level the code doesn't
  recognize parses as `Protected`, and an unrecognized action parses as
  `InspectOnly`. Corruption or a downgrade must never read as "safe to
  delete".

### Names that stay

The interface has been renamed; what is stored has not. `rummage`, `drawer`,
`ghosts`, `oddments`, `developer_debris`, `burrow` and `.scuttle-drawer` still
appear in the database, in manifests, in settings, in events and in some file
names. Changing them would make an older record unreadable, or strand something in
quarantine, for no gain to anybody using Scuttle. `Category::title()` and the
interface are where a stored name becomes a word on screen.

## Quarantine

Findings move into a holding area **on the drive they are on**, one directory per
item, with a JSON manifest beside them so the folder is legible even without the
database. Moving is a rename that cannot replace anything, so the move itself
takes no time and no extra space, whatever the size.

A record has one of three modes:

| Mode | What moves | Used for |
| --- | --- | --- |
| `whole` | The file or folder itself | Most things |
| `parts` | Named pieces of a folder that stays | What an old compiler left in `target` |
| `contents` | Reviewed files of a folder that stays | Temporary and cache folders other programs share |

A record is written as *moving* before anything moves and settled afterwards,
with a checkpoint per piece in between, so an interrupted move can be understood
on the next start instead of guessed at. Removing permanently works the same way in
the other direction: what is half gone says so and never looks whole again. See
[safety.md](safety.md#how-files-actually-move).

Restore never overwrites: if something now occupies the original path, the item
is placed beside it under a new name and the caller is told where it went.

What moves changes what is true about its surroundings, so the findings are
brought up to date after every move and every restore (`commands/upkeep.rs`):

- A finding whose files went is **set aside** with the record that holds them,
  not deleted, and so is anything that lay inside it. Once all of a record is
  back under its own name, its findings are listed again.
- What overlaps with something that moved, or was recognized from the same
  evidence, is looked at again by the recognizer that found it. A debug build
  that lost its old caches is listed with the size it has now.
- What was kept or ignored in the meantime does not come back.

A quarantine folder lies inside a directory Scuttle scans, so all of them are in the
protected table — otherwise Scuttle would find its own held items and offer to
move them again. There's a test for that.

## The command line

`cli/` parses arguments, calls the same functions the IPC commands call, and
prints. It holds no rule of its own. The parser accepts what is documented and
nothing else, and `scuttle` with no arguments is the application.

macOS runs the application's own binary. On Windows that one belongs to the
graphical subsystem and has no console to write to, so `scuttle-cli.exe`, the same
code behind the `console` feature, is built and installed beside it.

A lock file in the data directory (`commands/lock.rs`) extends the operation gate
to other processes. See [cli.md](cli.md) for the interface it promises.

## Platform layer

`PlatformService` is the whole interface: installed applications, application
data roots, screenshot locations, cache rules, game libraries, running
processes, other drives, reveal, quarantine root, installer extensions.
Detectors ask it questions; they never ask which OS they're on.

There are two related but distinct questions the platform answers about a
directory, and conflating them causes bad findings:

* `application_data_roots` — places where each *immediate child* belongs to one
  application. These are candidates for application leftovers.
* `application_managed_roots` — places an application maintains top to bottom.
  A superset: `~/Library/Developer` is Xcode's entirely, so its children are
  not candidates for leftovers, but nothing inside it is a duplicate the user can act
  on either.

`platform::testing::FixedPlatform` is public API, not a test helper hidden
behind `cfg(test)`. Writing a detector means writing tests for it, and those
must not depend on what happens to be installed on the machine running them.

## Performance

Scanning is I/O-bound and the interface has to stay responsive while it
happens. Two things make that work: the scan runs on worker threads and
streams results as events, and it is cancellable at every checkpoint.

`cargo run --release --example scan_bench` measures it on a synthetic home:
projects, tool caches, games and what coding agents leave, with 19 build folders
filled up to the number of files asked for. On an Apple silicon Mac with 10 cores
and 16 GB, with the files in the system's cache:

| | 330 thousand files | 2.2 million files |
| --- | --- | --- |
| First scan | 0.8 s | 10.5 s |
| Scanning again | 1.2 s | 10.0 s |
| Background check, one thread | 4.1 s | 33 s |
| Longest wait after pressing Stop | 0.02 s | 0.03 s |
| Preview of everything recommended | 0.2 s | 6.4 s |
| Moving it to quarantine | 0.3 s | 9.3 s |
| Restoring it all | 0.2 s | 6.9 s |
| Peak memory | 25 MB | 29 MB |

A scan keeps five to six cores busy while it runs. Moving takes time only because
everything is checked once more right before it goes, and both moving and
restoring look again at what is listed around it. The renames themselves are instant,
and holding the result took about 1 MB of notes. With nothing cached, a scan is
as slow as the disk; that has not been measured.

What that rests on:

1. **One measurement per folder.** Everything a detector or the gate wants to
   know about a build folder comes from a single pass over it, shared by all of
   them. The largest folders are exactly the ones several detectors care about.
2. **Work is split by folder, not by root.** Threads take the next unread
   folder from a shared queue, so one enormous `target` does not leave the
   others waiting.
3. **The protected-path table is compiled once.** Rules are folded at
   construction and grouped by how they match, and a path is folded once per
   query. It is consulted for every entry.
4. **Each file is classified once**, and derived strings such as the lowercased
   name are produced by the walker and carried on the entry.
5. **Hashing is staged and parallel.** Duplicates are grouped by size, then by a
   head-and-tail probe, and only what is left is hashed in full. Files an
   application maintains for itself are never hashed.

Memory stays flat because nothing keeps a list of files. Folder totals are
folded into their parents as threads finish, large files are streamed, image
decoding is capped, and a measured folder has an entry budget and admits when it
was cut short.

## Background mode

Off by default. With `background_mode` off, none of this runs and closing the
window quits, exactly as before.

### Three settings, nested

`background_mode` → `background_checks` → `background_notify`. Each needs the
one before it, and `save_settings` enforces that server-side rather than
trusting the interface: a check cannot happen if closing the window quits, and
there is nothing to notify about if no checks happen. `launch_at_login` sits
apart — staying in the menu bar is not permission to start with the machine.

### Window lifecycle

The window is **hidden, never closed**. That is the load-bearing decision:
because the window still exists, `RunEvent::ExitRequested` never fires from a
close, so Scuttle never has to call `prevent_exit` — and therefore ⌘Q, the
tray's own Quit, logging out and shutting down all simply work. Nothing in the
codebase prevents an exit.

Hiding is conditional on `background_mode && tray_alive`. If the tray icon
failed to build, closing quits as usual: a hidden window with no icon to
return from would be a trap, and Settings says so rather than leaving the
toggle looking like a promise.

On macOS the activation policy follows the window — `Accessory` while hidden,
`Regular` set *before* `show()` so the window comes to the front rather than
appearing behind everything.

`tauri-plugin-single-instance` keeps it to one process per user. Two would
share one database and one quarantine while each believed its own operation gate
was the only one.

### The scheduler

One thread, asleep on a `Condvar` with a five-minute timeout. Pausing,
switching the setting off, and quitting all wake it immediately rather than
waiting out the interval. A tick that decides to do nothing costs a handful of
integer comparisons.

All the judgement is in `background::schedule::decide`, a pure function of the
clock, the persisted state and what the machine reports — which is what makes
the policy testable against a clock moved by hand. The gates run cheapest
first, so the expensive signals (a subprocess on macOS) are consulted only
once everything free has agreed: in practice a handful of times a day rather
than twelve times an hour.

Scheduling state lives in the `settings` table under `background`, so
restarting does not earn a fresh check. A gap between ticks larger than
`SLEEP_GAP` means the machine slept; the answer is to settle for fifteen
minutes, not to catch up. There is no queue of missed checks.

### What a check is allowed to do

It goes through the ordinary `start_scan` path, so it takes the same operation
gate, obeys the same ignore lists, and every candidate passes the same safety
guard. Two differences:

- **It opens nobody's own files.** `detectors::glance_set` is `default_set`
  minus `duplicates` (BLAKE3), `screenshots` (image decode) and `archives`
  (checksums). Projects are recognized as in a full scan, on one thread, from the
  small files that say what they are: manifests, lockfiles, Git's index. That is
  what makes it cheap enough to run unattended, and it is also what makes it
  incomplete.
- **It is bounded in time.** A watchdog sets the same flag the Stop button
  does after ten minutes, so it unwinds through the ordinary cancellation path
  and its partial results are saved *and labelled*.

Because the results are partial, `scan_runs.kind` records `full` or `glance`,
and the interface says which it is showing. Without that, no
duplicates after a check reads as "you have none" when nothing opened a file to
find out.

### Yielding

A background check yields to a person, and never the reverse. The rule lives
in one place — `begin_operation_as(op, Priority)` and `start_scan_as` — rather
than at each of the eight call sites, so no command can forget it. A user
action finding the gate held by a check cancels it and waits up to 1.5 s; a check
tests its cancel flag between folders, so that is tens of milliseconds in
practice. If the wait runs out, the ordinary "Scuttle is busy" refusal is what
appears, unchanged.

Lock ordering is `running` → `gate`, consistently. The yielding half of
`begin_operation_as` inspects the running scan, so `start_scan_as` — which
already holds that lock — goes to `claim_gate` directly.

### Retention

Expiry used to run once per launch, and the interface said so. An application
that stays in the menu bar starts far less often, so the same promise would
quietly have become "after N days, eventually". The scheduler therefore sweeps
on its tick as well, under `Operation::Sweep`.

This preserves the existing contract rather than changing it: an item still
expires after exactly the days it was given, and only items the user moved to
quarantine under a stated date are ever removed. With background mode off,
behaviour is byte-for-byte what it was.

Startup work is claimed once per process (`AppState::claim_startup`), so
showing a hidden window is never mistaken for a launch that re-runs cleanup.

### Cost when hidden

Measured on an Apple Silicon Mac, macOS 27.0 (Darwin 27.0.0), 10 cores, on
battery, **debug build** — a release build will differ. One window, seven items in
quarantine, background mode and background checks both on. Sampled with
`ps` every ten seconds.

| | Hidden (60 samples, 10 min) | Visible (42 samples, 7 min) |
|---|---|---|
| Resident set | 114.8 MB, flat to ±0.1 MB | 116.2 MB at launch, settling to 86.3 MB |
| CPU, idle | 0.00% on every sample | 32.7% peak during startup, 0.0% once settled |

Two honest caveats. The two runs are separate processes with different
histories, so the resident-set figures are not a controlled comparison and
the difference between them should not be read as hiding costing *more*. And
the display slept during part of the visible run, so its idle CPU figure
understates a window somebody is actually using.

What the numbers do support: **an idle Scuttle costs no measurable CPU in
either state, and hiding the window does not give the memory back.** The
webview stays resident; the saving is in frames not composited, not in pages
returned. Scuttle does not market this as "zero impact".

The scheduler itself is one thread asleep on a condition variable, waking
twelve times an hour to compare a few integers. Over twenty minutes of ticks
on this machine it ran zero checks — correctly, since the machine was on
battery — which is the behaviour the conservative gates exist to produce.

What was actually changed for this: scheduling and scan coordination are in
Rust, outside the render loop entirely; the frontend adds no polling (the
background status arrives as an event, with a catch-up on `visibilitychange`,
the same arrangement moves already used); and `:root[data-window="hidden"]`
pauses the looping decorative animations with `animation-play-state` so they
resume where they stopped rather than snapping back.

No architecture rewrite was undertaken to eliminate the webview, and none is
proposed on this evidence.

## Updating

The full account, with setup and testing, is [`updates.md`](updates.md). What
matters architecturally:

- **The plugin stays behind a trait.** `updater::Backend` is the whole of what
  Scuttle asks of `tauri-plugin-updater` (check, download-and-verify, install,
  discard); `TauriBackend` is the only implementation that touches it. Everything
  that decides anything — the state machine, the channel policy, the install
  gate — is Tauri-free and tested against a mock backend and the real gate.
- **Installing is a claim on the operation gate**, not a flag. `begin_install`
  takes the same gate as a move, so the check for "is anything changing files?"
  and the commitment to install are one step under one mutex; an operation and an
  install can never both hold it. A background check is displaced exactly as it
  is for any other user action; everything else makes the install wait. Lock
  ordering is unchanged: `running` → `gate`.
- **Order matters, because Windows may end the process inside `install()`.**
  Claim the gate, stop the scheduler, checkpoint the database, publish the last
  snapshot, and only then replace the application. A failed install hands
  everything back (`InstallLease::abandon`).
- **The webview has no updater permission.** It calls five commands and receives
  a whole `Snapshot` from each and on `scuttle://update`, the same "snapshot plus
  re-query on show" pattern as background status, so it holds no update state to
  disagree with Rust.
- **Timers.** One async task: a first check about 15 s after launch, then daily.
  It is independent of the background-mode scheduler, which only exists when the
  tray is enabled.

## Frontend state

Two React contexts over `useState` (`app/store.tsx`), without a state library. The
Rust core is the source of truth for filesystem state, scans, findings,
quarantine and safety. What the frontend holds is which page is open, what is
selected, and a cache of the last answer from each command.

The second context is the running scan alone. It changes several times a second,
and being apart, only what shows progress is drawn again; a long list beside it is
not. Long lists are drawn eighty rows at a time as they are scrolled, so a few thousand
findings do not cost more than the part somebody looks at.

One selection is shared by Developer and Cleanup, as ids. What it adds up to is
asked from the core, which knows what lies inside what.

The page, the sort order, the profile and similar choices are remembered in the
webview's own storage; the size and place of the window by the core
(`window.rs`). Losing either costs nothing.

## Why Apache 2.0

Both Apache 2.0 and MIT would be reasonable. Apache 2.0 because:

- It grants patent rights explicitly. MIT is silent on patents, and this is a
  filesystem tool with heuristics that organizations may want to contribute to
  and adopt.
- Its contribution terms (§5) mean contributions arrive under the same licence
  without a separate CLA.
- It requires modifications to be marked, which for software that deletes
  files is worth having: a fork that loosens the safety rules should be
  identifiable as a fork.

The dependencies are MIT/Apache-2.0 dual-licensed, so there is no conflict.

## Organization

`organization/` owns a separate shallow inventory, registered destinations,
review plans and durable batch journals. User-started scans inspect only loose
files in the platform Desktop, Downloads and Documents directories; explicit
scan roots constrain that probe. It shares screenshot naming and conservative
installer identification with detectors but never emits cleanup findings.

Rust commands accept opportunity, destination, plan and batch IDs. Native folder
selection registers a validated destination; the frontend cannot submit paths
to execution. Plans are bounded and kept in memory, invalidated by new scan
inventories. Jobs share the global operation gate and safe transfer primitives,
run on workers, and expose revisioned status snapshots for polling. Quitting
cancels organization at safe checkpoints. Stale cleanup findings containing
moved files are invalidated; a new scan rebuilds their evidence.

SQLite migration 6 adds organization documents, independent of scan pruning and
quarantine expiry. Per-file checkpoints use FULL synchronous writes before movement.
Startup reconciles in-flight records; ambiguous outcomes require inspection and
never trigger deletion during recovery. Same-volume recovery requires both
identity and content to match. An interrupted cross-volume move whose destination
identity was not checkpointed remains flagged for inspection. See
[organizing.md](organizing.md) for the user flow and transfer limits.
