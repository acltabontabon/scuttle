/**
 * What a scan finds on a machine that has been worked on for a few weeks,
 * by one person and a handful of coding agents.
 *
 * Every sentence and shape here is copied from what the core really sends, so
 * a screen that looks right against this looks right against a real scan. The
 * names are made up.
 */

import { indexOf, totalsOf } from '@/features/cleanup/browse'
import type {
  Candidate,
  Category,
  CategorySummary,
  Details,
  Evidence,
  Findings,
  Group,
  Origin,
  Project,
} from '@/lib/types'
import { CATEGORY } from '@/visuals/categories'

const DAY = 86400
const MB = 1024 ** 2
const GB = 1024 ** 3
const now = Math.floor(Date.now() / 1000)
const HOME = '/Users/sam'

function reason(kind: string, summary: string, weight: number, risk_floor: Evidence['risk_floor'] = null): Evidence {
  return { kind: { kind }, summary, weight, negative: weight < 0, risk_floor }
}

const NO_DETAILS: Details = { label: null, origin: null, disk: null, cleanup: null, cost: null, parts: [] }

type Sketch = Partial<Omit<Candidate, 'details'>> &
  Pick<Candidate, 'id' | 'display_name'> & {
    details?: Partial<Details>
    /** Shorthand for the assessment and what goes with it. */
    level?: 'recommended' | 'review' | 'noticed' | 'protected'
  }

function candidate({ level = 'review', details, ...sketch }: Sketch): Candidate {
  const group = sketch.group ?? []
  const size = sketch.size ?? GB
  const base: Candidate = {
    id: sketch.id,
    display_name: sketch.display_name,
    detector: 'ghosts',
    category: 'ghosts',
    target_kind: 'directory',
    path: `${HOME}/Library/Application Support/${sketch.display_name}`,
    associated_app: null,
    size,
    group_bytes: group.length > 1 ? group.reduce((total, member) => total + member.size, 0) : size,
    confidence: level === 'recommended' ? 'high' : level === 'review' ? 'medium' : 'low',
    risk: level === 'recommended' ? 'low' : level === 'protected' ? 'protected' : 'moderate',
    recommended_action:
      level === 'recommended' ? 'quarantine' : level === 'review' ? 'review' : 'inspect_only',
    evidence: [],
    remark: null,
    modified_unix: now - 142 * DAY,
    accessed_unix: null,
    created_unix: null,
    group: [],
    fingerprint: { size: 0, modified_unix: null, is_dir: true, taken_ns: null },
    assessment: {
      impact: 'application_data',
      eligibility:
        level === 'recommended' ? 'suggested' : level === 'protected' ? 'blocked' : 'by_choice',
      cautions: [],
      blocked: null,
    },
    details: {
      ...NO_DETAILS,
      disk: { logical: size, allocated: size, reclaimable: size, partial: false },
      ...details,
    },
    within: null,
    kept_inside: [],
  }
  return { ...base, ...sketch }
}

// ---- projects ----------------------------------------------------------------

export const silakbo: Origin = {
  kind: 'project',
  name: 'silakbo',
  path: `${HOME}/Code/silakbo`,
  detail: 'Rust and Bevy project',
  active: true,
  last_active_unix: now - 3600,
}
const BY_CARGO = [
  reason('GENERATED_BY', "Made by Cargo: it carries Cargo's cache marker and build records", 55),
  reason('REBUILDABLE_FROM', 'Can be made again: Cargo.toml is still there', 25),
  reason('IGNORED_BY_GIT', "Git ignores it, so it is not part of the project's history", 15),
]
const build = {
  detector: 'workshop',
  category: 'developer_debris' as const,
  assessment: { impact: 'regenerable' as const, cautions: [], blocked: null },
}

const SILAKBO = [
  candidate({
    ...build,
    id: 'b1',
    display_name: 'silakbo: debug build',
    path: `${HOME}/Code/silakbo/target/debug`,
    size: 41.2 * GB,
    modified_unix: now - 3600,
    evidence: [
      ...BY_CARGO,
      reason('WRITTEN_RECENTLY', 'Part of current work: last written today', -40),
    ],
    assessment: {
      impact: 'regenerable',
      eligibility: 'by_choice',
      cautions: [{ kind: 'recently_changed', detail: 'Last written today.' }],
      blocked: null,
    },
    details: {
      label: 'Debug build',
      origin: silakbo,
      cleanup: 'rebuild',
      cost: 'The next debug build compiles everything again, dependencies included, which takes a while with Bevy. Nothing is downloaded.',
    },
  }),
  candidate({
    ...build,
    id: 'b2',
    level: 'recommended',
    display_name: 'silakbo: debug output from another Rust version',
    path: `${HOME}/Code/silakbo/target/debug`,
    target_kind: 'set',
    size: 11.2 * GB,
    within: 'b1',
    modified_unix: now - 40 * DAY,
    evidence: [
      ...BY_CARGO,
      reason('SUPERSEDED', 'Out of date: another Rust version made these, and it last built something here 40 days ago', 30),
      reason('NOT_WRITTEN_FOR', 'Nothing in it has been written for 40 days', 10),
      reason('PROJECT_ACTIVE', 'The project was worked on today, but not with this', 0),
    ],
    assessment: { impact: 'regenerable', eligibility: 'suggested', cautions: [], blocked: null },
    details: {
      label: 'Debug output from another Rust version',
      origin: silakbo,
      cleanup: 'obsolete',
      cost: 'Only needed if you go back to that Rust version, which would compile it again.',
      parts: Array.from({ length: 214 }, (_, i) => ({
        rel: `build/${['bevy_render', 'wgpu', 'naga', 'bevy_ecs', 'winit', 'image'][i % 6]}/${(0x4f1a9c3 * (i + 7)).toString(16).slice(0, 16)}`,
        is_dir: true,
        size: (11.2 * GB) / 214,
      })),
    },
  }),
  candidate({
    ...build,
    id: 'b3',
    level: 'recommended',
    display_name: 'silakbo: old incremental debug caches',
    path: `${HOME}/Code/silakbo/target/debug/incremental`,
    target_kind: 'set',
    size: 4.8 * GB,
    within: 'b1',
    modified_unix: now - 22 * DAY,
    evidence: [...BY_CARGO, reason('NOT_WRITTEN_FOR', 'Nothing in it has been written for 22 days', 10)],
    assessment: { impact: 'regenerable', eligibility: 'suggested', cautions: [], blocked: null },
    details: {
      label: 'Old incremental debug caches',
      origin: silakbo,
      cleanup: 'cache',
      cost: 'A crate whose cache goes compiles once at full length the next time you change it.',
    },
  }),
  candidate({
    ...build,
    id: 'b4',
    level: 'recommended',
    display_name: 'silakbo: release build files',
    path: `${HOME}/Code/silakbo/target/release`,
    target_kind: 'set',
    size: 6.3 * GB,
    modified_unix: now - 60 * DAY,
    evidence: [...BY_CARGO, reason('NOT_WRITTEN_FOR', 'Nothing in it has been written for 60 days', 10)],
    assessment: { impact: 'regenerable', eligibility: 'suggested', cautions: [], blocked: null },
    details: {
      label: 'Release build files',
      origin: silakbo,
      cleanup: 'rebuild',
      cost: 'The next release build compiles everything again, dependencies included. Nothing is downloaded.',
    },
  }),
  candidate({
    ...build,
    id: 'b5',
    display_name: 'silakbo: finished release installers',
    path: `${HOME}/Code/silakbo/target/release/bundle`,
    target_kind: 'set',
    size: 214 * MB,
    modified_unix: now - 60 * DAY,
    evidence: [
      ...BY_CARGO,
      reason('FINISHED_OUTPUT', 'Holds finished work you may have meant to keep: dmg/Silakbo_0.4.0.dmg', -30),
    ],
    assessment: {
      impact: 'personal_file',
      eligibility: 'by_choice',
      cautions: [{ kind: 'may_be_your_work', detail: 'Finished work: dmg/Silakbo_0.4.0.dmg.' }],
      blocked: null,
    },
    details: {
      label: 'Finished release installers',
      origin: silakbo,
      cleanup: 'rebuild',
      cost: 'These are finished installers. The same version may not build again once the code has moved on.',
    },
  }),
]

export const worktree: Origin = {
  kind: 'worktree',
  name: 'silakbo-fix-audio',
  path: `${HOME}/Code/silakbo/.claude/worktrees/fix-audio`,
  detail: 'Worktree of silakbo, on fix-audio',
  active: false,
  last_active_unix: now - 31 * DAY,
}
const WORKTREE = [
  candidate({
    ...build,
    id: 't1',
    level: 'recommended',
    display_name: 'silakbo-fix-audio: debug build',
    path: `${worktree.path}/target/debug`,
    size: 9.8 * GB,
    modified_unix: now - 31 * DAY,
    evidence: [...BY_CARGO, reason('PROJECT_QUIET', 'Nobody has worked on the project for 31 days', 10)],
    assessment: { impact: 'regenerable', eligibility: 'suggested', cautions: [], blocked: null },
    details: {
      label: 'Debug build',
      origin: worktree,
      cleanup: 'rebuild',
      cost: 'The next debug build compiles everything again, dependencies included, which takes a while with Bevy. Nothing is downloaded.',
    },
  }),
  candidate({
    ...build,
    id: 't2',
    level: 'protected',
    category: 'agent_leftovers',
    display_name: 'silakbo-fix-audio: the worktree itself',
    path: worktree.path!,
    size: 48 * MB,
    modified_unix: now - 31 * DAY,
    evidence: [reason('FOR_YOU_TO_DECIDE', 'A Git worktree nobody has worked in for 31 days, with 2 commits that are on no other branch', 0)],
    assessment: {
      impact: 'personal_file',
      eligibility: 'blocked',
      cautions: [],
      blocked: 'Scuttle never removes a worktree. If you are done with it, `git worktree remove` does it properly.',
    },
    details: { label: 'The worktree itself', origin: worktree },
  }),
]

const kwento: Origin = {
  kind: 'project',
  name: 'kwento-web',
  path: `${HOME}/Code/kwento-web`,
  detail: 'Next.js project',
  active: false,
  last_active_unix: now - 118 * DAY,
}
const KWENTO = [
  candidate({
    ...build,
    id: 'k1',
    level: 'recommended',
    display_name: 'kwento-web: installed packages',
    path: `${HOME}/Code/kwento-web/node_modules`,
    size: 1.9 * GB,
    modified_unix: now - 118 * DAY,
    evidence: [
      reason('GENERATED_BY', 'Made by npm: it carries the record npm writes after installing', 55),
      reason('REBUILDABLE_FROM', 'Can be made again: package-lock.json is still there', 25),
      reason('PROJECT_QUIET', 'Nobody has worked on the project for 118 days', 10),
      reason('NEEDS_DOWNLOAD', 'Getting it back needs the internet: 812 packages', 0),
    ],
    assessment: { impact: 'redownloadable', eligibility: 'suggested', cautions: [], blocked: null },
    details: {
      label: 'Installed packages',
      origin: kwento,
      cleanup: 'download',
      cost: 'The next time you work on it, npm install downloads them again.',
    },
  }),
  candidate({
    ...build,
    id: 'k2',
    level: 'recommended',
    display_name: 'kwento-web: Next.js build',
    path: `${HOME}/Code/kwento-web/.next`,
    size: 812 * MB,
    modified_unix: now - 118 * DAY,
    evidence: [
      reason('GENERATED_BY', 'Made by Next.js: it carries a build id and manifest', 55),
      reason('NOT_WRITTEN_FOR', 'Nothing in it has been written for 118 days', 10),
    ],
    assessment: { impact: 'regenerable', eligibility: 'suggested', cautions: [], blocked: null },
    details: {
      label: 'Next.js build',
      origin: kwento,
      cleanup: 'rebuild',
      cost: 'The next `next build` or `next dev` starts without a cache.',
    },
  }),
]

const larawan: Origin = {
  kind: 'project',
  name: 'Larawan',
  path: '/Volumes/Studio/Games/Larawan',
  detail: 'Unity 6000.3 project',
  active: true,
  last_active_unix: now - 6 * DAY,
}
const LARAWAN = [
  candidate({
    ...build,
    id: 'u1',
    category: 'game_dev',
    display_name: 'Larawan: imported assets',
    path: '/Volumes/Studio/Games/Larawan/Library',
    target_kind: 'set',
    size: 14.6 * GB,
    modified_unix: now - 6 * DAY,
    evidence: [
      reason('GENERATED_BY', 'Made by Unity: it carries the asset database', 55),
      reason('EXPENSIVE_TO_REMAKE', 'It can be made again, at a price: Unity imports every texture, model and sound again', -15),
    ],
    assessment: { impact: 'regenerable', eligibility: 'by_choice', cautions: [], blocked: null },
    details: {
      label: 'Imported assets',
      origin: larawan,
      cleanup: 'rebuild',
      cost: 'Unity imports every asset again the next time you open the project. That can take hours.',
      disk: { logical: 14.6 * GB, allocated: 14.6 * GB, reclaimable: 14.6 * GB, partial: true },
    },
  }),
  candidate({
    ...build,
    id: 'u2',
    level: 'recommended',
    category: 'game_dev',
    display_name: 'Larawan: left by a player build',
    path: '/Volumes/Studio/Games/Larawan/Temp',
    size: 1.1 * GB,
    modified_unix: now - 49 * DAY,
    evidence: [
      reason('INTERRUPTED', 'Interrupted work nothing will pick up again: Unity empties this when it closes', 30),
    ],
    assessment: { impact: 'regenerable', eligibility: 'suggested', cautions: [], blocked: null },
    details: { label: 'Left by a player build', origin: larawan, cleanup: 'obsolete', cost: 'Nothing. Unity makes its own when it starts.' },
  }),
]

// ---- tools --------------------------------------------------------------------

const claude: Origin = { kind: 'tool', name: 'Claude Code', path: null, detail: 'Coding agent', active: null, last_active_unix: null }
const AGENTS = [
  candidate({
    ...build,
    id: 'a1',
    level: 'recommended',
    category: 'agent_leftovers',
    display_name: 'Claude Code: old debug logs',
    path: `${HOME}/.claude/debug`,
    target_kind: 'set',
    size: 640 * MB,
    modified_unix: now - 34 * DAY,
    evidence: [
      reason('MEANT_TO_BE_TEMPORARY', 'In a folder for files nobody keeps: debug logs of past sessions', 30),
      reason('NOT_WRITTEN_FOR', 'Nothing in it has been written for 34 days', 10),
    ],
    assessment: { impact: 'regenerable', eligibility: 'suggested', cautions: [], blocked: null },
    details: { label: 'Old debug logs', origin: claude, cleanup: 'obsolete', cost: 'Nothing. Conversations, memories and settings are not part of this.' },
  }),
  candidate({
    ...build,
    id: 'a2',
    category: 'agent_leftovers',
    display_name: 'Claude Code: pasted images of past sessions',
    path: `${HOME}/.claude/image-cache`,
    target_kind: 'set',
    size: 118 * MB,
    modified_unix: now - 20 * DAY,
    evidence: [reason('HOLDS_WORK', 'A document or database among the output: images you pasted', -30)],
    assessment: {
      impact: 'personal_file',
      eligibility: 'by_choice',
      cautions: [{ kind: 'may_be_your_work', detail: 'Images you pasted into a session.' }],
      blocked: null,
    },
    details: { label: 'Pasted images of past sessions', origin: claude, cleanup: 'obsolete', cost: 'Resuming one of those sessions would show them as missing.' },
  }),
]

const cargo: Origin = { kind: 'tool', name: 'Cargo', path: `${HOME}/.cargo`, detail: 'Shared by every Rust project', active: null, last_active_unix: null }
const CARGO = [
  candidate({
    ...build,
    id: 'p1',
    category: 'dev_caches',
    display_name: 'Cargo: unpacked crate sources',
    path: `${HOME}/.cargo/registry/src`,
    size: 5.4 * GB,
    modified_unix: now - DAY,
    evidence: [
      reason('REGENERATED_ON_DEMAND', 'Cargo rebuilds this when it needs it', 30),
      reason('WRITTEN_RECENTLY', 'Part of current work: last written yesterday', -40),
    ],
    assessment: { impact: 'regenerable', eligibility: 'by_choice', cautions: [], blocked: null },
    details: { label: 'Unpacked crate sources', origin: cargo, cleanup: 'cache', cost: 'Cargo unpacks them again from its own downloads, without the internet.' },
  }),
]

// ---- games and applications ------------------------------------------------------

const cyberpunk: Origin = { kind: 'game', name: 'Cyberpunk 2077', path: null, detail: 'Steam game, no longer installed', active: null, last_active_unix: null }
const GAMES = [
  candidate({
    id: 'g1',
    level: 'recommended',
    detector: 'games',
    category: 'games',
    display_name: 'Cyberpunk 2077: shader cache',
    associated_app: 'Cyberpunk 2077',
    path: '/Volumes/Games/SteamLibrary/steamapps/shadercache/1091500',
    size: 1.6 * GB,
    evidence: [
      reason('GAME_NOT_IN_LIBRARY', 'Steam has no installation of Cyberpunk 2077 in any of its 2 libraries', 35),
      reason('GENERATED_CONTENT', 'Contents look generated: shaders compiled for this computer', 25),
      reason('NOT_WRITTEN_FOR', 'Nothing in it has been written for 142 days', 10),
    ],
    assessment: { impact: 'regenerable', eligibility: 'suggested', cautions: [], blocked: null },
    details: { label: 'Shader cache', origin: cyberpunk, cleanup: 'obsolete', cost: 'If you install it again, the game compiles its shaders again.' },
  }),
  candidate({
    id: 'g3',
    level: 'protected',
    detector: 'games',
    category: 'games',
    display_name: 'Cyberpunk 2077: saves and mods',
    associated_app: 'Cyberpunk 2077',
    path: '/Volumes/Games/SteamLibrary/steamapps/common/Cyberpunk 2077',
    size: 2.1 * GB,
    evidence: [
      reason('GAME_NOT_IN_LIBRARY', 'Steam has no installation of Cyberpunk 2077 in any of its 2 libraries', 35),
      reason('SAVE_DATA_DETECTED', 'Looks like save data: 9 files in here look like saved progress', -80, 'protected'),
    ],
    assessment: {
      impact: 'personal_file',
      eligibility: 'blocked',
      cautions: [],
      blocked: 'There are saved games and mods in here. Scuttle leaves the whole folder alone.',
    },
    details: { label: 'Saves and mods', origin: cyberpunk },
  }),
]

const GHOSTS = [
  candidate({
    id: 'g2',
    display_name: 'com.sublimetext.4',
    size: 512 * MB,
    remark: 'The application is no longer installed. This stayed behind.\n\n512 MB, last changed 310 days ago.',
    modified_unix: now - 310 * DAY,
    associated_app: 'Sublime Text',
    evidence: [
      reason('APPLICATION_NOT_INSTALLED', 'com.sublimetext.4 is not installed', 45),
      reason('MATCHES_APPLICATION_ID', 'Named for the application id com.sublimetext.4', 25),
      reason('UNTOUCHED_FOR', 'Untouched for 310 days', 15),
      reason('USER_CONTENT_DETECTED', '2 files in here look like your own work', -70, 'high'),
    ],
    assessment: {
      impact: 'application_data',
      eligibility: 'by_choice',
      cautions: [
        { kind: 'application_data', detail: 'Data an application keeps for itself.' },
        { kind: 'may_be_your_work', detail: '2 files in here look like your own work.' },
      ],
      blocked: null,
    },
  }),
]

const CACHES = [
  candidate({
    id: 'c9',
    level: 'recommended',
    detector: 'caches',
    category: 'caches',
    display_name: 'Slack cache',
    associated_app: 'Slack',
    path: `${HOME}/Library/Application Support/Slack/Cache`,
    size: 1.4 * GB,
    modified_unix: now - 16 * DAY,
    remark: '1.40 GB of Slack cache.\n\nRebuilt automatically, but the app should be closed first.',
    evidence: [
      reason('KNOWN_CACHE_PATH', 'A known cache location for Slack', 55),
      reason('REGENERATED_ON_DEMAND', 'Slack rebuilds this when it needs it', 30),
      reason('NO_PROCESS_USING_IT', 'Nothing appears to be using it', 15),
    ],
    assessment: { impact: 'regenerable', eligibility: 'suggested', cautions: [], blocked: null },
    details: { cleanup: 'cache' },
  }),
]

// ---- loose files -------------------------------------------------------------------

const INSTALLERS = [
  candidate({
    id: 'i1',
    level: 'recommended',
    detector: 'installers',
    category: 'installers',
    target_kind: 'file',
    display_name: 'Google Chrome.dmg',
    path: `${HOME}/Downloads/Google Chrome.dmg`,
    size: 212 * MB,
    modified_unix: now - 184 * DAY,
    remark: 'Google Chrome is already installed.\n\nThe installer is 184 days old.',
    evidence: [
      reason('INSTALLER_FORMAT', 'A .dmg installer package', 30),
      reason('INSTALLED_APP_SUPERSEDES', 'Google Chrome is already installed', 45),
      reason('UNTOUCHED_FOR', 'Untouched for 184 days', 9),
    ],
    assessment: { impact: 'redownloadable', eligibility: 'suggested', cautions: [], blocked: null },
  }),
  candidate({
    id: 'i2',
    level: 'recommended',
    detector: 'installers',
    category: 'installers',
    target_kind: 'file',
    display_name: 'Chrome (4).dmg',
    path: `${HOME}/Downloads/Chrome (4).dmg`,
    size: 208 * MB,
    modified_unix: now - 190 * DAY,
    remark: 'There are 5 copies of this. This is the newest.',
    evidence: [
      reason('INSTALLER_FORMAT', 'A .dmg installer package', 30),
      reason('NEWER_INSTALLER_PRESENT', 'A newer copy exists: Google Chrome.dmg', 35),
    ],
    assessment: { impact: 'redownloadable', eligibility: 'suggested', cautions: [], blocked: null },
  }),
]

const SCREENSHOTS = [
  candidate({
    id: 's1',
    detector: 'screenshots',
    category: 'screenshots',
    target_kind: 'file',
    display_name: 'Screenshot 2026-03-08 at 16.41.22.png',
    path: `${HOME}/Desktop/Screenshot 2026-03-08 at 16.41.22.png`,
    size: 85 * MB,
    modified_unix: now - 208 * DAY,
    remark: '18 screenshots that look nearly the same, all taken within one day.',
    evidence: [
      reason('NEAR_DUPLICATE_IMAGE', '18 images here look nearly identical', 30, 'moderate'),
      reason('SCREENSHOT_NAME_PATTERN', 'Named like a screenshot (screenshot)', 25, 'moderate'),
      reason('UNTOUCHED_FOR', 'Untouched for 208 days', 10),
    ],
    assessment: { impact: 'personal_file', eligibility: 'by_choice', cautions: [], blocked: null },
    group: Array.from({ length: 18 }, (_, i) => ({
      path: `${HOME}/Desktop/Screenshot 2026-03-08 at 16.4${i % 10}.22.png`,
      size: 5 * MB,
      modified_unix: now - (208 - i) * DAY,
      suggested_keep: i === 0,
    })),
  }),
]

const COPIES = [
  candidate({
    id: 'c1',
    detector: 'duplicates',
    category: 'copies',
    target_kind: 'file',
    display_name: 'quarterly-report.pdf',
    path: `${HOME}/Downloads/archive/quarterly-report.pdf`,
    size: 84 * MB,
    modified_unix: now - 190 * DAY,
    remark: 'There are 3 of these.\n\nThey are in 3 folders. Keeping one would free 84 MB.',
    evidence: [reason('EXACT_DUPLICATE', '2 other byte-identical copies exist', 50), reason('UNTOUCHED_FOR', 'Untouched for 190 days', 9)],
    assessment: { impact: 'personal_file', eligibility: 'by_choice', cautions: [], blocked: null },
    group: [
      { path: `${HOME}/Downloads/quarterly-report.pdf`, size: 42 * MB, modified_unix: now - 20 * DAY, suggested_keep: true },
      { path: `${HOME}/Downloads/archive/quarterly-report.pdf`, size: 42 * MB, modified_unix: now - 190 * DAY, suggested_keep: false },
      { path: `${HOME}/Desktop/quarterly-report (1).pdf`, size: 42 * MB, modified_unix: now - 120 * DAY, suggested_keep: false },
    ],
  }),
]

const HEAVY = [
  candidate({
    id: 'h1',
    level: 'noticed',
    detector: 'heavy',
    category: 'heavy_strays',
    target_kind: 'file',
    display_name: 'android-studio-backup.zip',
    path: `${HOME}/Downloads/android-studio-backup.zip`,
    size: 18.7 * GB,
    risk: 'high',
    modified_unix: now - 334 * DAY,
    remark: '18.7 GB, last changed 334 days ago.\n\nBeing large does not make it unnecessary. It is listed because of the space it takes.',
    evidence: [reason('LARGE_SIZE', '18.7 GB on disk', 10), reason('UNTOUCHED_FOR', 'Untouched for 334 days', 16)],
    assessment: { impact: 'personal_file', eligibility: 'by_choice', cautions: [], blocked: null },
  }),
]

const ODDMENTS = [
  candidate({
    id: 'o1',
    level: 'noticed',
    category: 'oddments',
    display_name: 'vendor-dump-2019',
    size: 900 * MB,
    modified_unix: now - 612 * DAY,
    remark: '900 MB, unchanged for 612 days.\n\nScuttle could not tell what this belongs to, so the decision is yours.',
    evidence: [
      reason('UNCLASSIFIED', 'Scuttle is not sure what this is: nothing installed claims this folder', 0, 'moderate'),
      reason('UNTOUCHED_FOR', 'Untouched for 612 days', 25),
    ],
    assessment: {
      impact: 'application_data',
      eligibility: 'by_choice',
      cautions: [{ kind: 'uncertain', detail: 'Scuttle is unsure what this is: the evidence is thin or points both ways.' }],
      blocked: null,
    },
  }),
]

const TITLE = Object.fromEntries(
  Object.entries(CATEGORY).map(([category, { title }]) => [category, title]),
) as Record<Category, string>

const REBUILD = 'After removing a build, the next one starts from the beginning.'
const CACHE = 'The next build or check takes a little longer while caches fill up again.'
const DOWNLOAD = 'Some of it would have to be downloaded again.'

function group(items: Candidate[], over: Partial<Group> = {}): Group {
  const origin = items[0]!.details.origin
  const category = items[0]!.category
  return {
    id: origin?.path ?? `${category}:${items[0]!.id}`,
    title: origin?.name ?? items[0]!.associated_app ?? TITLE[category],
    origin,
    drive: null,
    category,
    last_active_unix:
      origin?.last_active_unix ?? Math.max(...items.map((item) => item.modified_unix ?? 0)),
    note: null,
    totals: totalsOf(items, new Map(items.map((item) => [item.id, item]))),
    count: items.length,
    items: [...items].sort((a, b) => b.size - a.size),
    ...over,
  }
}

const weight = ({ totals: t }: { totals: Group['totals'] }) =>
  (t.recommended.bytes + t.review.bytes) * 1e6 + t.noticed.bytes

function arrange(groups: Group[]): Pick<Findings, 'groups' | 'categories' | 'totals'> {
  const index = indexOf(groups)
  const all = [...index.values()]
  const categories = (Object.keys(TITLE) as Category[]).flatMap((category): CategorySummary[] => {
    const items = all.filter((item) => item.category === category)
    return items.length === 0 ? [] : [{ category, title: TITLE[category], totals: totalsOf(items, index) }]
  })
  return {
    groups: [...groups].sort((a, b) => weight(b) - weight(a)),
    categories: categories.sort((a, b) => weight(b) - weight(a)),
    totals: totalsOf(all, index),
  }
}

// ---- projects nothing or little was found in ------------------------------------

const tindahan: Origin = {
  kind: 'project',
  name: 'tindahan',
  path: `${HOME}/Code/tindahan`,
  detail: 'Turborepo, Next.js and TypeScript project',
  active: false,
  last_active_unix: now - 47 * DAY,
}
const TINDAHAN = [
  candidate({
    ...build,
    id: 'm1',
    level: 'recommended',
    display_name: 'tindahan: installed packages',
    path: `${HOME}/Code/tindahan/node_modules`,
    size: 2.9 * GB,
    modified_unix: now - 49 * DAY,
    evidence: [
      reason('GENERATED_BY', 'Installed by pnpm: it carries its own record of what is in it', 55),
      reason('REBUILDABLE_FROM', 'Can be installed again: pnpm-lock.yaml is still there', 25),
      reason('PROJECT_INACTIVE', 'Nothing in the project has changed for 47 days', 20),
    ],
    assessment: { impact: 'redownloadable', eligibility: 'suggested', cautions: [], blocked: null },
    details: { label: 'Installed packages', origin: tindahan, cleanup: 'download', cost: 'pnpm install brings it back, from its own store where it can.' },
  }),
  candidate({
    ...build,
    id: 'm2',
    level: 'recommended',
    display_name: 'tindahan: Next.js build in apps/web',
    path: `${HOME}/Code/tindahan/apps/web/.next`,
    size: 812 * MB,
    modified_unix: now - 49 * DAY,
    evidence: [reason('GENERATED_BY', 'Made by Next.js: it carries its build id', 55)],
    assessment: { impact: 'regenerable', eligibility: 'suggested', cautions: [], blocked: null },
    details: { label: 'Next.js build in apps/web', origin: tindahan, cleanup: 'rebuild', cost: 'The next start or build makes it again.' },
  }),
]
const codex: Origin = {
  kind: 'worktree',
  name: 'kwento-web-7c1e',
  path: `${HOME}/.codex/worktrees/7c1e/kwento-web`,
  detail: 'Worktree of kwento-web',
  active: false,
  last_active_unix: now - 19 * DAY,
}
const CODEX = [
  candidate({
    ...build,
    id: 'x1',
    level: 'recommended',
    display_name: 'kwento-web-7c1e: installed packages',
    path: `${codex.path}/node_modules`,
    size: 1.1 * GB,
    modified_unix: now - 19 * DAY,
    evidence: [reason('GENERATED_BY', 'Installed by npm: it carries its own record of what is in it', 55)],
    assessment: { impact: 'redownloadable', eligibility: 'suggested', cautions: [], blocked: null },
    details: { label: 'Installed packages', origin: codex, cleanup: 'download', cost: 'npm install downloads it again.' },
  }),
]

const GROUPS = [
  group(SILAKBO, { note: REBUILD }),
  group(WORKTREE, { note: REBUILD }),
  group(CODEX, { note: DOWNLOAD }),
  group(TINDAHAN, { note: `${REBUILD} ${DOWNLOAD}` }),
  group(KWENTO, { note: `${REBUILD} ${DOWNLOAD}` }),
  group(LARAWAN, { note: REBUILD, drive: 'Studio' }),
  group(AGENTS, { note: 'Nothing uses these any more.' }),
  group(CARGO, { note: CACHE }),
  group(GAMES, { note: 'Nothing uses these any more.', drive: 'Games' }),
  group(GHOSTS),
  group(CACHES, { note: CACHE }),
  group(INSTALLERS),
  group(SCREENSHOTS),
  group(COPIES),
  group(HEAVY),
  group(ODDMENTS),
]

const NOTHING = { count: 0, bytes: 0, at_least: false }

function project(origin: Origin, over: Partial<Project>): Project {
  const found = GROUPS.find((each) => each.origin?.path === origin.path) ?? null
  return {
    id: origin.path!,
    name: origin.name,
    path: origin.path!,
    worktree_of: null,
    branch: 'main',
    agent: null,
    stack: [],
    modules: 1,
    repository: true,
    last_active_unix: origin.last_active_unix,
    active: origin.active,
    size: 2 * GB,
    generated: 0,
    dependencies: 0,
    complete: true,
    open_in: null,
    busy_with: null,
    group_id: found?.id ?? null,
    drive: found?.drive ?? null,
    totals: found?.totals ?? { recommended: NOTHING, review: NOTHING, noticed: NOTHING, protected: NOTHING },
    note: found?.note ?? null,
    ...over,
  }
}
const plain = (name: string, days: number): Origin => ({
  kind: 'project',
  name,
  path: `${HOME}/Code/${name}`,
  detail: null,
  active: days < 14,
  last_active_unix: now - days * DAY,
})

export const PROJECTS: Project[] = [
  project(silakbo, { stack: ['Rust', 'Bevy'], size: 49.1 * GB, generated: 47.7 * GB, open_in: 'Zed' }),
  project(worktree, { stack: ['Rust', 'Bevy'], size: 9.9 * GB, generated: 9.8 * GB, branch: 'fix-audio', worktree_of: silakbo.path, agent: 'Claude Code' }),
  project(codex, { stack: ['Next.js'], size: 1.2 * GB, dependencies: 1.1 * GB, branch: null, worktree_of: `${HOME}/Code/kwento-web`, agent: 'Codex' }),
  project(tindahan, { stack: ['Turborepo', 'Next.js', 'TypeScript'], size: 4.3 * GB, generated: 1.1 * GB, dependencies: 2.9 * GB, modules: 6, branch: 'checkout-v2' }),
  project(kwento, { stack: ['Next.js'], size: 3.4 * GB, generated: 1.3 * GB, dependencies: 1.4 * GB }),
  project(larawan, { stack: ['Unity'], size: 38 * GB, generated: 16.4 * GB, complete: false }),
  project(plain('talaan', 3), { stack: ['Tauri', 'React'], size: 1.9 * GB, generated: 1.2 * GB, dependencies: 420 * MB, branch: 'release/1.2' }),
  project(plain('hanapin', 210), { stack: ['Python'], size: 310 * MB, repository: false, branch: null }),
  project(plain('site', 12), { stack: ['Astro'], size: 96 * MB, dependencies: 74 * MB }),
]

export const FINDINGS: Findings = {
  scan_id: 'preview',
  finished_unix: now - 60,
  ...arrange(GROUPS),
  files_seen: 1_284_233,
  hiccups: { permission_denied: 12, vanished: 3, unreadable: 0, loops_avoided: 0 },
  incomplete: ['A project folder on the drive Archive is not there right now'],
  has_rummaged: true,
  kind: 'full',
  cancelled: false,
  duration_ms: 41_800,
  projects: PROJECTS,
}

/**
 * The same page after a background check rather than a scan. A check reads
 * no file contents, so neither copies nor screenshots can be there: the
 * fixture has to agree, or the preview shows a screen the application never
 * produces.
 */
export const GLANCE_FINDINGS: Findings = {
  ...FINDINGS,
  kind: 'glance',
  ...arrange(GROUPS.filter((g) => g.category !== 'copies' && g.category !== 'screenshots')),
}

export const EMPTY_FINDINGS: Findings = {
  ...FINDINGS,
  ...arrange([]),
  incomplete: [],
  hiccups: { permission_denied: 0, vanished: 0, unreadable: 0, loops_avoided: 0 },
  projects: [],
}

/** Before the first scan. */
export const NO_FINDINGS: Findings = {
  ...EMPTY_FINDINGS,
  scan_id: null,
  finished_unix: null,
  files_seen: 0,
  duration_ms: 0,
  has_rummaged: false,
}

export const CANDIDATES: Candidate[] = [...indexOf(GROUPS).values()]

/**
 * A machine with far too much on it: many projects, long names, deep paths.
 * For seeing how the lists hold up, and for measuring them.
 */
export function manyFindings(projects: number): Findings {
  const deep = 'packages/internal-tools-and-shared-components/apps/administration-dashboard'
  const groups: Group[] = []
  const all: Project[] = []
  for (let n = 0; n < projects; n += 1) {
    const origin: Origin = {
      kind: 'project',
      name: n % 7 === 0 ? `an-unusually-long-repository-name-that-somebody-chose-${n}` : `project-${n}`,
      path: `${HOME}/Code/team-${n % 12}/${n % 7 === 0 ? `${deep}/` : ''}project-${n}`,
      detail: 'Node project',
      active: n % 3 === 0,
      last_active_unix: now - (n % 200) * DAY,
    }
    const items = Array.from({ length: 6 }, (_, i) =>
      candidate({
        ...build,
        id: `n${n}-${i}`,
        level: i < 3 ? 'recommended' : 'review',
        display_name: `${origin.name}: output ${i + 1}`,
        path: `${origin.path}/dist-${i}`,
        size: ((n * 7 + i * 13) % 900) * MB + MB,
        modified_unix: now - ((n + i) % 200) * DAY,
        assessment: {
          impact: 'regenerable',
          eligibility: i < 3 ? 'suggested' : 'by_choice',
          cautions: [],
          blocked: null,
        },
        details: { label: `Output ${i + 1}`, origin, cleanup: 'rebuild', cost: 'The next build makes it again.' },
      }),
    )
    const made = group(items, { note: REBUILD })
    groups.push(made)
    all.push({
      ...project(origin, { stack: ['Node'], size: 3 * GB, generated: 2 * GB }),
      group_id: made.id,
      totals: made.totals,
    })
  }
  return { ...FINDINGS, ...arrange(groups), projects: all }
}
