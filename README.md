<div align="center">

<img src="src-tauri/icons/128x128.png" width="88" alt="Scuttle">

# Find what’s in the way.<br>Decide what goes.

**Scuttle finds old builds, caches and leftovers, shows how it knows, and keeps a way back.**

A small desktop companion for macOS and Windows. No account. No cloud scanning. You stay in charge.

[**Download Scuttle →**](https://github.com/acltabontabon/scuttle/releases/latest) · [See the website](https://acltabontabon.com/scuttle/) · [How it works](#a-rummage-not-a-rush)

[![CI](https://github.com/acltabontabon/scuttle/actions/workflows/ci.yml/badge.svg)](https://github.com/acltabontabon/scuttle/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/acltabontabon/scuttle?label=release)](https://github.com/acltabontabon/scuttle/releases)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

</div>

<img width="100%" src="docs/media/ui-findings.jpg" alt="What turned up: how much could be freed, what is recommended, what is up for review, what is protected, and the first project with its builds. Sample data in the design preview.">

## A few weeks of work leave a lot behind

Every build, every branch and every coding agent’s worktree leaves output on
your disk. So do the games you finished, the apps you removed and the installers
that did their job. Scuttle looks through all of it and brings back a short list,
grouped by what things belong to, with the evidence you need to decide.

| Builds and caches | Leftovers | Your own clutter |
| --- | --- | --- |
| Rust, Gradle, Maven, npm, Python, .NET, CMake, Xcode, Unity, Unreal, Godot. Old output inside projects you still work on, too. | Games and apps you removed, downloads that never finished, scratch folders of coding agents. Saves, mods and conversations stay. | Old installers, exact copies, archives you already unpacked, screenshots. Always your call. |

[Everything Scuttle recognises, and how →](docs/detection.md)

## A rummage, not a rush

**1. Look around.** Press **Rummage**. Scuttle goes through your projects, the
places software leaves things in, and your game libraries. Nothing moves.

**2. See why.** Each find is **recommended**, up for **review**, or
**protected**. It says how Scuttle knows, and what it costs you if it goes:
another compile, a download, or nothing.

**3. Make room.** Clean up what’s recommended in one go, or tick what you want
gone. A review lists every path before anything moves.

**4. Change your mind.** Everything waits in the **Drawer**. Put it back with one
click, or remove it for good to get the space back.

<img width="100%" src="docs/media/ui-review.jpg" alt="The review before a cleanup: everything that would move, its size, and what it costs later. Sample data in the design preview.">

## Old builds in projects you’re still working on

The project you open every day can hold more stale output than the one you
forgot. Scuttle reads what the build tool itself wrote down, so it can tell the
build you use from the one another compiler left beside it:

<img width="100%" src="docs/media/ui-project.jpg" alt="One project somebody works on every day: its current debug build is up for review, while output from another Rust version, old incremental caches and a release build from two months ago are recommended. Sample data in the design preview.">

A folder called `build` proves nothing, and neither does its age. When the
evidence isn’t there, Scuttle says so and leaves the choice to you. A build
that’s running, a file Git tracks, or something that looks like your work keeps
the whole folder where it is.

**Working with coding agents?** Scuttle knows what Claude Code, Codex, Gemini
CLI, Cursor, OpenCode and Antigravity leave behind. Quiet worktrees are pointed
out and never removed; only the build output inside can go. Instructions,
memories, conversations, credentials and uncommitted work are off limits.

## Cleanup with a way back

The **Drawer** gives you room to decide. Things are held on the drive they came
from, so putting away 50 GB takes a moment and no extra space. It doesn’t free
any yet, either: that happens when you remove them for good, and Scuttle tells
you how much you got back.

What can be built or downloaded again may leave the Drawer by itself after the
days you choose. Your own files stay until you say so.

[How the Drawer works →](docs/using-scuttle.md#the-drawer) · [Safety model →](docs/safety.md)

## A place for the things you want to keep

Not everything out of place has to go. **Organize…** gathers loose screenshots
into monthly folders and collects installers in one place. You see every
before-and-after path first, nothing is overwritten, and Undo still works after
a restart.

<img width="760" src="docs/media/organization-review.jpg" alt="Organization review showing screenshot thumbnails, monthly destination folders, and exact paths before confirming a move. Sample files in the design preview.">

Organizing clears your workspace, not your storage.
[Explore organization →](docs/organizing.md)

## Quiet by choice. Local by design.

- **Your files stay yours.** Scanning and classification happen on your machine.
  There’s no account or upload service.
- **No manufactured urgency.** No health score, “boost your PC” promise, or junk
  verdict based only on a file’s age.
- **Boundaries that matter.** Credentials, browser profiles, cloud-sync folders,
  and other protected locations are left alone.
- **Background work is optional.** Menu bar mode, background checks, and
  notifications are separate opt-ins. Background checks move nothing.
- **Updates on your terms.** Scuttle can check GitHub for new releases; downloads
  and installation wait for your choice.

[Privacy](docs/privacy.md) · [Safety model](docs/safety.md) · [Background mode](docs/using-scuttle.md#staying-in-the-menu-bar)

## Bring Scuttle home

On macOS, install with [Homebrew](https://github.com/acltabontabon/homebrew-tap):

```sh
brew install --cask acltabontabon/tap/scuttle
```

Or download an installer:

| Platform | Download |
| --- | --- |
| macOS · Apple silicon | [Latest `.dmg`](https://github.com/acltabontabon/scuttle/releases/latest) |
| macOS · Intel | [Latest `.dmg`](https://github.com/acltabontabon/scuttle/releases/latest) |
| Windows 10 / 11 · 64-bit | [Latest `-setup.exe`](https://github.com/acltabontabon/scuttle/releases/latest) |

Free and open source. macOS 11+ on Apple silicon, macOS 10.15+ on Intel.
Linux is not supported yet.

**First-time installation:** macOS builds are ad-hoc signed and not notarized;
Windows installers are unsigned. Your OS may show a warning.
[Read the installation steps](docs/installing.md) before opening the download.

## Built in the open

Scuttle uses Rust, Tauri, and React. To run the current source, install Rust
1.97+ and a current Node (22.22.2+, 24.15+ or 26+), then:

```sh
git clone https://github.com/acltabontabon/scuttle
cd scuttle
npm ci
npm run app:dev
```

`npm run check` runs the repository checks. See the
[development guide](docs/development.md) for platform prerequisites and the
browser design workbench.

[Architecture](docs/architecture.md) · [User guide](docs/using-scuttle.md) ·
[What it recognises](docs/detection.md) ·
[Write a detector](docs/writing-a-detector.md) · [Packaging](docs/packaging.md) ·
[Releasing](docs/releasing.md) · [Website](docs/website.md) · [Why no Docker image?](docs/docker.md)

Contributions are welcome—especially detectors and protection rules for software
Scuttle hasn’t met. Start with [CONTRIBUTING.md](CONTRIBUTING.md). Report security
concerns through [SECURITY.md](SECURITY.md).

Scuttle is free. If it helped, you can [buy me a coffee](https://ko-fi.com/aclt_attic).
Licensed under [Apache 2.0](LICENSE).
