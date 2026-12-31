# Writing a detector

A detector answers one question and produces **evidence** for its answer. It
does not decide how confident to be, how risky the finding is, what should
happen to it, or whether it may be shown at all. Those are computed centrally,
which is what stops a new detector from being able to do damage.

There are two places to add something:

- **A build tool, a package cache, a coding agent, a game launcher or engine**:
  write a [recognizer](#recognizers-builds-caches-games). It says what something
  is, and gets every safety question answered for free.
- **Anything else** (a kind of loose file, a kind of leftover): write a detector.

[What Scuttle looks for](detection.md) lists what exists, so start there.

## The trait

```rust
pub trait Detector: Send {
    fn id(&self) -> &'static str;
    fn category(&self) -> Category;

    /// What Scuttle tells the user it is doing. Must describe real work.
    fn rummaging_note(&self) -> &'static str;

    fn enabled(&self, ctx: &ScanContext) -> bool { true }

    /// Every entry in the shared walk. Cheap: no I/O.
    fn observe(&mut self, entry: &FileEntry, ctx: &ScanContext) {}

    /// Targeted lookups. Check `ctx.cancelled()` in any loop.
    fn probe(&mut self, ctx: &ScanContext, sink: &mut dyn CandidateSink) {}

    /// Deferred expensive work and emission.
    fn finish(&mut self, ctx: &ScanContext, sink: &mut dyn CandidateSink) {}
}
```

Most detectors implement `observe` + `finish` and consume the shared traversal.
**Do not walk the filesystem yourself** unless you genuinely need to look
somewhere specific — nine detectors each walking the disk is nine times the
I/O for the same answers. `probe` exists for the ones that do (known cache
locations, game library manifests).

`FileEntry::size` is what the file says; `FileEntry::on_disk` is what it takes
up. Compare and report the second. Files that are only in the cloud are left out
before a detector sees them.

Put anything expensive in `finish`: hashing, image decoding, grouping. By then
you know which candidates are actually worth the work.

## Emitting a finding

```rust
let finding = Finding::new("installers", Category::Installers, &entry, name)
    .risk(Risk::Low)
    .with(EvidenceKind::InstallerFormat { ext: "dmg".into() })
    .with(EvidenceKind::InstalledAppSupersedes { app: "Google Chrome".into() })
    .with(EvidenceKind::UntouchedFor { days: 184 })
    .saying("Google Chrome is already installed.\n\nThis arrived 184 days ago.");

sink.emit(finding);
```

`risk()` is your *starting position* — how much it would cost to be wrong about
this class of thing — not a conclusion. Evidence can only raise it.

There is no `.confidence()` and no `.action()`. There cannot be.

## Adding evidence kinds

If you need a signal that doesn't exist, add a variant to `EvidenceKind` and
handle it in `describe`. That match is exhaustive, so the compiler forces you
to decide three things:

- **The sentence.** What the user reads. Generated here, from structured data,
  never written into a UI string.
- **The weight.** Positive argues for cleanup, negative against. Be stingy:
  `UntouchedFor` is capped at 25 no matter how old a file is, because age is
  weak evidence and a file is not unnecessary for being old.
- **The risk floor.** Optional, and one-way. `SaveDataDetected` forces
  `Risk::High`, which routes the finding to inspect-only however confident
  everything else was.

Watch for observations that mean different things in different contexts.
"The app is installed" protects an application's cache and *condemns* its
installer, so those are two variants — `ApplicationInstalled` and
`InstalledAppSupersedes` — with opposite weights. Reusing one for both was a
real bug, caught by a test.

Put the signal in evidence, not in a `remark`. Remarks are for voice; evidence
is what gets tested, scored and shown as "why Scuttle noticed".

**What you say has to hold twice.** A finding can be moved days after the scan.
The gate checks by itself that a file or folder is what it was, but if your
evidence is about something elsewhere (an application that is gone, a newer copy
beside it), it has to be asked again right before the move. `safety/claims.rs`
does that for what exists; add yours there.

## Being conservative

A few patterns worth copying:

**A name is not evidence.** A directory called `target`, `build` or `dist`
proves nothing — there are photographers with a folder called `build`. Look for
what only the tool leaves behind.

**Back off when someone is using it.** If the owning process is running, or the
project was touched recently, say so as evidence and let the arithmetic do the
rest.

**"Could not tell" is not "no".** `ctx.process_running()` returns
`Option<bool>`. `None` means the process list was unreadable. Emitting
`NoProcessUsingIt` in that case would be a lie — leave the evidence out. If
something could not be looked at, say so with `ctx.note_incomplete("…")`: the
screen shows it, and a partial look is never passed off as a complete one. If
you go to a fixed address in `probe`, ask `ctx.is_behind_a_link(&folder)` first.
It says so by itself, and a finding behind a link would be dropped anyway.

**Ask whose file it is.** A finding the user cannot act on is noise, however
true it is. Two copies of the same JAR in two versions of an IDE's plugin
folder are genuine duplicates and a useless thing to report: removing either
breaks the thing that put them there. Detectors about the user's own files
should skip `ctx.is_application_managed(path)`.

**An application is not a leftover.** Before offering anything that could be
part of a program — an executable, a folder under app data, anything large —
ask `ctx.installation_of(path, is_dir)`. An updater beside versioned folders,
a program beside its libraries, a `.app` bundle: these are applications,
whatever a registry says and whether or not they are running. The safety net
tags them regardless and they can never be suggested, but a detector that
emits them at all is wrong. The installers detector once did, and moved
Discord's own program: see "Applications are recognized by their shape" in
`docs/safety.md`. `NoProcessUsingIt` is shown but weighs nothing, for the
same reason.

**Do not reclassify something another detector explains.** A path with a cache
rule is a cache, even when that rule is switched off for this scan. Leaving
projects out once made the Go build cache reappear as an *application leftover* —
"go-build is not installed" — which is a worse answer delivered more
confidently. Check `ctx.cache_rule_owns(path)`.

**Say you don't know.** If attribution fails, `Category::Oddments` (shown as *Unclassified files*) with
`EvidenceKind::Unclassified` is a better answer than a confident guess. Scuttle
is allowed to shrug.

## Recognizers: builds, caches, games

A recognizer lives in `src-tauri/src/workshop/`. It gets a folder and returns the
**units** in it that a tool made. This is the one for Meson, slightly shortened:

```rust
fn meson(place: &Place, look: &Look<'_>) -> Option<Unit> {
    // What only Meson leaves behind, never what the folder is called.
    place.file("build.ninja")?;
    let private = place.root.join(place.dir("meson-private")?);
    git::real_file(&private.join("coredata.dat")).then_some(())?;
    let info = place.root.join(place.dir("meson-info")?).join("meson-info.json");
    let source = PathBuf::from(look.json(&info)?.pointer("/directories/source")?.as_str()?);

    let mut unit = Unit::new(ID, "meson", "Meson build", place.root.clone(), look)
        .built_by(BUILDERS)
        .proven_by(info)
        .because(EvidenceKind::GeneratedBy {
            tool: "Meson".into(),
            proof: "its record names the source it was made from".into(),
        })
        .because(EvidenceKind::RebuildableFrom {
            source: "meson.build".into(),
        })
        .costs(Cleanup::Rebuild, "Set the build up and compile again.");
    unit.owners = vec![source];
    Some(unit)
}
```

`Place` is a folder's own listing, read once. `look.text()` and `look.json()` read
small files with a limit and never through a link; `look.tree()` measures a
folder, once, however many ask.

What you say about a unit:

| | |
| --- | --- |
| `.only(parts)` | It is these pieces of the folder, and the folder stays |
| `.built_by(programs)` | While one of these works in the project, nothing moves |
| `.used_anywhere_by(programs)` | A shared store: while one of these works *anywhere* |
| `.proven_by(file)` | The identification rests on it; if it changes, look again |
| `.costs(kind, sentence)` | What happens next time, in words for a person |
| `.quiet_for(days)` | Wait at least this long |
| `.needed_until_quiet_for(days)` | Wait until the *project* is quiet: installed packages |
| `.made_of_packages()` | Other people's files: a certificate in there is test data |
| `.independent()` | Every piece stands on its own, so others may come and go |

What you do **not** do: decide by age, measure, look for tracked files, ask what
is running, or decide whether it is recommended. `check` does that for all of
them, and does it again, starting from your recognizer, right before a move. So
the same folder must give the same units with the same ids every time.

Do not run the tool, and do not pick single files out of a folder it manages
unless the tool documents that a missing one is made again. If it has its own
command for cleaning up and its store must not be touched from outside, say so
with `EvidenceKind::ForYouToDecide`: Scuttle then points it out and leaves it.

Add the module to the list in `workshop::recognise` (projects) or
`workshop::known` (places outside any project).

Then add a line to the table in `workshop/ecosystem_tests.rs`:

```rust
Case {
    label: "Meson build in out",
    files: &[
        ("meson.build", "project('engine', 'c')\n"),
        ("out/build.ninja", ""),
        ("out/meson-private/coredata.dat", "x"),
        ("out/meson-info/meson-info.json", r#"{"directories":{"source":"{here}"}}"#),
    ],
    goes: &["out/libengine.a"],
    stays: &["build/render-final.exr", "assets/sound.wav"],
    proof: "out/meson-private/coredata.dat",
    recommended: true,
},
```

That one entry checks that the build is found, that the move gate agrees, that
nothing in `stays` would go along, and that without `proof` it is neither found
nor movable any more. Anything subtler than that (a busy project, a tracked file,
half a build in use) belongs in `workshop/tests.rs` or `places_tests.rs`, whose
`World` makes projects with files of a given age and a Git history.

## Testing

`Harness` runs your detector through the *entire* pipeline — real files in a
temp directory, the real walker, the real safety net — so a test also proves
the walker reached the file and the net let it through.

```rust
#[test]
fn an_installer_for_an_installed_app_is_high_confidence_and_low_risk() {
    let h = Harness::with_apps(&[("Google Chrome", Some("com.google.Chrome"))]);
    let candidates = h.run(
        InstallerDetector::new(),
        vec![fixture_entry("Downloads/Google Chrome.dmg", 200, 220 * 1024 * 1024)],
    );
    let c = one(&candidates);
    assert_eq!(c.risk, Risk::Low);
    assert_eq!(c.confidence, Confidence::High);
    assert_eq!(c.recommended_action, RecommendedAction::Quarantine);
}
```

Write at least three tests:

1. It finds the thing.
2. It does **not** find the lookalike — the photographer's `build` folder, the
   same-size-but-different file, the app that is still installed.
3. It backs off appropriately — save data present, owner running, project
   active.

Use `platform::testing::FixedPlatform` (public API) so your tests don't depend
on what is installed on the machine running them.

## Dry run

`scuttle --dry-run` classifies everything and changes nothing:

```
Recommended: 14

  Google Chrome.dmg  (212 MB)  [installers]
    /Users/me/Downloads/Google Chrome.dmg
    confidence High · risk Low · found by installers
      ✓ A .dmg installer package
      ✓ Google Chrome is already installed
      ✓ Untouched for 184 days
      → Can be downloaded again

For you to review: 9
  ...
Protected, only pointed out: 3
  ...
Not a complete look. /Volumes/Archive/Code is not there right now.
12 places could not be read (12 not permitted, 0 gone, 0 unreadable).
184233 files looked at in 1210 ms. 26 findings. Nothing modified.
```

It also reports when the ground truth was unavailable — an unreadable process
list, or no installed applications discovered — because in that state leftovers
of applications cannot be told and you should know before you debug the wrong
thing.

## Registering it

Add it to `detectors::default_set`, and to `glance_set` as well if it never opens
a person's own files. A test fails if one that does ends up there.
