# What Scuttle finds

[Using Scuttle](using-scuttle.md) · [Command line](cli.md) · [Safety model](safety.md) · [Writing a detector](writing-a-detector.md)

This is the list of what Scuttle can tell apart, what convinces it, and what it
leaves alone. It never runs a build tool, a script or Git to find out, and
never asks anything on the network.

## How something is recognized

A folder's name, its size and its age are not evidence. A folder called `build`
can be a season of photographs, and a dependency compiled in March can be in
every build since. Before anything is offered, several independent things have
to agree:

| Question | Answered from |
| --- | --- |
| What made this? | A manifest beside it (`Cargo.toml`, `package.json`, `build.gradle`…) **and** the marks the tool leaves in its output |
| Does somebody's work live in it? | Files Git tracks, files Git does not ignore, names that are never scaffolding, protected things anywhere inside |
| Is it still part of the work? | When anything in it was last written, whether a newer one replaced it, whether what it was made from still exists |
| Can it be made again? | The lockfile, the manifest, the source it came from, private registries, packages changed after they were installed |
| Is something using it right now? | Builds, servers and tools working in *this* folder, and locks held on it |
| Could all of it be looked at? | Every folder read, every file measured |

What is missing lowers the answer. Nothing raises it back: an unreadable
process list, a library on a drive that is not plugged in or a folder Scuttle
may not open means the piece is not recommended, or not shown at all.

### Three answers

- **Recommended.** Strong evidence that it is disposable or made again when it
  is needed, idle, complete, and nobody's work. Only these are part of **Review
  recommendations** and **Select everything recommended**.
- **Review.** Possibly unnecessary, and something only you can weigh: a cache
  you are still using, a slow import, a file that may be yours. The trade-off is
  written on it. These are never selected for you.
- **Protected.** Shown so you know it is there. Scuttle will not move it.

### Three kinds of cleanup

- **Obsolete.** Superseded or abandoned output. Nothing needs it again.
- **Cache.** Everything keeps working; the next build or start is slower once.
- **Rebuild** or **download.** It has to be made or fetched again before it can
  be used, and the finding says with what.

## Where it looks

**Scan projects** is on by default. Without folders of your own choosing it
looks in the usual ones (`Code`, `Projects`, `Developer`, `Workspace`, `repos`,
`GitHub`, `source/repos` and their relatives) and in any other folder that turns
out to hold projects: in your home folder, in Documents, and at the top of every
other built-in drive. Drives that come and go are only looked at when you add a
folder on one. Add or remove folders in Settings; they are remembered. Nested
projects, monorepos and Git worktrees are found by their manifests and Git's own
records, and one project is one group, however many packages it has.

A folder that moved to another drive and left a link behind is looked at where it
is now. That goes for these folders, for Downloads and the like, for game
libraries, and for what one tool keeps (`~/.gradle` on a bigger drive, `~/.claude`
in a repository of dotfiles). Only where all applications keep their data or
caches together is a link not followed, and then the scan says so.

Folders you did not name but where tools are known to keep things (package
caches, launchers, logs, the system's temporary folder) are looked at in a
scan of everything, not when you ask about one folder.

## Old builds in projects you work on every day

A busy project is where most of it piles up. So the question is asked of each
piece, not of the project:

```
silakbo                                                    18.4 GB
Rust, Bevy · last worked on today

  Recommended   Old incremental debug caches                4.8 GB
                Release build                               2.4 GB
  Review        Incremental debug cache                    11.2 GB
                The next build compiles this workspace's own crates
                from the start.
```

A piece is **recommended** once nothing in it has been written for the number of
days you chose (14, 30 or 60), whatever else goes on in the project. What is
being used stays under **Review**, with the price of doing without it. The
output of the build you ran this morning is there if you need the room, and is
never part of a recommendation.

Scuttle does not guess below what a build tool lets it know. It never picks
single files out of a folder the tool manages, and never calls one compiled
dependency old because of its date.

## Build output

| Ecosystem | What is found | What proves it |
| --- | --- | --- |
| **Rust, Cargo** | Profile folders (`target/debug`, `release`, custom profiles, each target platform); incremental caches, and old ones by crate; units from another compiler version; documentation, packaged crates and benchmark results. Shared and custom target folders, wherever `CARGO_TARGET_DIR` or a Cargo config puts them | `CACHEDIR.TAG` written by Cargo, its lock files and folders, the workspace it belongs to |
| **Tauri** | Finished installers and half-made disk images in `target/*/bundle`, apart from the build and also after it is gone | The above, and the folders and names its bundler uses |
| **Gradle, Android** | `build` folders of every module, the ones still being built apart from the rest; the project's `.gradle` cache; Kotlin compiler sessions | Gradle's settings and build files, the layout Gradle gives `build` |
| **Maven** | `target` of every module | `pom.xml` and Maven's own folders in it |
| **JavaScript, TypeScript** | `.next`, `.nuxt`, `.output`, `.svelte-kit`, Storybook, `dist` and `build`; the caches of Vite, Turborepo, Parcel and Angular; coverage and test reports; TypeScript build information; installed packages | The dependency in `package.json` **and** the shape that tool leaves: manifests, build ids, hashed names |
| **Python** | Bytecode, pytest, mypy and Ruff caches; `build` and egg-info; finished packages; virtual environments | The markers each tool writes, `pyvenv.cfg`, a requirements file or lockfile |
| **.NET** | `bin` and `obj` for a whole solution, test results | The project file and NuGet's own files in `obj` |
| **C, C++** | CMake and Meson build folders, Visual Studio intermediates, IntelliSense caches | The cache file naming the source folder it was made from |
| **Swift, Xcode** | `.build`, CocoaPods, DerivedData per project | `Package.swift`, `Podfile.lock`, the workspace DerivedData names |

Some of these have rules of their own:

- **Installed packages** (`node_modules`, virtual environments, `Pods`) are
  part of a working project. They are recommended only when the whole project
  has been quiet for at least 30 days, there is a lockfile, everything came
  from a public registry and nothing was edited after it was installed.
- **Deliverables stay.** `dist` of a published package, finished wheels and
  crates, an exported build or an installer you made are for you to decide.
- **Output with a stranger in it stays.** One tracked file, one that Git does
  not ignore, a `.env`, a database or a key inside a build folder, and the folder
  is not recommended. A protected file means it cannot be moved at all.

### What Cargo makes possible

Since Cargo 1.100 every compiled unit has a folder of its own, with its
fingerprint beside its output, so units from a compiler you no longer use can be
named exactly. In the older layout the same files are spread over three folders,
and those are only offered together. The layout is not a promise Cargo makes;
anything Scuttle does not recognize in it is left alone.

## Coding agents

Agents build as much as people do, often in checkouts nobody goes back to.

- **Worktrees** are found through the repository's own records, wherever they
  are, including the folders Claude Code, Codex and Cursor put them in. What was
  built in one is judged like any project's output. A worktree nobody has worked
  in for a while is **pointed out, never offered**: it is a checkout, with a
  branch and perhaps the only copy of somebody's afternoon. It says whether it
  holds changes that are not committed.
- **Old logs** of Claude Code, Codex and OpenCode, and **old browser
  recordings** of Antigravity.
- **Session folders** Claude Code gave out as scratch space, after a month, also
  where `CLAUDE_CODE_TMPDIR` puts them. They can hold a script that never made it
  into a project, so they are under Review.
- **What runs left behind** in the temporary folder: unpacked installs of Cargo,
  Go and pip, Playwright and Puppeteer profiles and artifacts, extracted
  programs.

Somebody working in one checkout does not make another one busy, even when one
lies inside the other. An agent that is open, and the MCP servers it keeps
running, do not make a project busy either. What it builds does.

Never offered, wherever they are: conversations and prompts, memories, skills,
`AGENTS.md`, `CLAUDE.md` and other instructions, settings, MCP configuration,
sign-ins, checkpoints and file history, plans, and the browser profiles agents
sign in with. That something was written by an agent says nothing about whether
it is needed.

## Game development

| Engine | Found | Left alone |
| --- | --- | --- |
| **Bevy** | Cargo's output, processed assets | `assets`, saves |
| **Unreal** | `Intermediate`, the derived data cache, cooked content and shader dumps, staged builds, old logs | `Saved` as a whole, autosaves, backups, crash reports, `Binaries`, `Content` |
| **Unity** | Build and shader caches, script build files, the import cache, working files after a crash, old logs | `Library` as a whole, `Assets`, `Packages`, `UserSettings`, recovery files |
| **Godot** | Import and shader caches, old logs and shader caches of test runs | `.godot` as a whole, the editor's state, export settings, saves |
| **Blender** | What old sessions left in the temporary folder | Autosaves, `quit.blend`, anything with a `.blend` in it |

Imports are slow to repeat. Unity's imported assets and Unreal's derived data are
always under Review, and say so.

Three.js and Tauri games are covered by their build tools above.

## Package caches

| | What Scuttle does |
| --- | --- |
| **npm, Yarn 1, pip, NuGet's download cache, CocoaPods** | Offers what the tool's own clean command clears. Installed projects keep working |
| **Cargo** | Offers unpacked crates and checkouts, which Cargo unpacks again from the copies beside them, and those downloaded copies on their own |
| **Gradle** | Offers caches of versions unused for longer than Gradle itself keeps them, and its build cache |
| **Go** | Offers the build cache. Modules are left alone |
| **Playwright, Puppeteer** | Offers browsers no installed version refers to, and older ones with a newer beside them |
| **npx** | Shows programs it installed; it does not record when they last ran |
| **pnpm, uv, Maven, NuGet's package folder** | **Measured and shown only**, with the command that cleans them properly |

Projects are linked to the files in the last group, or it can hold packages
published nowhere else. **Settings → Developer → Dependency caches** lists what is in a
Maven, Gradle, npm, pnpm or Yarn store, entry by entry, and changes nothing.

"No project Scuttle looked at uses this" is never a reason. There may be one it
did not look at.

## Games

Steam, Epic, GOG and Ubisoft Connect are asked what is installed, by reading
their own records (GOG and Ubisoft keep theirs in the Windows registry), across
every library on every drive.

- **Folders of games no launcher has**, untouched for 45 days, with that
  launcher's own mark still inside. Saves, mods, screenshots, settings and
  anything else that looks like yours keeps the folder where it is; then only
  the caches and logs the game wrote are named.
- **Shader caches** of removed games, and those of installed ones under Review.
- **Downloads and updates** nothing is waiting for.
- **Old logs and crash dumps** of Unreal games.

If a library cannot be read, or one of its manifests makes no sense, what is
installed there is unknown and nothing in it is called a leftover. While any
other library is unreadable, a finding says so and stays under Review. A folder
with the name of a game that is installed somewhere else is for you to judge.
A library inside `Program Files`, where Steam puts its first one, is looked at
like any other; the launcher around it is an application and stays closed.
Games you put there yourself are not touched, and Workshop content never is.

## Applications and everything else

| | |
| --- | --- |
| **Application leftovers** | Support folders of applications that are not installed, once nothing has written to them for 45 days |
| **Application caches** | Caches with a rule that says who owns them and what losing them means |
| **Temporary files** | Leftovers of interrupted installs and builds after 3 days, other old temporary files after 7 for review, application logs and crash reports after 30, update downloads nothing picked up |
| **Installers and archives** | Installers of what is installed or superseded. Zip archives of 5 MB and more whose every file is also unpacked beside them, compared by checksum; always for you to decide |
| **Duplicates** | Files of 1 MB and more that are identical, byte for byte; one is always kept |
| **Screenshots, large and unclassified files** | Screenshots nobody looked at, large files, things without an owner. For you to decide |

Scuttle does not clean the registry, remove parts of the system, touch drivers or
"optimize" anything.

## Told apart, but not cleaned

- pnpm, uv, Maven and NuGet package stores, as above.
- Git worktrees, repositories and branches.
- EA, Battle.net and Xbox games. Their records are encrypted, private or not
  readable without the launcher, so Scuttle does not know what is installed and
  says nothing about it.
- Anything in the cloud only. A placeholder takes no room and is never opened,
  because opening it would download it.
- `node_modules` with packages from a private registry, or edited by hand.
- Build folders whose tool Scuttle does not know. They turn up at most as large
  files.

## What a size means

Three numbers, and they are often different. **Size** is what a file says it
is. **On disk** is what it takes up, which is less for sparse and compressed
files. **Can be freed** leaves out what would stay because something else stands
for the same data. Totals count every byte once, even when one finding lies
inside another. A figure that could not be measured completely says **at least**.

Data is shared more often than one would think:

- **Hard links** give one file several names. Package stores use them.
- **Clones** are what macOS makes when a file is copied on the same drive: two
  files, stored once until one of them changes. Cargo puts finished programs in
  place this way, and pnpm, Bun and uv fill projects from their stores with
  them. Removing such a project's packages gives nothing back while the store
  still has them, so Scuttle does not claim that it would.

A large file or a duplicate that shares its data with another is not listed at
all. Two limits: a clone that was changed afterwards counts in full although part
of it may still be shared, and on Windows, files cloned on a Dev Drive cannot be
told from ordinary ones.
