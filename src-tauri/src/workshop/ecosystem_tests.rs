//! One small project for each of the tools met less often.
//!
//! [`super::tests`] looks closely at the common ones. This makes sure none of
//! the others is taken on trust: each has to be found by what only it leaves
//! behind, has to leave alone what lies beside that, and has to vanish from the
//! findings when exactly the proof is missing, however much the folder still
//! looks the part.

use std::fs;

use super::places_tests::{npm, untouched};
use super::tests::*;
use crate::model::Category;

const DAYS: i64 = 60;

/// A project in `Code/it`. In file contents, `{here}` is where that is.
struct Case {
    label: &'static str,
    files: &'static [(&'static str, &'static str)],
    goes: &'static [&'static str],
    stays: &'static [&'static str],
    /// Without this nothing says whose the rest is.
    proof: &'static str,
    recommended: bool,
}

const CASES: &[Case] = &[
    Case {
        label: "Nuxt working files",
        files: &[
            ("package.json", r#"{"dependencies":{"nuxt":"^4"}}"#),
            (".nuxt/nuxt.d.ts", ""),
        ],
        goes: &[".nuxt/cache/server.mjs"],
        stays: &["components/Hero.vue", "public/hero.png"],
        proof: ".nuxt/nuxt.d.ts",
        recommended: true,
    },
    Case {
        label: "Server build",
        files: &[
            ("package.json", r#"{"devDependencies":{"nitropack":"^2"}}"#),
            (".output/nitro.json", "{}"),
        ],
        goes: &[".output/server/index.mjs"],
        stays: &["server/api/hello.ts"],
        proof: ".output/nitro.json",
        recommended: true,
    },
    Case {
        label: "SvelteKit working files",
        files: &[
            (
                "package.json",
                r#"{"devDependencies":{"@sveltejs/kit":"^3"}}"#,
            ),
            (".svelte-kit/ambient.d.ts", ""),
        ],
        goes: &[".svelte-kit/output/client/app.js"],
        stays: &["src/routes/page.svelte"],
        proof: ".svelte-kit/ambient.d.ts",
        recommended: true,
    },
    Case {
        label: "Storybook build",
        files: &[
            ("package.json", r#"{"devDependencies":{"storybook":"^10"}}"#),
            ("storybook-static/iframe.html", ""),
            ("storybook-static/index.json", "{}"),
        ],
        goes: &["storybook-static/assets/Button-1a2b.js"],
        stays: &["stories/Button.stories.ts"],
        proof: "storybook-static/index.json",
        recommended: true,
    },
    Case {
        label: "Test results",
        files: &[
            ("App.sln", ""),
            ("Tests/Tests.csproj", "<Project/>"),
            ("Tests/TestResults/run.trx", "<TestRun/>"),
        ],
        goes: &["Tests/TestResults/1a2b/coverage.xml"],
        stays: &["Tests/Snapshots/expected.png"],
        proof: "Tests/TestResults/run.trx",
        recommended: true,
    },
    Case {
        label: "Godot import cache",
        files: &[
            ("project.godot", "config_version=4\n"),
            (".import/moth.png-1a.md5", "x"),
        ],
        goes: &[".import/moth.png-1a.s3tc"],
        stays: &["art/moth.png", "export/moth.pck"],
        proof: ".import/moth.png-1a.md5",
        recommended: true,
    },
    Case {
        label: "Script build files",
        files: &[(
            "ProjectSettings/ProjectVersion.txt",
            "m_EditorVersion: 6000.3.1f1\n",
        )],
        goes: &["obj/Debug/Assembly-CSharp.dll"],
        stays: &["Assets/Hero.png", "Builds/Mac/Game.app/Contents/game"],
        proof: "ProjectSettings/ProjectVersion.txt",
        recommended: true,
    },
    Case {
        label: "Gradle project cache",
        files: &[
            ("build.gradle.kts", ""),
            ("settings.gradle.kts", ""),
            (".gradle/9.2/fileHashes/fileHashes.bin", "x"),
        ],
        goes: &[".gradle/9.2/executionHistory/executionHistory.bin"],
        stays: &["gradle/wrapper/gradle-wrapper.jar"],
        proof: ".gradle/9.2/fileHashes",
        recommended: true,
    },
    Case {
        label: "Kotlin compiler sessions",
        files: &[
            ("build.gradle.kts", ""),
            (".kotlin/sessions/kotlin-compiler-1.salive", "x"),
        ],
        goes: &[".kotlin/errors/errors-1.log"],
        stays: &["src/main/resources/map.bin"],
        proof: ".kotlin/sessions",
        recommended: true,
    },
    Case {
        label: "Meson build in out",
        files: &[
            ("meson.build", "project('engine', 'c')\n"),
            ("out/build.ninja", ""),
            ("out/meson-private/coredata.dat", "x"),
            (
                "out/meson-info/meson-info.json",
                r#"{"directories":{"source":"{here}"}}"#,
            ),
        ],
        goes: &["out/libengine.a"],
        stays: &["build/render-final.exr", "assets/sound.wav"],
        proof: "out/meson-private/coredata.dat",
        recommended: true,
    },
    Case {
        label: "Visual C++ intermediate files",
        files: &[
            ("Engine.vcxproj", "<Project/>"),
            ("x64/Debug/Engine.tlog/CL.command.1.tlog", "x"),
        ],
        goes: &["x64/Debug/main.obj"],
        // Without its build log this is just a folder with a program in it.
        stays: &["x64/Release/Engine.exe"],
        proof: "x64/Debug/Engine.tlog",
        recommended: true,
    },
    Case {
        label: "IntelliSense cache",
        files: &[("Engine.sln", "")],
        goes: &[".vs/Engine/v17/ipch/AutoPCH/1a2b/main.ipch"],
        // Which windows were open, and where.
        stays: &[".vs/Engine/v17/.suo"],
        proof: "Engine.sln",
        recommended: true,
    },
    Case {
        label: "Swift package build",
        files: &[
            ("Package.swift", "// swift-tools-version: 6.2\n"),
            (".build/workspace-state.json", "{}"),
        ],
        goes: &[".build/debug/App.build/main.swift.o"],
        stays: &[".build/checkouts/Library/Sources/Library.swift"],
        proof: ".build/workspace-state.json",
        recommended: true,
    },
    Case {
        label: "CocoaPods packages",
        files: &[
            ("Podfile", ""),
            ("Podfile.lock", "PODS:\n"),
            ("Pods/Manifest.lock", "PODS:\n"),
            ("App.xcodeproj/project.pbxproj", ""),
        ],
        goes: &["Pods/Alamofire/Source/Session.swift"],
        stays: &["App/Assets.xcassets/hero.png"],
        proof: "Pods/Manifest.lock",
        recommended: true,
    },
    Case {
        label: "Python packaging files",
        files: &[
            ("pyproject.toml", "[project]\nname = \"it\"\n"),
            ("build/bdist.macosx-14.0-arm64/note", "x"),
        ],
        goes: &["build/temp.macosx-14.0-arm64/fast.o"],
        // Not one of the folders packaging makes.
        stays: &["build/figures/chart.png"],
        proof: "build/bdist.macosx-14.0-arm64",
        recommended: true,
    },
    Case {
        label: "Finished Python packages",
        files: &[("pyproject.toml", "[project]\nname = \"it\"\n")],
        goes: &["dist/it-1.0-py3-none-any.whl"],
        stays: &["dist/poster.pdf"],
        proof: "pyproject.toml",
        // Perhaps the only copy of what was released.
        recommended: false,
    },
];

impl Case {
    fn build(&self) -> World {
        let w = World::new();
        let here = w.at("Code/it").to_str().unwrap().replace('\\', "/");
        for (rel, contents) in self.files {
            let contents = contents.replace("{here}", &here);
            w.file(&format!("Code/it/{rel}"), DAYS, &contents);
        }
        for rel in self.goes.iter().chain(self.stays) {
            w.piece(&format!("Code/it/{rel}"), DAYS);
        }
        w
    }
}

#[test]
fn every_tool_is_known_by_what_only_it_leaves_behind() {
    for case in CASES {
        let w = case.build();
        let found = w.scan();
        let finding = found
            .iter()
            .find(|c| label(c) == case.label)
            .unwrap_or_else(|| panic!("no {:?} among {:?}", case.label, labels(&found)));
        for rel in case.goes {
            let path = w.at(&format!("Code/it/{rel}"));
            assert!(
                finding.moving_paths().iter().any(|m| path.starts_with(m)),
                "{:?} leaves {rel} behind",
                case.label
            );
        }
        let stays: Vec<String> = case.stays.iter().map(|s| format!("Code/it/{s}")).collect();
        let stays: Vec<&str> = stays.iter().map(String::as_str).collect();
        untouched(&w, &found, &stays);
        assert_eq!(suggested(finding), case.recommended, "{:?}", case.label);
        assert!(finding.details.cost.is_some(), "{:?}", case.label);
        w.gate(finding)
            .unwrap_or_else(|e| panic!("{:?} is refused: {e}", case.label));

        let proof = w.at(&format!("Code/it/{}", case.proof));
        if proof.is_dir() {
            fs::remove_dir_all(&proof).unwrap();
        } else {
            fs::remove_file(&proof).unwrap();
        }
        let without = w.scan();
        assert!(
            !without.iter().any(|c| label(c) == case.label),
            "{:?} is believed without {}",
            case.label,
            case.proof
        );
        assert!(
            w.gate(finding).is_err(),
            "{:?} would still move without {}",
            case.label,
            case.proof
        );
    }
}

#[test]
fn what_cargo_makes_on_request_is_told_apart_from_the_build_in_use() {
    let w = World::new();
    w.rust("Code/app", 0);
    w.profile("Code/app/target/debug", 0);
    w.piece("Code/app/target/doc/app/index.html", DAYS);
    w.piece("Code/app/target/package/app-0.1.0.crate", DAYS);
    w.piece("Code/app/target/criterion/parse/base/raw.csv", DAYS);
    let found = w.scan();
    assert!(suggested(get(&found, "Generated documentation")));
    assert!(suggested(get(&found, "Packaged crates")));
    // Running them again gives new numbers, not the ones to compare with.
    assert!(!suggested(get(&found, "Benchmark results")));
    assert!(!suggested(get(&found, "Debug build")));
}

#[test]
fn a_site_in_the_making_can_give_up_the_cache_inside_its_build() {
    let w = World::new();
    w.file(
        "Code/site/package.json",
        0,
        r#"{"dependencies":{"next":"^16"}}"#,
    );
    w.file("Code/site/.next/BUILD_ID", 0, "x");
    w.piece("Code/site/.next/server/app.js", 0);
    w.piece("Code/site/.next/cache/webpack/0.pack", DAYS);
    let found = w.scan();
    let cache = get(&found, "Next.js build cache");
    assert_eq!(cache.path, w.at("Code/site/.next/cache"));
    assert!(suggested(cache));
    assert!(!suggested(get(&found, "Next.js build")));
}

#[cfg(target_os = "macos")]
#[test]
fn xcodes_shared_builds_are_filed_under_the_project_they_were_made_for() {
    let record = |project: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
             <key>WorkspacePath</key><string>{project}</string></dict></plist>\n"
        )
    };
    let shared = "Library/Developer/Xcode/DerivedData";
    let mut w = World::new();
    // Not among the folders to look through, as with a selection of one's own.
    w.h.options.roots = vec![w.at("Code")];
    let project = w.file("Code/notes/Notes.xcodeproj/project.pbxproj", 90, "");
    let project = project.parent().unwrap().to_str().unwrap().to_string();
    w.file(
        &format!("{shared}/Notes-abc/info.plist"),
        90,
        &record(&project),
    );
    w.piece(&format!("{shared}/Notes-abc/Build/Products/Notes.o"), 90);
    w.piece(&format!("{shared}/Notes-abc/Logs/Test/run.xcresult"), 90);
    w.piece(
        &format!("{shared}/Notes-abc/SourcePackages/checkouts/Lib/a.swift"),
        90,
    );
    w.file(
        &format!("{shared}/Gone-def/info.plist"),
        90,
        &record("/gone/Gone.xcodeproj"),
    );
    w.piece(&format!("{shared}/Gone-def/Index.noindex/x"), 90);
    // No record, so nobody can say what it is.
    w.piece(&format!("{shared}/Odd-ghi/Build/x.o"), 90);

    assert!(w.scan().is_empty(), "nobody asked about that folder");
    w.h.options.everywhere = true;
    let found = w.scan();
    assert_eq!(labels(&found), ["Xcode derived data"; 2]);
    let of = |name: &str| {
        found
            .iter()
            .find(|c| c.details.origin.as_ref().is_some_and(|o| o.name == name))
            .unwrap_or_else(|| panic!("nothing of {name}"))
    };
    assert_eq!(parts(of("notes")), ["Build"]);
    assert_eq!(parts(of("Gone")), ["Index.noindex"]);
    assert!(suggested(of("notes")) && suggested(of("Gone")));
}

#[test]
fn downloads_are_offered_by_the_layout_their_tool_gives_them() {
    let w = World::new();
    let nuget = if cfg!(windows) {
        w.data("NuGet")
    } else {
        ".local/share/NuGet".into()
    };
    let caches = [
        ("Yarn", w.cache("Yarn"), "v6", "mirror"),
        ("CocoaPods", w.cache("CocoaPods"), "Pods", "notes"),
        ("NuGet", nuget, "http-cache", "settings"),
        ("pip", w.cache("pip"), "http-v2", "notes"),
    ];
    for (_, root, known, other) in &caches {
        for n in 0..6 {
            w.piece(&format!("{root}/{known}/{n}/package"), 2);
        }
        w.piece(&format!("{root}/{other}/mine"), 2);
    }
    let found = w.places();
    for (tool, root, known, other) in &caches {
        let cache = found
            .iter()
            .find(|c| c.path == w.at(root) && label(c) == "Downloaded packages");
        // Windows has pip's folder elsewhere, which its own test covers.
        if cfg!(windows) && cache.is_none() {
            continue;
        }
        let cache = cache.unwrap_or_else(|| panic!("nothing of {tool}: {:?}", labels(&found)));
        assert_eq!(parts(cache), [*known], "{tool}");
        assert_eq!(cache.category, Category::DevCaches);
        assert!(!suggested(cache), "{tool} is in use, so it only says so");
        untouched(&w, &found, &[&format!("{root}/{other}/mine")]);
        w.gate(cache).unwrap();
    }
}

#[test]
fn programs_and_browsers_nobody_keeps_a_record_of_are_for_a_person_to_judge() {
    let w = World::new();
    let npm = npm(&w, 2);
    w.file(&format!("{npm}/_npx/1a2b/package.json"), 90, "{}");
    w.piece(&format!("{npm}/_npx/1a2b/node_modules/tool/cli.js"), 90);
    w.file(&format!("{npm}/_npx/3c4d/package.json"), 1, "{}");
    w.piece(&format!("{npm}/_npx/3c4d/node_modules/new/cli.js"), 1);
    let chrome = ".cache/puppeteer/chrome";
    w.piece(&format!("{chrome}/mac_arm-131.0.6778.204/chrome"), 90);
    w.piece(&format!("{chrome}/mac_arm-131.0.6778.85/chrome"), 90);
    w.piece(&format!("{chrome}/mac_arm-99.0.1.1/chrome"), 90);

    let found = w.places();
    let programs = get(&found, "Programs installed by npx");
    assert_eq!(parts(programs), ["1a2b"]);
    assert!(!suggested(programs));
    // 131 is newer than 99 and .204 newer than .85, whatever the alphabet says.
    let browsers = get(&found, "Older browsers");
    assert_eq!(
        parts(browsers),
        ["chrome/mac_arm-131.0.6778.85", "chrome/mac_arm-99.0.1.1"]
    );
    assert!(!suggested(browsers));
}
