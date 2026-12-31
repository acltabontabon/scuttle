//! JavaScript and TypeScript: bundler output, tool caches, installed packages.
//!
//! `dist` and `build` are ordinary words, so neither is ever believed by name.
//! A folder counts as built only when the project uses the tool that builds it
//! *and* the folder has the shape that tool leaves behind.

use std::path::{Path, PathBuf};

use super::{Look, Place, Unit};
use crate::evidence::EvidenceKind;
use crate::model::{Category, Cleanup};

const ID: &str = "web";
const BUILDERS: &[&str] = &[
    "node",
    "bun",
    "deno",
    "npm",
    "pnpm",
    "yarn",
    "next",
    "vite",
    "vitest",
    "nuxt",
    "nuxi",
    "nitropack",
    "webpack",
    "parcel",
    "turbo",
    "cli",
    "react-scripts",
    "astro",
    "react-router",
    "remix",
    "rollup",
    "esbuild",
    "tsup",
    "tsc",
    "jest",
    "playwright",
    "cypress",
    "storybook",
    "metro",
    "expo",
    "wrangler",
];
/// Packages are only worth fetching again for a project nobody has opened in a
/// while, whatever the setting for builds is.
const PACKAGES_SETTLE_DAYS: u32 = 30;

struct Package {
    json: serde_json::Value,
    manifest: PathBuf,
}

impl Package {
    fn uses(&self, name: &str) -> bool {
        ["dependencies", "devDependencies", "peerDependencies"]
            .iter()
            .any(|group| self.json.get(group).and_then(|g| g.get(name)).is_some())
    }
}

pub fn recognise(place: &Place, look: &Look<'_>) -> Vec<Unit> {
    let Some(manifest) = place.file("package.json") else {
        return Vec::new();
    };
    let manifest = place.root.join(manifest);
    let Some(json) = look.json(&manifest).filter(|j| j.is_object()) else {
        return Vec::new();
    };
    let package = Package { json, manifest };
    let mut units = Vec::new();
    frameworks(place, &package, look, &mut units);
    bundles(place, &package, look, &mut units);
    caches(place, &package, look, &mut units);
    reports(place, &package, look, &mut units);
    units.extend(installed(place, &package, look));
    units
}

fn unit(
    id: &str,
    label: &str,
    base: PathBuf,
    tool: &str,
    proof: &str,
    package: &Package,
    look: &Look<'_>,
) -> Unit {
    Unit::new(ID, id, label, base, look)
        .built_by(BUILDERS)
        .proven_by(package.manifest.clone())
        .because(EvidenceKind::GeneratedBy {
            tool: tool.into(),
            proof: proof.into(),
        })
        .because(EvidenceKind::RebuildableFrom {
            source: "package.json".into(),
        })
}

/// Folders a framework owns outright and recreates from nothing.
fn frameworks(place: &Place, package: &Package, look: &Look<'_>, units: &mut Vec<Unit>) {
    if let (Some(dir), true) = (place.dir(".next"), package.uses("next")) {
        let base = place.root.join(dir);
        let inside = Place::read(&base).unwrap_or_default();
        let built =
            inside.file("BUILD_ID").is_some() || inside.file("build-manifest.json").is_some();
        let known = built
            || inside.dir("server").is_some()
            || inside.dir("static").is_some()
            || inside.dir("dev").is_some();
        if known {
            let tree = look.tree(&base);
            units.push(
                unit(
                    "next",
                    "Next.js build",
                    base.clone(),
                    "Next.js",
                    "its build manifest is inside",
                    package,
                    look,
                )
                .costs(
                    Cleanup::Rebuild,
                    "The next `next build` or `next dev` starts without a cache.",
                ),
            );
            if inside.dir("cache").is_some() && !look.is_settled(tree.total()) {
                units.push(
                    unit(
                        "next-cache",
                        "Next.js build cache",
                        base.join("cache"),
                        "Next.js",
                        "it is the cache inside a Next.js build",
                        package,
                        look,
                    )
                    .inside(&base)
                    .costs(Cleanup::Cache, "The next build takes longer once."),
                );
            }
        }
    }
    struct Owned {
        dir: &'static str,
        needs: &'static [&'static str],
        any_of: &'static [&'static str],
        tool: &'static str,
        label: &'static str,
        proof: &'static str,
    }
    for owned in [
        Owned {
            dir: ".nuxt",
            needs: &["nuxt", "nuxt3", "nuxi"],
            any_of: &["nuxt.d.ts", "nuxt.json", "tsconfig.json", "dist"],
            tool: "Nuxt",
            label: "Nuxt working files",
            proof: "Nuxt generates this folder from the project on every start",
        },
        Owned {
            dir: ".output",
            needs: &[
                "nuxt",
                "nitropack",
                "nitro",
                "@tanstack/react-start",
                "@solidjs/start",
            ],
            any_of: &["nitro.json"],
            tool: "Nitro",
            label: "Server build",
            proof: "its build record is inside",
        },
        Owned {
            dir: ".svelte-kit",
            needs: &["@sveltejs/kit"],
            any_of: &["generated", "ambient.d.ts", "tsconfig.json"],
            tool: "SvelteKit",
            label: "SvelteKit working files",
            proof: "SvelteKit generates this folder from the project",
        },
    ] {
        let Some(dir) = place.dir(owned.dir) else {
            continue;
        };
        if !owned.needs.iter().any(|n| package.uses(n)) {
            continue;
        }
        let base = place.root.join(dir);
        let inside = Place::read(&base).unwrap_or_default();
        if !owned
            .any_of
            .iter()
            .any(|n| inside.file(n).is_some() || inside.dir(n).is_some())
        {
            continue;
        }
        units.push(
            unit(
                owned.dir,
                owned.label,
                base,
                owned.tool,
                owned.proof,
                package,
                look,
            )
            .costs(
                Cleanup::Rebuild,
                "It is written again the next time the project is started or built.",
            ),
        );
    }
}

/// `dist`, `build`, `out`: believed only with a tool and a shape to match.
fn bundles(place: &Place, package: &Package, look: &Look<'_>, units: &mut Vec<Unit>) {
    for name in ["dist", "build", "out", "storybook-static"] {
        let Some(dir) = place.dir(name) else {
            continue;
        };
        let base = place.root.join(dir);
        let Some(inside) = Place::read(&base) else {
            continue;
        };
        let Some((tool, proof)) = made_by(name, place, &inside, &base, package, look) else {
            continue;
        };
        let strangers = strangers_in(&inside, place);
        if !strangers.is_empty() {
            // Somebody keeps something here. Not a build folder any more, as
            // far as Scuttle is concerned.
            continue;
        }
        units.push(
            unit(
                name,
                if name == "storybook-static" {
                    "Storybook build"
                } else {
                    "Built site or package"
                },
                base,
                tool,
                proof,
                package,
                look,
            )
            .costs(
                Cleanup::Rebuild,
                "Run the project's build again before you deploy or publish it.",
            ),
        );
    }
}

fn made_by(
    name: &str,
    place: &Place,
    inside: &Place,
    base: &Path,
    package: &Package,
    look: &Look<'_>,
) -> Option<(&'static str, &'static str)> {
    if name == "storybook-static" {
        return (inside.file("iframe.html").is_some() && inside.file("index.json").is_some())
            .then_some(("Storybook", "it has Storybook's page and index"));
    }
    if name == "out" && inside.dir("_next").is_some() && package.uses("next") {
        return Some(("Next.js", "it is a static export with Next.js assets"));
    }
    if inside.file("asset-manifest.json").is_some()
        && inside.dir("static").is_some()
        && package.uses("react-scripts")
    {
        return Some(("Create React App", "its asset manifest is inside"));
    }
    if package.uses("vite") || package.uses("astro") {
        let assets = inside
            .dir("assets")
            .or_else(|| inside.dir("_astro"))
            .and_then(|d| Place::read(&base.join(d)));
        let hashed = assets.is_some_and(|a| {
            let result = a.files().any(is_hashed_asset);
            result
        });
        if hashed && inside.file("index.html").is_some() {
            return Some(("Vite", "every script in it carries Vite's content hash"));
        }
    }
    if name == "build" && inside.dir("client").is_some() && package.uses("@react-router/dev") {
        return Some(("React Router", "it has the client and server halves"));
    }
    // A package compiled file by file: each script has a source beside it.
    let config = place
        .first_file(&["tsconfig.build.json", "tsconfig.json"])
        .and_then(|f| look.text(&place.root.join(f)))
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&without_comments(&text)).ok());
    let configured = config
        .as_ref()
        .and_then(|c| c.pointer("/compilerOptions/outDir")?.as_str())
        .is_some_and(|out| out.trim_start_matches("./").trim_end_matches('/') == name);
    let bundled = ["tsup", "tsdown", "unbuild", "rollup", "esbuild", "@swc/cli"]
        .iter()
        .any(|tool| package.uses(tool));
    if (configured || bundled) && compiled_from_source(place, inside) {
        return Some(if configured {
            (
                "TypeScript",
                "tsconfig.json sends its output here, and the sources match",
            )
        } else {
            (
                "the project's bundler",
                "each script in it has a source file",
            )
        });
    }
    None
}

/// `index-B7x_9kQ2.js`: a name with eight or more hash characters at the end.
fn is_hashed_asset(name: &str) -> bool {
    let Some((stem, "js" | "css" | "mjs")) = name.rsplit_once('.') else {
        return false;
    };
    stem.len() > 9
        && stem.is_char_boundary(stem.len() - 8)
        && matches!(stem.as_bytes()[stem.len() - 9], b'-' | b'.')
        && stem[stem.len() - 8..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn compiled_from_source(place: &Place, inside: &Place) -> bool {
    let source = place
        .dir("src")
        .and_then(|d| Place::read(&place.root.join(d)))
        .unwrap_or_else(|| place.clone());
    let mut scripts = 0;
    for name in inside.files() {
        let Some((stem, "js" | "mjs" | "cjs")) = name.rsplit_once('.') else {
            continue;
        };
        scripts += 1;
        if stem.starts_with("chunk-") {
            continue;
        }
        if !["ts", "tsx", "mts", "cts", "js", "jsx"]
            .iter()
            .any(|ext| source.file(&format!("{stem}.{ext}")).is_some())
        {
            return false;
        }
    }
    scripts > 0
}

/// Things in a build folder that a build would not put there. Files copied
/// from `public` or `static` are not strangers.
fn strangers_in(inside: &Place, place: &Place) -> Vec<String> {
    const WEB: [&str; 34] = [
        "html",
        "js",
        "mjs",
        "cjs",
        "css",
        "map",
        "json",
        "ts",
        "mts",
        "cts",
        "txt",
        "ico",
        "svg",
        "png",
        "jpg",
        "jpeg",
        "webp",
        "avif",
        "gif",
        "woff",
        "woff2",
        "ttf",
        "xml",
        "webmanifest",
        "wasm",
        "br",
        "gz",
        "tsbuildinfo",
        "md",
        "node",
        "proto",
        "graphql",
        "sql",
        "d",
    ];
    let public: Vec<Place> = ["public", "static"]
        .iter()
        .filter_map(|d| Place::read(&place.root.join(place.dir(d)?)))
        .collect();
    inside
        .files()
        .filter(|name| {
            let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase());
            let web = match ext {
                Some(ext) => WEB.contains(&ext.as_str()),
                None => matches!(
                    *name,
                    "LICENSE" | "CNAME" | "_redirects" | "_headers" | "_routes"
                ),
            };
            !(web || public.iter().any(|p| p.file(name).is_some()))
        })
        .map(str::to_string)
        .collect()
}

/// Folders that only make a tool faster.
fn caches(place: &Place, package: &Package, look: &Look<'_>, units: &mut Vec<Unit>) {
    let mut add = |id: &str, label: &str, base: PathBuf, tool: &str, proof: &str| {
        units.push(
            unit(id, label, base, tool, proof, package, look)
                .category(Category::DevCaches)
                .costs(
                    Cleanup::Cache,
                    format!("{tool} takes longer once, then fills it again."),
                ),
        );
    };
    if let Some(dir) = place.dir(".turbo") {
        let cache = place.root.join(dir).join("cache");
        if place.file("turbo.json").is_some() && has(&cache, |n| n.ends_with(".tar.zst")) {
            add(
                "turbo",
                "Turborepo cache",
                cache,
                "Turborepo",
                "it is full of Turborepo's archives",
            );
        }
    }
    if let (Some(dir), true) = (place.dir(".parcel-cache"), package.uses("parcel")) {
        let cache = place.root.join(dir);
        if has(&cache, |n| n == "data.mdb" || n.contains("RequestGraph")) {
            add(
                "parcel",
                "Parcel cache",
                cache,
                "Parcel",
                "Parcel's cache database is inside",
            );
        }
    }
    if let (Some(dir), Some(_)) = (place.dir(".angular"), place.file("angular.json")) {
        let cache = place.root.join(dir).join("cache");
        if super::git::real_dir(&cache) {
            add(
                "angular",
                "Angular cache",
                cache,
                "Angular",
                "`ng cache` keeps its files here",
            );
        }
    }
    let modules = place.root.join("node_modules");
    if place.dir("node_modules").is_some() {
        let vite = modules.join(".vite");
        if super::git::real_file(&vite.join("deps/_metadata.json")) {
            add(
                "vite",
                "Vite cache",
                vite,
                "Vite",
                "its record of prepared dependencies is inside",
            );
        }
        let shared = modules.join(".cache");
        if super::git::real_dir(&shared) {
            add(
                "tool-cache",
                "Tool caches in node_modules",
                shared,
                "The project's tools",
                "`node_modules/.cache` is where JavaScript tools agree to keep caches",
            );
        }
    }
}

/// What a test run writes about itself.
fn reports(place: &Place, package: &Package, look: &Look<'_>, units: &mut Vec<Unit>) {
    let mut add = |id: &str, label: &str, base: PathBuf, tool: &str, proof: &str| {
        units.push(
            unit(id, label, base, tool, proof, package, look)
                .costs(Cleanup::Obsolete, "The next test run writes a new one."),
        );
    };
    if let Some(dir) = place.dir("coverage") {
        let base = place.root.join(dir);
        if has(&base, |n| {
            matches!(
                n,
                "lcov.info" | "coverage-final.json" | "clover.xml" | "coverage-summary.json"
            )
        }) {
            add(
                "coverage",
                "Coverage report",
                base,
                "The test runner",
                "its coverage data is inside",
            );
        }
    }
    if let Some(dir) = place.dir("test-results") {
        let base = place.root.join(dir);
        if has(&base, |n| n == ".last-run.json") {
            add(
                "test-results",
                "Playwright recordings and traces",
                base,
                "Playwright",
                "its record of the last run is inside",
            );
        }
    }
    if let (Some(dir), true) = (
        place.dir("playwright-report"),
        package.uses("@playwright/test"),
    ) {
        let base = place.root.join(dir);
        if has(&base, |n| n == "index.html") {
            add(
                "playwright-report",
                "Playwright report",
                base,
                "Playwright",
                "it is an HTML report",
            );
        }
    }
}

fn has(dir: &Path, wanted: impl Fn(&str) -> bool) -> bool {
    Place::read(dir).is_some_and(|inside| {
        let result = inside.files().chain(inside.dirs()).any(wanted);
        result
    })
}

const LOCKFILES: [(&str, &str, &str); 6] = [
    ("pnpm-lock.yaml", "pnpm", "pnpm install"),
    ("yarn.lock", "Yarn", "yarn install"),
    ("bun.lock", "Bun", "bun install"),
    ("bun.lockb", "Bun", "bun install"),
    ("package-lock.json", "npm", "npm ci"),
    ("npm-shrinkwrap.json", "npm", "npm ci"),
];

fn installed(place: &Place, package: &Package, look: &Look<'_>) -> Option<Unit> {
    let base = place.root.join(place.dir("node_modules")?);
    let inside = Place::read(&base)?;
    let marker = [
        ".package-lock.json",
        ".modules.yaml",
        ".yarn-state.yml",
        ".yarn-integrity",
        ".bun-tag",
    ]
    .iter()
    .find_map(|m| inside.file(m));
    let lock = LOCKFILES
        .iter()
        .find_map(|(file, tool, command)| Some((place.file(file)?, *tool, *command)));
    let (tool, command) = lock.map_or(("npm", "npm install"), |(_, tool, command)| (tool, command));
    // Without the installer's own record this is only a folder of packages.
    // Bun leaves none, but its lockfile says who was here.
    if marker.is_none() && tool != "Bun" {
        return None;
    }

    let mut unit = Unit::new(ID, "packages", "Installed packages", base.clone(), look)
        .category(Category::DevCaches)
        .built_by(BUILDERS)
        .made_of_packages()
        .proven_by(package.manifest.clone())
        .because(EvidenceKind::GeneratedBy {
            tool: tool.into(),
            proof: "its record of what it installed is inside".into(),
        })
        .because(EvidenceKind::NeedsDownload {
            what: "every package".into(),
        })
        .costs(
            Cleanup::Download,
            format!("Run `{command}` before working on this project again."),
        )
        .needed_until_quiet_for(look.stale_days.max(PACKAGES_SETTLE_DAYS));
    match lock {
        Some((file, ..)) => {
            let path = place.root.join(file);
            if let Some(host) = look.text(&path).and_then(|text| private_source(&text)) {
                unit = unit.because(EvidenceKind::MayNotDownload {
                    why: format!("some packages come from {host}"),
                });
            }
            unit = unit.proven_by(path).because(EvidenceKind::RebuildableFrom {
                source: file.to_string(),
            });
        }
        None => {
            unit = unit.because(EvidenceKind::MayNotDownload {
                why: "there is no lockfile, so the versions may differ".into(),
            });
        }
    }
    // Somebody editing a package in place leaves it newer than the install.
    if let Some(at) = marker.and_then(|m| look.modified(&base.join(m))) {
        let tree = look.tree(&base);
        let edited: Vec<String> = tree
            .children("")
            .filter(|(name, totals)| {
                !name.starts_with('.') && totals.newest_unix.is_some_and(|t| t > at + 600)
            })
            .map(|(name, _)| name.to_string())
            .collect();
        if !edited.is_empty() {
            unit = unit.because(EvidenceKind::MayNotDownload {
                why: format!("{} changed after it was installed", super::some_of(&edited)),
            });
        }
    }
    Some(unit)
}

/// A host in a lockfile that is not one of the public registries.
fn private_source(lock: &str) -> Option<String> {
    const PUBLIC: [&str; 6] = [
        "registry.npmjs.org",
        "registry.yarnpkg.com",
        "registry.npmmirror.com",
        "codeload.github.com",
        "npm.jsr.io",
        "github.com",
    ];
    for line in lock.lines() {
        let line = line.trim_start();
        // `"resolved": "…"` (npm), `resolved "…"` (Yarn), `tarball: …` (pnpm).
        if !(line.starts_with("\"resolved\"")
            || line.starts_with("resolved ")
            || line.contains("tarball:"))
        {
            continue;
        }
        let Some((_, rest)) = line.split_once("://") else {
            continue;
        };
        // `user:token@host:port`. Only the host is ever repeated anywhere.
        let authority = rest.split(['/', '"', '?', ' ']).next().unwrap_or(rest);
        let host = authority.rsplit('@').next().unwrap_or(authority);
        let host = host.split(':').next().unwrap_or(host);
        if !host.is_empty() && !PUBLIC.contains(&host) {
            return Some(host.to_string());
        }
    }
    None
}

/// `tsconfig.json` allows comments and trailing commas; JSON does not.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        if quoted {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == '"' {
                quoted = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                quoted = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                for skipped in chars.by_ref() {
                    if skipped == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut before = ' ';
                for skipped in chars.by_ref() {
                    if before == '*' && skipped == '/' {
                        break;
                    }
                    before = skipped;
                }
            }
            (']' | '}', _) => {
                let kept = out.trim_end().len();
                if out[..kept].ends_with(',') {
                    out.truncate(kept - 1);
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_with_comments_and_trailing_commas_is_still_read() {
        let text = r#"{
            // where it goes
            "compilerOptions": { "outDir": "./dist", /* "outDir": "x" */ "paths": {"a//b": ["c"],}, },
        }"#;
        let value: serde_json::Value = serde_json::from_str(&without_comments(text)).unwrap();
        assert_eq!(value.pointer("/compilerOptions/outDir").unwrap(), "./dist");
        assert!(value.pointer("/compilerOptions/paths/a~1~1b").is_some());
    }

    #[test]
    fn only_a_content_hash_counts_as_one() {
        assert!(is_hashed_asset("index-B7x_9kQ2.js"));
        assert!(is_hashed_asset("index-DiwrgTda.css"));
        assert!(!is_hashed_asset("index.js"));
        assert!(!is_hashed_asset("holiday-plans-final.pdf"));
        assert!(!is_hashed_asset("jquery.min.js"));
    }

    #[test]
    fn a_private_registry_is_noticed_and_credentials_in_its_address_are_not_repeated() {
        assert_eq!(
            private_source("  \"resolved\": \"https://registry.npmjs.org/a/-/a-1.0.0.tgz\","),
            None
        );
        assert_eq!(
            private_source("  resolved \"https://user:secret@npm.corp.example/a.tgz\"").as_deref(),
            Some("npm.corp.example")
        );
    }
}
