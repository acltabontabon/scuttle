<div align="center">

<picture>
  <source srcset="brand/logo-dark.svg" media="(prefers-color-scheme: dark)">
  <img src="brand/logo.svg" height="56" alt="Scuttle">
</picture>

# Build more. Leave less.

**Intelligent disk cleanup for developers.**<br>
Discover stale builds, abandoned caches, obsolete artifacts, and unnecessary files across your machine.

[**Download**](https://github.com/acltabontabon/scuttle/releases/latest) · [Website](https://scuttle.aclt.dev) · [User guide](docs/using-scuttle.md) · [Command line](docs/cli.md)

[![CI](https://github.com/acltabontabon/scuttle/actions/workflows/ci.yml/badge.svg)](https://github.com/acltabontabon/scuttle/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/acltabontabon/scuttle?label=release)](https://github.com/acltabontabon/scuttle/releases)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-0b7a5b.svg)](LICENSE)

</div>

<picture>
  <source srcset="docs/media/developer-dark.webp" media="(prefers-color-scheme: dark)">
  <img width="100%" src="docs/media/developer-light.webp" alt="The Developer page: nine projects with their last activity, dependencies, generated output and what could be freed. A project somebody works on today is open. Output of another Rust version, old incremental caches and a release build from two months ago are recommended and selected; the current debug build is up for review.">
</picture>

<sub>Pictures show the application with sample data.</sub>

## Why

Every build, every branch and every coding agent's worktree leaves output on
your disk, and nothing takes it away when you move on. General cleaners do not
know what a build is. Deleting `target` or `node_modules` by hand works until it
is the one you needed.

Scuttle looks at what the build tool itself wrote down. It tells the build you
use today from the one another compiler left beside it, says how it knows and
what it costs you if it goes, and keeps a way back.

It is a small desktop application for macOS and Windows, with a command line.
No account, no telemetry, no upload.

## How it works

1. **Scan.** Scuttle goes through your projects, the places software leaves
   things in, and your game libraries. Nothing moves.
2. **Review.** Every finding is *recommended*, up for *review*, or *protected*,
   with its evidence. Take everything recommended, or choose yourself. You see
   every path before it moves.
3. **Quarantine.** What you choose moves to a folder on the same drive, and can
   be restored to where it was.
4. **Remove.** Permanently removing it gives the space back. What can be built or
   downloaded again expires by itself after the days you choose; your own files
   never do.

<picture>
  <source srcset="docs/media/cleanup-dark.webp" media="(prefers-color-scheme: dark)">
  <img width="100%" src="docs/media/cleanup-light.webp" alt="The Cleanup page. Findings are grouped by project, with size and recommendation. The details of one say why it is listed, what happens if it goes, and which 214 pieces of the folder it is.">
</picture>

## What it finds

| | |
| --- | --- |
| **Builds** | Rust and Tauri, JavaScript and TypeScript frameworks, Gradle, Android, Maven, Python, .NET, C and C++, Swift and Xcode |
| **Games in development** | Unity, Unreal, Godot, Bevy, Blender |
| **AI agents** | Worktrees and what was built in them, old logs and scratch folders of Claude Code, Codex, Gemini CLI, Antigravity, Cursor and OpenCode |
| **Shared caches** | npm, Yarn, pip, NuGet, CocoaPods, Cargo, Gradle, Go, Playwright, Puppeteer |
| **Everything else** | Leftovers of removed applications and games, application caches, old installers, temporary files, exact duplicates, unpacked archives, old screenshots |

It finds repositories, monorepos, nested projects and Git worktrees by itself,
in the usual folders and on other built-in drives. An old release build is
recommended even in a project you work on every day.
[What counts as proof, for each of these](docs/detection.md)

## What it will not do

- **Recommend on a guess.** A folder called `build` proves nothing, and neither
  does its age. Without evidence, a finding is up for review and never selected
  with the others.
- **Touch your work.** Source, anything Git tracks, credentials, `.env` files and
  local databases stay. One of them inside a build folder keeps the folder.
- **Remove what agents know.** Worktrees, branches, uncommitted changes,
  conversations, memories, prompts, skills, settings and checkpoints are never
  offered. That an agent wrote a file says nothing about whether you need it.
- **Pull things out from under a running program.** A compiler, dev server or
  editor at work is noticed, and everything is checked again right before it
  moves.
- **Overwrite.** Restoring never replaces something newer.
- **Pretend.** Quarantine is on the same drive, so what is held and what was
  freed are two numbers. A scan that could not see everything says so.

[The safety model](docs/safety.md) · [Privacy](docs/privacy.md)

## Install

On macOS with [Homebrew](https://github.com/acltabontabon/homebrew-tap):

```sh
brew install --cask acltabontabon/tap/scuttle
```

Or download it:

| System | File |
| --- | --- |
| macOS 11 or later, Apple silicon | [`macos-apple-silicon.dmg`](https://github.com/acltabontabon/scuttle/releases/latest) |
| macOS 10.15 or later, Intel | [`macos-intel.dmg`](https://github.com/acltabontabon/scuttle/releases/latest) |
| Windows 10 or 11, 64-bit | [`windows-x64-setup.exe`](https://github.com/acltabontabon/scuttle/releases/latest) |

The macOS builds are not notarized and the Windows installer is not signed, so
your system will warn you the first time.
[What to do then](docs/installing.md). Linux is not supported yet.

## Command line

The same engine and the same rules, without a window:

```sh
scuttle scan                        # look, and keep the result
scuttle projects                    # what each project takes up
scuttle inspect harbour-lights      # one of them, with the evidence
scuttle clean --dry-run             # what would move
scuttle clean --recommended         # move it to quarantine, after a yes
scuttle restore e5428168            # and back
```

Reading commands take `--json`. A cleanup asks at the terminal and has no flag
that skips the question; permanent removal is left to the application.
[Reference, and how to put `scuttle` on your path](docs/cli.md)

## Build it yourself

Rust 1.97 or later and Node 22.22.2+, 24.15+ or 26+:

```sh
git clone https://github.com/acltabontabon/scuttle
cd scuttle
npm ci
npm run app:dev
```

`npm run check` runs every check there is. The
[development guide](docs/development.md) has the prerequisites for each system
and the workbench for the interface.

| | |
| --- | --- |
| How it is made | [Architecture](docs/architecture.md) · [Safety model](docs/safety.md) · [Detection](docs/detection.md) · [Brand](brand/README.md) |
| Changing it | [Development](docs/development.md) · [Writing a detector](docs/writing-a-detector.md) |
| Shipping it | [Packaging](docs/packaging.md) · [Releasing](docs/releasing.md) · [Updates](docs/updates.md) · [Website](docs/website.md) · [Why no Docker image](docs/docker.md) |

## Contributing

Detectors for build tools Scuttle does not know yet, and protection for software
it has not met, are the most useful things to add. Start with
[CONTRIBUTING.md](CONTRIBUTING.md). Please report security problems as
[SECURITY.md](SECURITY.md) describes.

Scuttle is free. If it helped, you can
[buy me a coffee](https://ko-fi.com/aclt_attic).

## License

[Apache 2.0](LICENSE)
