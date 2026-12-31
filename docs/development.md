# Development

## Prerequisites

- **Rust** 1.97 or newer — [rustup.rs](https://rustup.rs). The locked dependencies
  require this minimum; CI pins the exact toolchain in `.github/workflows/ci.yml`.
- **Node** 22.22.2, 24.15 or 26 and later. ESLint and jsdom ask for these.
- **Git**, for the tests that build repositories
- **macOS**: Xcode Command Line Tools (`xcode-select --install`)
- **Windows**: Microsoft Visual Studio C++ Build Tools, and the WebView2
  runtime (already present on Windows 11 and up-to-date Windows 10)

Users of a released build need none of this — Tauri bundles the runtime and
uses the system webview.

## Day to day

```sh
npm ci

npm run app:dev       # the app, with hot reload on the frontend
npm run dev           # just the Vite server (for /preview.html)

npm test              # frontend tests (vitest)
npm run typecheck     # TypeScript
npm run rust:test     # Rust unit + integration tests
npm run rust:clippy   # Rust lints, warnings denied
npm run rust:fmt      # rustfmt
npm run check         # all app checks, including release-manifest tests
npm run audit:deps    # known advisories in all three lockfiles (cargo install cargo-audit)

npm run app:build     # installable artifact for the current platform
```

Changing Rust restarts the backend automatically. Changing TypeScript or CSS
hot-reloads.

## Verifying a change

Run `npm run check` before preparing a release. It checks version consistency,
types, lint, frontend and release-manifest tests, the production frontend build,
Rust formatting, Clippy and the Rust unit and integration suites.

The frontend store tests simulate completion before the scan-start response,
rapid preference changes, failed saves and overlapping space measurements. The
Rust fixtures cover changed files, hard links, links swapped into scanned paths,
cancelled hashing, partial measurements and scan failures that must release the
operation gate. File-changing tests use temporary trees.

Run the checks on both macOS and Windows through CI. A passing local macOS run
does not verify Windows filesystem or installer behavior. After those checks,
follow the native smoke tests in [releasing.md](releasing.md), including moving
fixture files to quarantine and restoring them, and the update checks in
[updates.md](updates.md). Browser previews cannot establish those guarantees.

Some existing platform smoke tests inspect the live process list and disk
metadata. A restricted development sandbox can block those reads. Run them in
a normal local terminal or CI rather than treating an empty process list as a
successful test.

## The design workbench

With the dev server running, open
[http://localhost:5273/preview.html](http://localhost:5273/preview.html).

It mounts the real interface against fixture data, with a scene picker for
every page and every awkward state: nothing found, a scan that was not complete, a
build in use, a folder with save data in it, a duplicate group. It has a light and
dark switch. Everything in it is invented, and buttons that would touch files do
nothing.

This is how to work on the interface. Waiting for a real scan to produce one odd
finding so you can check its layout is not a good use of an afternoon.

`?focus` hides the picker, and other parameters choose what is shown. The
screenshots in `docs/media/` are taken that way, at the size the window opens at,
in both themes:

```sh
npm run screenshots                  # with `npm run dev` running
npm run screenshots -- overview      # only some
```

It is dev-only: `preview.html` is not an input to the production build, so
`src/dev/` never reaches a shipped bundle.

## The dry run

```
Settings → Scanning → Diagnostics → Dry run
```

Classifies everything and changes nothing. It is sorted the way the findings are
(recommended, for review, protected) with the evidence behind each line, and it
prints full paths because the report was explicitly requested. What a look could
not cover comes first. The dependency cache inspection also shows full paths.

From a terminal, use `scuttle --dry-run`. Both look where Settings says and honor
Keep and ignore decisions, so the report shows what a scan would.
`--developer-debris` looks in projects even if that is switched off. Neither
moves a file or saves a scan. Both include the dependency cache inspection when its
separate setting is enabled. The desktop command runs on a blocking worker while
holding the operation gate, so it cannot freeze the window or overlap a move.

To try it on something other than your own files, point `HOME` at a folder of
your own making: where Scuttle looks, its database and its quarantine all follow from
it. On macOS nothing outside that folder is looked at then: no other drive, no
temporary files, no agent's session folders. Only what is installed and what is
running still comes from the real computer.

`node scripts/demo/fixtures.mjs <folder>` makes such a home, with projects, builds
of two compilers, an agent's worktree, installers and leftovers:

```sh
node scripts/demo/fixtures.mjs /tmp/sam
HOME=/tmp/sam TMPDIR=/tmp/sam/tmp src-tauri/target/debug/scuttle scan
```

The browser workbench uses sample data. Its controls verify presentation;
filesystem operations, operating-system permissions and updater installation
need a native build. See [releasing.md](releasing.md) for the release checks.

It also tells you when the ground truth was missing: an unreadable process
list, or no installed applications discovered. In that state application
leftovers cannot be trusted, and knowing that up front saves debugging the wrong thing.

## Dependency cache inspection

**Settings → Developer → Dependency caches** starts a foreground, read-only
inspection, enabled separately from **Scan projects**. It uses the same project folders, plus known cache locations and
explicitly added custom locations. It never runs in
background checks, executes project scripts or downloads dependencies.

Regression fixtures cover queued cancellation and retry, disappearing entries,
Keep decisions inside version directories, plugin/dependency nesting, shared
lockfile references, pnpm executable blobs and recovery of older quarantine items.
Reference indexes are built once per inspection; matching each cache entry does
not walk every project lockfile again. Metadata classification uses the existing
stat result rather than reopening each entry for its identity.

Current adapters produce kept or insufficient-evidence results only. Do not
turn incomplete coverage or modification dates into unused-dependency evidence.
Supported layouts and remaining limits are described in
[user guide](using-scuttle.md#dependency-cache-inspection) and [safety.md](safety.md).

## Logging

```sh
SCUTTLE_LOG=scuttle_core=debug npm run app:dev
```

Paths are deliberately absent from normal-level logs. See
[privacy.md](privacy.md).

## Testing philosophy

This application moves and deletes files, so tests are written as the failure
they prevent, not as the feature they cover. Compare:

```rust
#[test]
fn sibling_directories_are_not_contained() { … }

#[test]
fn dotdot_cannot_escape_a_protected_ancestor() { … }

#[test]
fn certainty_about_a_risky_thing_is_not_permission() { … }

#[test]
fn restoring_never_overwrites_something_that_arrived_in_the_meantime() { … }
```

Three layers:

- **Unit tests** live beside the code. Path arithmetic, the protected table,
  the evidence arithmetic, each detector and recognizer, the store, quarantine.
  `workshop/ecosystem_tests.rs` has one small project for every tool Scuttle
  knows, and checks each time that without the one proving file nothing is found.
- **Integration tests** (`src-tauri/tests/`) run the whole application over
  fixture filesystems built in a temp directory: a healthy system, an abandoned
  game, old installers, duplicates, dangerous paths, a symlink loop. `agentic.rs`
  is the largest: several weeks of work by several coding agents in one made-up
  home, from the first scan to getting the space back. `damage.rs` breaks the
  database, `decisions.rs` checks that what somebody kept stays kept, and
  `locations.rs` moves folders to other drives and leaves links behind.
- **Command line tests** (`src-tauri/src/cli/tests.rs`) type commands into a made-up
  home and read what comes back, including every way of not saying yes.
- **Frontend tests** cover the pages, keyboard shortcuts, formatting, wording and
  color. The wording tests check
  that the outcome copy contains no exclamation marks, no shouting and no
  manufactured urgency. The palette tests read `tokens.css` itself and assert
  every text color clears WCAG AA against its surface in both themes.

File-changing tests use temporary fixture trees, never real user files.
If you need a new tree, extend `src-tauri/tests/fixtures.rs`,
`tests/support/developer_home.rs` or the dependency cache fixture harness. The
platform smoke tests make the narrow read-only host checks described above.

### Real drives

Moving things on another drive depends on the filesystem there, so it is tested
on real ones:

```sh
scripts/test-volumes.sh
```

It needs macOS. It makes small disk images (APFS, HFS+ and exFAT), mounts them
under a temporary folder, runs `tests/volumes.rs` on each, and removes them. That
test is ignored in the ordinary suite; CI runs the script on its Mac.

### How fast a scan is

```sh
cargo run --release --example scan_bench --manifest-path src-tauri/Cargo.toml -- 300000
```

Builds a home with about that many files in a temporary folder and times the
first scan, another one, a background check, stopping, a preview, moving and
restoring, with processor time and memory. Give a folder as second argument to
keep the files for another run; two million of them take a few minutes to make.
The latest numbers are in [architecture.md](architecture.md#performance).

## Testing platform assumptions

Some behaviour can only be verified on the platform it targets, so those tests
are `#[cfg(target_os = ...)]` and run in CI on both. Assumptions worth
re-checking when you change the platform layer:

| Assumption | macOS | Windows |
| --- | --- | --- |
| Filesystem is case-insensitive | Yes (APFS default) | Yes |
| Paths pass through symlinks above home | `/var`, `/tmp` | `C:\Users\Public\…` junctions |
| Installed apps are discoverable | `.app` bundles + `Info.plist` | Uninstall registry, **both** the 64- and 32-bit views |
| App data lives in | `~/Library/…` | `%LOCALAPPDATA%`, `%APPDATA%`, `LocalLow` |
| Screenshots land in | Desktop by default; `defaults read com.apple.screencapture location` | `Pictures\Screenshots`, `Videos\Captures` |
| Installer formats | `.dmg`, `.pkg`, `.mpkg` | `.exe`, `.msi`, `.msix`, `.appx` |
| Reveal in file manager | `open -R` | `explorer /select,` (exits non-zero on success) |

The Windows registry detail is not a footnote: an application registered only
in the `WOW6432Node` view would look uninstalled, and Scuttle would call its
data a leftover. Both views are read.

## Project layout

```
src/                     React
  app/                   shell, state
  features/              one directory per experience
  components/            buttons, menus, sheets, tables
  visuals/               the mark, icons, category metadata
  lib/                   IPC, types, formatting
  styles/                tokens, base
  dev/                   the design workbench (dev-only)

src-tauri/src/           Rust
  commands/              IPC surface, app state, moves, dry run
  cli/                   the command line; bin/scuttle-cli.rs is its Windows shell
  scanning/              traversal, measuring folders, orchestration
  detectors/             one file per detector
  workshop/              recognizers: builds, tool caches, agents, games; projects
  dependency_cache/      bounded Maven/Gradle/Node inventory and retention policy
  evidence/              observations → verdicts
  safety/                paths, protected table, action gate
  results.rs             findings → groups, levels and totals
  profiles.rs            which findings a profile lists
  accounting.rs          every byte counted once
  kept.rs                what somebody decided to keep
  quarantine/            move, restore, remove, on each drive
  organization/          gathering files into folders, with undo
  storage/               SQLite behind a repository, cleanup sessions
  platform/              macOS, Windows, and the fixture platform
  space/                 the storage explanation
  background/            the optional scheduler: when to look, what to say
  updater/               checking, verifying and installing updates
  tray.rs                the menu bar / system tray icon and its menu
  window.rs              show, hide, quit

src-tauri/tests/         end-to-end, over fixture filesystems
src-tauri/examples/      the scan benchmark
```

Background mode has one rule worth knowing before touching it: all the
judgement about *when* to look lives in `background::schedule::decide`, a pure
function of the clock, the persisted state and what the machine reports. The
thread does nothing but call it and act on the answer. Anything that needs
testing against time belongs in there, not in the thread.

## Icons

Every icon and logo is generated from the shapes in `scripts/brand.mjs`, and
committed:

```sh
npm run brand
```

It needs nothing beyond Node, and the build never runs it: the files in the
repository are what ships. [`brand/README.md`](../brand/README.md) says which is
which.

## Words

The interface says what happens to a file in the words a system would use: scan,
move to quarantine, restore, remove permanently. No metaphors, no urgency, no
exclamation marks. Stored names are older than the interface; see
[Names that stay](architecture.md#names-that-stay).
