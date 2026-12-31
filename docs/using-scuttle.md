# Using Scuttle

[Download and install](installing.md) · [What Scuttle looks for](detection.md) · [Organizing files](organizing.md) · [Back to Scuttle](../README.md)

## A cleanup, start to finish

1. Press **Rummage**. Scuttle looks through your projects, the folders software
   leaves things in, and your game libraries. Nothing moves.
2. Read the top of the page: how much could be freed, and how much of that
   Scuttle recommends.
3. Press **Clean up what's recommended…**, or tick what you want gone.
4. Check the review. It lists the exact path of everything that would move, what
   each thing costs you later, and where it goes. Confirm.
5. Everything is now in the Drawer and can be put back with one click. When you
   are sure, **remove it for good** there. That is what gives the space back.

You never have to open a folder to do any of this.

## Reading the findings

Findings are grouped by what they belong to: a project, a game, an application,
a tool. The biggest come first.

```
silakbo                                                   47.7 GB
Rust and Bevy project · being worked on, last today

  Debug build                                              41.2 GB
  Review       Part of current work: last written today.

    Debug output from another Rust version                 11.2 GB
    Recommended  Out of date: another Rust version made these,
                 and it last built something here 40 days ago.

    Old incremental debug caches                            4.80 GB
    Recommended  Nothing in it has been written for 22 days.

  Release build files                                       6.30 GB
  Recommended  Nothing in it has been written for 60 days.
```

The project is active and its current build is left for you to judge, but the
11 GB another compiler left inside it are not. An indented line is part of the
one above it, and its size is never counted twice.

Three words say what Scuttle thinks:

- **Recommended.** Strong evidence that it was left behind, or that it is made
  again when it is needed. Only these can be cleaned up in one go.
- **Review.** Possibly unnecessary. Worth a look first, and never selected for
  you. Things that are only large, old or unfamiliar are listed here too, but not
  counted in what could be freed: nothing says they are unnecessary.
- **Protected.** So you know it is there. Scuttle will not move it.

Open any line for the whole story: every reason for and against, what happens
if it goes, the exact pieces that would move, and technical details. When
Scuttle isn't sure, it says so:

```
Scuttle has no idea what this is.

You decide.
```

You can search, sort (most space, surest, longest unused, name, kind, drive) and
show one kind at a time. A line at the top says when the look was **not
complete**, because a drive was away or a folder could not be read.

### Three ways to say "leave it"

- **Keep** hides one finding. It comes back only when there is a new reason to
  ask: its project is gone, a newer copy took its place, or it has doubled and
  grown by more than a gigabyte. Time going by is not a reason.
- **Ignore this project** (or app, or game) leaves everything in it alone, in
  every scan and in every later cleanup.
- Ignoring a **kind** stops Scuttle from mentioning, say, screenshots.

All of them are listed under Settings → **Kept and ignored**, where you can take
any of them back.

## Where Scuttle looks

Besides projects, a rummage goes through Downloads, the Desktop and the other
folders listed in Settings → **Where Scuttle looks**. Untick what you want left
out, or **add another folder**, on any drive.

If you moved one of these to a bigger drive and left a link behind, Scuttle looks
at the place it leads to. When a folder can't be looked at, because its drive
isn't connected or because it leads to something protected, the rest is looked at
all the same and the findings say what is missing.

## Your projects

Scuttle finds projects by itself: in folders such as Code, Projects or
Workspace, and in any other folder in your home, in Documents or at the top of
another built-in drive that holds a project. In Settings → **Your projects** you
can switch this off, or name the folders yourself, on any drive. Drives you plug
in are only looked at when you add a folder on them.

It knows the build output of Rust, Bevy, Tauri, Gradle, Maven, Android,
JavaScript and TypeScript frameworks, Python, .NET, CMake, Meson, Visual Studio,
Swift, Xcode, Unity, Unreal and Godot, and what coding agents leave around.
[What Scuttle looks for](detection.md) has the whole list, with the evidence it
wants in each case and what it never touches.

What to expect:

- A build is recommended once nothing has written to it for **14 days** (or 30,
  or 60: your choice). That goes for a build, not for the project. An old
  release build in a project you worked on this morning counts as old.
- Installed packages (`node_modules`, virtual environments, Pods) are
  recommended only when the project itself has been quiet for a month and a
  lockfile says what to install again.
- A build that is running is not touched, and neither is a development server's
  output. A compiler busy in another project does not get in the way, and
  neither do coding agents, their MCP servers and your editor. You can leave
  them open.
- Every line says what it costs: another compile, a download, or nothing.
- Git worktrees are pointed out when they look abandoned, with what is
  uncommitted in them. Scuttle never removes one. It can clean the build output
  inside, separately.
- Anything Git tracks, source code, notes, agent instructions, memories, chats
  and settings stay where they are.

## Package caches

Downloads that npm, Yarn, pip, NuGet, Cargo, Gradle, Go, CocoaPods, Playwright
and Puppeteer keep for next time show up under **Development caches** when they
are large. Where the tool itself says a cache may be deleted, Scuttle can move
it; the price is downloading again. Stores that projects depend on directly, or
that must not be changed from outside, are only pointed out, together with the
tool's own command for them: pnpm, uv, Maven's local repository and NuGet's
installed packages.

### Dependency cache preview

Settings → **Dependency caches** adds an opt-in, read-only inventory for Maven,
Gradle, npm, pnpm and Yarn. Choose **Inspect dependency caches** to see recognized
entries, versions where their identity is known, sizes, project references and
why each entry is preserved. The same inspection is part of a dry run while the
setting is on. It does not run during background checks.

**The inventory never removes an entry.** An old modification date does not
prove that a dependency is unused, and neither does the absence of a reference
in the projects Scuttle can see. The retention choices are 90, 180 and 365 days.
Recent changes, project references, locally installed Maven artifacts, snapshots
and Keep decisions preserve an entry; last use stays unknown unless a tool
recorded it.

Default cache locations are included; add custom repository or store directories
when your tools use other paths. The pnpm reader includes regular and executable
(`-exec`) content blobs in unversioned `files/` and `vN/files/` stores; index files
and unrecognized layouts are excluded. Projects are looked for in the folders
listed under Your projects. Maven POMs, Gradle lockfiles and wrapper properties,
npm lockfiles and selected Yarn package metadata provide positive references
only. Unresolved profiles, transitive Maven dependencies, pnpm/Yarn lockfile
references and other branches remain unknown. Opaque Node blobs are identified by
package name only when matching metadata or npm lockfile integrity establishes
that identity.

Inspection has a five-second budget between filesystem calls, with entry, depth
and manifest-read limits. Partial results say **at least**; totals describe the
logical sizes of recognized entries, not guaranteed reclaimable disk space.
No build scripts run, no repositories are contacted, and credentials and linked
paths are left alone.

## The Drawer

Nothing is ever deleted as a side effect of anything else.

**Putting something in the Drawer** moves it into a holding folder and writes
down where it came from, both in Scuttle's database and in a plain manifest
beside the item. The holding folder is on the same drive: in Scuttle's own data
directory for your home drive, in a hidden `.scuttle-drawer` folder at the top of
any other. So moving 50 GB takes a moment and no extra space, and it frees
nothing yet either. If a drive cannot hold a Drawer, Scuttle says so and leaves
the thing where it is.

**Before anything moves, you see what will move.** Every move opens a review
first: the exact path of each thing, whether it is one file, a whole folder or
some pieces of one, why Scuttle noticed it, what it costs, anything it is unsure
of, and what it will refuse. Anything worth knowing ("changed 2 days ago",
"Scuttle is unsure what this is") is said once for the whole move and accepted
with one tick, not file by file. Each thing is then checked again right before
its turn. Whatever changed in the meantime stays, and you are told why; **Look
again** checks just that and shows the review anew. The list follows as well: a
build that lost its old caches shows what is left of it.

**Putting it back** returns it to exactly where it was. If the folder it lived
in has since been deleted, Scuttle recreates it. If something else has since
taken its name, Scuttle restores it alongside, as "name (restored)", rather
than over the top, and tells you it did. It checks the way back first: if a
folder on the path has become a link to somewhere else, or somewhere protected,
the item stays in the Drawer. A file is also checked to be still exactly what
went in. What is back is on the list of findings again, until you decide
otherwise.

**Removing for good** is the only thing that frees space, and the only thing
that destroys data. Items do not go to the Trash or the Recycle Bin. You see
what would go and how much comes back, and confirm. The Drawer then says how
much has been given back so far.

**What expires.** Only things that can be rebuilt or downloaded again, such as
caches, build output and installers, leave the Drawer on their own, after a
window you choose (7, 14 or 30 days). That happens while Scuttle is running, in
the menu bar too, or the next time it starts. Your own files, an application's
data, and anything you moved past a caution stay until you remove them.

Things on a drive that is not connected are listed, and wait for it.

**History**, at the end of the Drawer, lists the last hundred things that went
in, came back, were removed or expired.

## Space

**Space** explains where the room on your home drive went. Its folder
measurements have entry, depth and time limits, and leave protected places and
application bundles unopened. A partial figure says **at least**; it is a lower
bound, not an exact total. Choose **Measure again** for a fresh look.

## What it won't do

- It won't invent problems. A scan of a tidy machine comes back quiet.
- It won't call something junk because it's old, large, or named `build`. None of
  these is ever enough.
- It won't delete anything as a side effect, and it won't delete anything because
  moving it failed.
- It won't go near your keys, your password vault, your browser profiles, your
  mail or your cloud-sync folders. Those directories are never walked, and files
  that only exist in the cloud are never downloaded.
- It won't touch repositories, branches, worktrees or uncommitted work. It reads
  Git's own records only to protect what is in them.
- It won't run anything it finds: no build scripts, no package managers.
- It won't treat an installed application as a leftover. Anything shaped like
  an application (an updater beside versioned folders, a program beside its
  libraries, a `.app` bundle) is never suggested and never swept, whatever a
  registry says or whether it is running. You can still move an application's
  folder yourself, one at a time, with a plain warning that it will probably
  stop working. Scuttle does not uninstall or relocate applications.
- It won't clean the registry, drivers, memory or the operating system.
- It won't show you a health score, a fake urgency counter, or a percentage
  with three decimal places.
- It won't sit in your menu bar unless you ask it to, and it won't scan behind
  your back. Both are separate settings, both off by default.

## Two ideas that do most of the work

**Confidence, impact and permission are different things.** Scuttle can be
*completely certain* that a 40 GB archive hasn't been touched in two years and
still have no business suggesting you move it. Confidence is how sure it is
about what something is; impact is what moving it could disrupt; permission is
which ways of asking may move it. Scuttle only *recommends* things that are
rebuildable or re-downloadable, that it is confident about, and that need no
caution. Your own files are always yours to move, with the caution said once.
Applications never go in a sweep or a batch.

**A finding is a request, not an authorisation.** The interface can ask to
move something, but the Rust core re-derives every decision against the live
filesystem first: does the path still exist, is it still the same thing with the
same contents, does it pass through a link, is it protected, is it still a build
of that project, is the app it belongs to still gone, is anything using it now?
If anything changed between the scan and the action, Scuttle leaves it where it
is and says so. **Look again** in the review brings it up to date.

[How the safety model works](safety.md) has the details.

## Staying in the menu bar

**Off by default.** Left alone, Scuttle quits when you close the window and
does nothing at all when you are not looking at it.

If you turn it on, closing the window hides it behind a menu bar icon (system
tray on Windows) instead of quitting. Clicking the icon opens Scuttle's
burrow: where things stand, one short line from Scuttle, and buttons to open
Scuttle, view the Drawer, rummage, open Settings or quit. A right click opens a
plain menu with the same choices. Opening either starts nothing. *Quiet
Scuttle* in Settings keeps the wording plain and the creature still, and it is
still whenever your system asks for reduced motion.

⌘Q, logging out and shutting down all still quit properly, and quitting stops
Scuttle's background work. The one thing that makes quitting wait is files in
the middle of moving: Scuttle stops at the next safe point, says so, and quits
once the Drawer is settled. Quit again and it goes at once; the next start
settles anything left in flight. No helper, no service, no daemon.

A second setting, also off by default, lets it check occasionally on its own —
at most once a day, and only when the machine looks able to spare it: on mains
power, not saving battery, not running hot, not already busy, and not while
you have the window open.

**A background check never opens a file of yours.** It goes by names, sizes and
dates, and by the small files that say what a project is, such as a manifest or
a lockfile. That makes it cheap, and it also makes it partial: it cannot find
duplicates, near-identical screenshots or archives you already unpacked, because
those need reading the files. Scuttle says so on the findings screen rather than
letting an empty list read as good news. It moves nothing, deletes nothing and
selects nothing.

This is not idle detection and Scuttle does not pretend otherwise. A quiet
machine on mains power is a reasonable moment to try, not evidence that you
have stepped away. Scuttle asks for no Accessibility, Input Monitoring or
Screen Recording permission, watches no input, and reads no window titles.

Notifications are a third setting, off by default. At most one a day, only
when something new turned up, and never containing a filename: a summary can
end up on a lock screen. "Launch at login" is separate again, and is an
ordinary per-user login item with no installer and no administrator rights.

Hiding the window is not free: the webview keeps its memory. See
[docs/architecture.md](architecture.md) for what that actually costs.

## It stays on your machine

There is no account, no sign-in and no server. Scuttle's only network request
is asking GitHub whether a newer version exists, and, when you say so,
downloading it — described below. (The one other thing that ever goes over the
network is the WebView2 installer on the rare Windows machine that doesn't
already have it, and that is Microsoft's, not Scuttle's.) Findings, settings and
Drawer records live in one SQLite database in Scuttle's own directory on the
machine that made them, and full paths are never written to logs.
[Privacy](privacy.md) says what is stored and how to remove it.

### Updates

Scuttle checks for a newer version shortly after it starts and about once a
day, and says so quietly in the header. **It only looks.** Nothing is
downloaded until you choose to, and it only restarts when you choose to; a move
or restore in progress always finishes first, and *Update and restart* waits for
it. Every update is verified with a signature before it is used. The check is
one HTTPS request to GitHub, and *Automatically check for updates* in Settings
turns it off; *Check for updates* still works when you ask. Stable installs are
never offered a prerelease. How it works, and how it is tested:
[docs/updates.md](updates.md).

**If you installed a build from before updates existed** (`v0.1.0-alpha.1` or
`-alpha.2`) it has no updater and cannot fetch one. Install 0.1.0 by hand from
[the releases page](https://github.com/acltabontabon/scuttle/releases) — once.
From then on it can update itself.

## From the terminal

`scuttle --dry-run` looks where a rummage would, prints what it would recommend,
leave for you to review and only point out, with every reason, and changes
nothing. It's the one place full paths are shown, and it's the quickest way to
see what a rummage would say before you run one. Add `--developer-debris` to look
in projects even when that is switched off in Settings. The same report is under
Settings → **Diagnostics**.

`scuttle --drawer-report` prints everything the Drawer holds or has held — where
each item came from, whether its held copy is still on disk — from a read-only
view of the database.

## Platform support

| Platform | Status | Notes |
| --- | --- | --- |
| macOS 11+ (Apple silicon) | Supported | App bundles, Steam and Epic libraries, `~/Library` layout |
| macOS 10.15+ (Intel) | Supported | Same, on an Intel build |
| Windows 10+ | Supported | Uninstall registry (both views), Steam, Epic, GOG and Ubisoft libraries, `AppData` layout |
| Linux | Not yet | The platform layer is a stub that knows nothing about a Linux system, so there is no Linux download |

Scuttle asks for no special permissions. On macOS that means folders needing
Full Disk Access are skipped rather than requested, and counted as places that
could not be read. The Windows tray icon picks its light or dark version when
Scuttle starts.
