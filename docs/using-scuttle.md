# Using Scuttle

[Install](installing.md) · [What Scuttle finds](detection.md) · [Command line](cli.md) · [Organizing files](organizing.md) · [Back to Scuttle](../README.md)

## A cleanup, start to finish

1. On **Overview**, press **Scan**. You can use the rest of the application while
   it runs, or stop it and keep what it found so far.
2. Read the total. What Scuttle recommends and what is up for review are two
   numbers.
3. Press **Review recommendations**, or go to **Developer** or **Cleanup** and
   select what you want gone.
4. Check the review. It lists the exact path of everything that would move, what
   each costs you later, and where it goes. Confirm.
5. Everything is now in **Quarantine** and can be restored. Remove it permanently
   there when you are sure. That is what gives the space back.

<picture>
  <source srcset="media/overview-dark.webp" media="(prefers-color-scheme: dark)">
  <img width="100%" src="media/overview-light.webp" alt="Overview after a scan: three drives with what is used, up for review, recommended and available, then the total and a row for each category.">
</picture>

<sub>Pictures show the application with sample data.</sub>

## The pages

| Page | What it is for |
| --- | --- |
| **Overview** | Your drives, the last scan, what could be freed and by which kind, recent cleanups |
| **Developer** | Projects and what is in them, what AI agents left, caches that projects share |
| **Cleanup** | Every finding in one list, by profile, kind and recommendation |
| **Quarantine** | What was moved, with a way back, and permanent removal |
| **History** | Every cleanup, restore and removal |
| **Storage** | Where the space on your home drive went |
| **Organize files** | [Sorts loose files](organizing.md) you want to keep |

Scuttle opens on the page you last used, at the size you left the window.

## Recommended, review, protected

- **Recommended.** Strong evidence that it is not needed, and little to lose if it
  is. Only these are ever selected with one click.
- **Review.** Possibly unnecessary. Look at it first; it is never selected for
  you. Things that are only large, old or unfamiliar are listed here too, but not
  counted in what could be freed, because nothing says they are unnecessary.
- **Protected.** Scuttle will not move it. Hidden unless you ask to see it.

Open any row for the whole story: its exact path, every reason for and against,
what happens if it goes, and which pieces of a folder would move. When Scuttle
is not sure, it says so.

A row that is indented is part of the one above it, and its size is never counted
twice. **At least** in front of a size means that something could not be measured.

### Profiles

A profile chooses what **Cleanup** lists. It never changes what may be moved.

| Profile | Lists |
| --- | --- |
| **Recommended** | Only what has strong evidence and low risk |
| **Developer** | Builds, caches and leftovers of development, recommended or not |
| **Deep review** | Everything there is, for you to go through. Nothing uncertain is selected |
| **Custom** | The categories, projects and drives you choose |

### Leaving something alone

- **Keep** hides one finding. It comes back only when there is a new reason to
  ask: its project is gone, a newer copy took its place, or it has doubled and
  grown by more than a gigabyte. Time going by is not a reason.
- **Exclude** a project, application or game, and every scan and every later
  cleanup leaves it alone.
- Excluding a **category** stops Scuttle from mentioning, say, screenshots.

All of them are listed in **Settings → Privacy**, where you can take any of them
back.

## Developer

### Projects

Scuttle finds projects by itself: in folders such as Code, Projects or Workspace,
and in any other folder in your home, in Documents or at the top of another
built-in drive that holds a project. In **Settings → Developer** you can switch
this off, or name the folders yourself, on any drive. Drives you plug in are only
looked at when you add a folder on them.

Each row is one project, with its last activity, what is installed in it, what was
built in it, and what could be freed. Open it to see the parts, what is running
in it now, and why each part is recommended or not. Sort by any column, search by
name, path, stack or branch, and select across as many projects as you like for
one cleanup.

What to expect:

- A build is recommended once nothing has written to it for **14 days** (or 30,
  or 60: your choice). That goes for a build, not for the project. An old release
  build in a project you worked on this morning is old.
- Installed packages (`node_modules`, virtual environments, Pods) are recommended
  only when the whole project has been quiet for a month and a lockfile says what
  to install again.
- A build that is running is left alone, and so is the output of a development
  server. A compiler busy in another project does not get in the way. Editors and
  coding agents can stay open.
- Every row says what it costs: another compile, a download, or nothing.
- Anything Git tracks, source, notes and settings stay where they are.

### AI agents

Worktrees that Claude Code, Codex, Cursor and others made, and the logs and
scratch folders they left, by tool. What was built or installed in a quiet
worktree can be cleaned up. The worktree itself, its branch and anything
uncommitted are shown and never removed. Conversations, memories, prompts, skills,
settings, sign-ins and checkpoints are not part of this at all.

### Shared caches

What npm, Yarn, pip, NuGet, CocoaPods, Cargo, Gradle, Go, Playwright and Puppeteer
keep for next time, when it is large. Where the tool itself says a cache may be
deleted, Scuttle can move it; the price is downloading again. Stores that projects
depend on directly are only measured, together with the tool's own command for
them: pnpm, uv, Maven's local repository and NuGet's installed packages.

### Dependency cache inspection

**Settings → Developer → Dependency caches** adds a read-only inventory of single
packages for Maven, Gradle, npm, pnpm and Yarn. It is off unless you switch it on
and runs only when you start it, or as part of a dry run.

**It never removes an entry.** An old date does not prove that a dependency is
unused, and neither does the absence of a reference in the projects Scuttle can
see. What it lists is a place to look, not a recommendation. A recent change, a
reference from a project, a locally installed Maven artifact, a snapshot or your
own Keep preserves an entry. When something was last used stays unknown unless a
tool recorded it.

Inspection has a budget of five seconds between filesystem calls. Partial results
say **at least**. Totals describe the sizes of the entries it recognized, not disk
space you are certain to get back. No build script runs, no repository is
contacted, and credentials and linked paths are left alone.

## Quarantine

Nothing is ever deleted as a side effect of anything else.

**Moving something to quarantine** puts it in a folder on the same drive and
writes down where it came from, in Scuttle's database and in a plain manifest
beside the item. On your home drive the folder is in Scuttle's own data directory;
on any other it is a hidden `.scuttle-drawer` at the top. (Quarantine was called
the Drawer in earlier versions, and the folder keeps its name so that everything
in it still can be restored.) Moving 50 GB therefore takes a moment and no extra
space, and frees nothing yet. If a drive cannot hold such a folder, Scuttle says
so and leaves the item where it is.

<picture>
  <source srcset="media/review-dark.webp" media="(prefers-color-scheme: dark)">
  <img width="100%" src="media/review-light.webp" alt="The review before a cleanup: each item with its size, what it consists of and what it costs later.">
</picture>

**You see what will move first.** The review has the exact path of each item,
whether it is one file, a whole folder or some pieces of one, why it is listed,
what it costs, and what Scuttle will refuse. Anything worth knowing ("changed 2
days ago") is said once for the whole cleanup and acknowledged with one tick. Each
item is then checked again right before its turn. What changed in the meantime
stays, and you are told why.

**Restoring** returns an item to exactly where it was. If its folder has since
been deleted, Scuttle creates it again. If something else has taken its name, the
item is restored beside it as "name (restored)", never over it. If a folder on the
way has become a link to somewhere else, or somewhere protected, the item stays in
quarantine. Restore one item, several, or a whole cleanup from **History**.

**Removing permanently** is the only thing that frees space and the only thing
that destroys data. Items do not go to the Trash or the Recycle Bin. You see what
would go and how much comes back, and confirm. What is held and what was freed are
shown as two numbers.

<picture>
  <source srcset="media/quarantine-dark.webp" media="(prefers-color-scheme: dark)">
  <img width="100%" src="media/quarantine-light.webp" alt="Quarantine: what is held, where it came from, when it expires, and a button to restore each item.">
</picture>

**What expires.** Only things that can be built or downloaded again, such as
caches, build output and installers, are removed on their own, after 7, 14 or 30
days. That happens while Scuttle is running or the next time it starts. Your own
files, application data and anything you moved past a warning stay until you
remove them.

Items on a drive that is not connected are listed, and wait for it.

### History

Every cleanup, restore and removal, with what was moved, what was freed and what
was skipped and why. A cleanup that is still in quarantine can be restored from
here as a whole. The history stays on this computer, and **Settings → Privacy**
clears it.

<picture>
  <source srcset="media/history-dark.webp" media="(prefers-color-scheme: dark)">
  <img width="100%" src="media/history-light.webp" alt="History by day: cleanups, a restore from the command line, a permanent removal, and an item whose time in quarantine had run out.">
</picture>

## What Scuttle scans

Besides projects, a scan goes through Downloads, the Desktop and the other folders
in **Settings → Scanning**. Untick what you want left out, or add another folder,
on any drive.

If you moved one of these to a bigger drive and left a link behind, Scuttle looks
at the place it leads to. When a place cannot be read, because its drive is not
connected or your system does not allow it, the rest is scanned all the same, and
the result says that it is incomplete and what is missing.

A percentage would be a guess, so there is none: a scan shows where it is, how
many files and projects it has seen, what it has found and how long it has taken.

### Checking in the background

Off by default, in **Settings → General**. Scuttle quits when you close the window
and does nothing when you are not using it.

**Keep it in the menu bar** (the system tray on Windows) and closing the
window hides it. Clicking the icon shows where things stand, with buttons to open
Scuttle and to start a scan. Quitting still quits; if files are being moved,
Scuttle stops at the next safe point first.

**Check in the background** is a second setting. At most once a day, and only on
mains power, when the computer is not busy and the window is not open, Scuttle
looks for new findings. Such a check opens none of your files. It goes by names,
sizes and dates and by the small files that say what a project is, so it cannot
find duplicates, similar screenshots or archives you already unpacked, and says so.
It moves and selects nothing.

**Notifications** are a third setting: at most one a day, only when there is
something new, and never with the name of a file in it. **Launch at login** is an
ordinary login item of your account.

## Storage

Where the space on your home drive went. The folder measurements have limits and
leave protected places and application bundles unopened, so a partial figure says
**at least**. Being large is not a reason to remove something.

## Keyboard

| Does | macOS | Windows |
| --- | --- | --- |
| Start a scan | `⌘R` | `Ctrl+R` |
| Stop the scan | `⌘.` | `Ctrl+.` |
| Search the page | `⌘F` | `Ctrl+F` |
| Select everything recommended | `⇧⌘A` | `Ctrl+Shift+A` |
| Review the selection | `⌘↩` | `Ctrl+Enter` |
| Show the opened item in Finder or File Explorer | `⌥⌘R` | `Shift+Alt+R` |
| Go to a page | `⌘1` to `⌘5` | `Ctrl+1` to `Ctrl+5` |
| Open settings | `⌘,` | `Ctrl+,` |
| Move through a list, select, open or close a row | `↑` `↓`, `Space`, `←` `→` | the same |
| Close what is open | `Esc` | `Esc` |

Right-click a row for everything that can be done with it.

## What it will not do

- Invent problems. A scan of a tidy machine comes back nearly empty.
- Call something unnecessary because it is old, large or named `build`.
- Delete anything as a side effect, or because moving it failed.
- Go near your keys, password vault, browser profiles, mail or cloud folders.
  Those are never walked, and files that exist only in the cloud are never
  downloaded.
- Touch repositories, branches, worktrees or uncommitted work. It reads Git's own
  records only to protect what is in them.
- Run anything it finds: no build script, no package manager, no Git.
- Treat an installed application as a leftover. Anything shaped like an
  application is never suggested or selected with others, whatever a registry says
  about it. You can still move an application's folder yourself, one at a time,
  with a plain warning that it will probably stop working.
- Clean the registry, drivers, memory or the operating system.
- Show a health score or a countdown.

[The safety model](safety.md) explains how these are kept.

## Updates

Scuttle asks GitHub for a newer version shortly after it starts and about once a
day, and says so quietly. Nothing is downloaded until you choose to, and it
restarts only when you choose to; a cleanup in progress finishes first. Every
update is verified with a signature before it is used. **Settings → About** turns
the check off, and **Check for updates** there still works when you ask. A stable
version is never offered a prerelease. [How updates work](updates.md)

If you have a build from before updates existed (`v0.1.0-alpha.1` or `-alpha.2`),
install the current version by hand once.

## It stays on your computer

There is no account and no server. The update check above is the only request
Scuttle makes by itself. Findings, settings and history are in one database in
Scuttle's own directory, and full paths are never written to logs. **Settings →
Privacy** shows where that is and clears it. [Privacy](privacy.md)

## Something looks wrong

**Settings → Scanning → Dry run** goes through everything a scan would and shows
how each item was classified and why, without changing anything. `scuttle
--dry-run` prints the same in a terminal. With that at hand, please
[open an issue](https://github.com/acltabontabon/scuttle/issues). It contains full
paths, so look through it before you share it.

## Platforms

| System | Notes |
| --- | --- |
| macOS 11 or later, Apple silicon | Application bundles, Steam and Epic libraries |
| macOS 10.15 or later, Intel | The same |
| Windows 10 and 11, 64-bit | Uninstall records, Steam, Epic, GOG and Ubisoft libraries |
| Linux | Not supported |

Scuttle asks for no special permission. On macOS, folders that need Full Disk
Access are skipped and counted as places that could not be read. The interface is
in English.
