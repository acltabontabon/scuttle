/**
 * Fixtures for the design workbench.
 *
 * These exist so the interface can be looked at — every pile, every verdict,
 * every empty state — without waiting for a real rummage to turn up the right
 * combination. They are reachable only from `preview.html`, which is not part
 * of the shipping application: nothing in `src/app` or `src/features` imports
 * this file, and the production bundle does not contain it.
 *
 * The shapes are copied from real scan output rather than invented, so the
 * workbench stays honest about what the core actually produces.
 */

import type { Removal } from '@/app/store'
import type { BurrowStatus } from '@/features/burrow/phrasing'
import type {
  BackgroundStatus,
  Candidate,
  HeldItem,
  FindingResult,
  HistoryEntry,
  IssueGroup,
  MovePlan,
  MoveReport,
  MoveSnapshot,
  PlannedItem,
  QuarantineView,
  Settings,
  SpaceOverview,
  UpdateInfo,
  UpdatePhase,
  UpdateSnapshot,
} from '@/lib/types'

import { CANDIDATES } from './findings'

export { CANDIDATES }
export { EMPTY_FINDINGS, FINDINGS, GLANCE_FINDINGS } from './findings'

const DAY = 86400
const now = Math.floor(Date.now() / 1000)

function held(partial: Partial<HeldItem> & Pick<HeldItem, 'id' | 'display_name' | 'original_path' | 'category' | 'size'>): HeldItem {
  return {
    finding_id: partial.id,
    stored_path: `/Users/rummager/Library/Application Support/Scuttle/Quarantine/${partial.id}`,
    content_hash: null,
    evidence: [],
    quarantined_unix: now - 2 * DAY,
    expires_unix: now + 12 * DAY,
    status: 'held',
    resolved_unix: null,
    mode: 'whole',
    item_count: 1,
    keep: false,
    connected: true,
    ...partial,
  }
}

export const DRAWER: QuarantineView = {
  retention_days: 14,
  held_bytes: 24.6 * 1024 ** 3,
  released_bytes: 61.3 * 1024 ** 3,
  items: [
    held({
      id: 'q1',
      display_name: 'silakbo: debug output from another Rust version',
      original_path: '/Users/rummager/Code/silakbo/target/debug',
      category: 'developer_debris',
      size: 11.2 * 1024 ** 3,
      mode: 'parts',
      item_count: 214,
    }),
    held({
      id: 'q2',
      display_name: 'silakbo-fix-audio: debug build',
      original_path: '/Users/rummager/Code/silakbo/.claude/worktrees/fix-audio/target/debug',
      category: 'developer_debris',
      size: 9.8 * 1024 ** 3,
    }),
    held({
      id: 'q3',
      display_name: 'Google Chrome.dmg',
      original_path: '/Users/rummager/Downloads/Google Chrome.dmg',
      category: 'installers',
      size: 212 * 1024 ** 2,
      quarantined_unix: now - 13 * DAY,
      expires_unix: now + 1 * DAY,
    }),
    held({
      id: 'q4',
      display_name: 'com.sublimetext.4',
      original_path: '/Users/rummager/Library/Application Support/com.sublimetext.4',
      category: 'ghosts',
      size: 512 * 1024 ** 2,
      keep: true,
    }),
    held({
      id: 'q5',
      display_name: 'Cyberpunk 2077: shader cache',
      original_path: '/Volumes/Games/SteamLibrary/steamapps/shadercache/1091500',
      category: 'games',
      size: 1.6 * 1024 ** 3,
      connected: false,
    }),
    held({
      id: 'q6',
      display_name: 'Larawan: left by a player build',
      original_path: '/Volumes/Studio/Games/Larawan/Temp',
      category: 'game_dev',
      size: 1.3 * 1024 ** 3,
      status: 'removing',
    }),
  ],
}

export const HISTORY: HistoryEntry[] = (
  [
    ['quarantine', 'held', 'silakbo: debug output from another Rust version', 'developer_debris', 11.2 * 1024, 0],
    ['quarantine', 'held', 'silakbo-fix-audio: debug build', 'developer_debris', 9.8 * 1024, 0],
    ['restore', 'restored', 'Isla: Unity imported assets', 'game_dev', 6.4 * 1024, 3],
    ['remove', 'removed permanently', 'talaan: release build files', 'developer_debris', 3.1 * 1024, 9],
    ['remove', 'expired', 'Slack-4.47.65.dmg', 'installers', 178, 12],
  ] as const
).map(([action, outcome, display_name, category, mb, days], n) => ({
  id: `h${n}`,
  action,
  display_name,
  category,
  size: mb * 1024 ** 2,
  at_unix: now - days * DAY,
  outcome,
}))

/** Six things about to go for good, and the same halfway through. */
export const REMOVAL_SCENES: { id: string; label: string; removal: Removal }[] = [
  {
    id: 'removal',
    label: 'Removing: before',
    removal: { items: DRAWER.items.filter((item) => item.connected), running: false, progress: null },
  },
  {
    id: 'removal-running',
    label: 'Removing: under way',
    removal: {
      items: DRAWER.items.filter((item) => item.connected),
      running: true,
      progress: { done: 2, total: 5, bytes: 21 * 1024 ** 3 },
    },
  },
]

export const SPACE: SpaceOverview = {
  volume_total: 994 * 1024 ** 3,
  volume_free: 263 * 1024 ** 3,
  volume_used: 731 * 1024 ** 3,
  // Shaped like a real machine rather than a tidy one: six named areas plus
  // the unaccounted remainder makes seven legend entries, and every category
  // turns up in the tallies. Designing this screen against a shorter fixture
  // is how it came to overflow the window on anyone's actual disk.
  areas: [
    { label: 'App data (Application Support)', bytes: 129 * 1024 ** 3, complete: false },
    { label: 'App data (Caches)', bytes: 82 * 1024 ** 3, complete: false },
    { label: 'Downloads', bytes: 44 * 1024 ** 3, complete: true },
    { label: 'App data (Logs)', bytes: 21 * 1024 ** 3, complete: true },
    { label: 'Movies', bytes: 9 * 1024 ** 3, complete: true },
    { label: 'Documents', bytes: 4 * 1024 ** 3, complete: true },
  ],
  worth_checking: [
    { category: 'developer_debris', label: 'Developer builds', bytes: 62 * 1024 ** 3, count: 41 },
    { category: 'heavy_strays', label: 'Large files', bytes: 47 * 1024 ** 3, count: 22 },
    { category: 'game_dev', label: 'Game development', bytes: 16 * 1024 ** 3, count: 5 },
    { category: 'installers', label: 'Installers and archives', bytes: 11 * 1024 ** 3, count: 26 },
    { category: 'dev_caches', label: 'Development caches', bytes: 9 * 1024 ** 3, count: 7 },
    { category: 'ghosts', label: 'Application leftovers', bytes: 8 * 1024 ** 3, count: 11 },
    { category: 'caches', label: 'Application caches', bytes: 6 * 1024 ** 3, count: 7 },
    { category: 'screenshots', label: 'Screenshots', bytes: 2 * 1024 ** 3, count: 412 },
    { category: 'copies', label: 'Duplicates', bytes: 1024 ** 3 / 2, count: 3 },
  ],
  reclaimable_estimate: 43 * 1024 ** 3,
  has_findings: true,
  summary:
    '731 GB in use.\n\nAround 43 GB may be reclaimable, depending on what you still want.',
}

export const SETTINGS: Settings = {
  scan_roots: [],
  added_roots: [],
  look_in_projects: true,
  developer_roots: [],
  developer_stale_days: 14,
  dependency_caches: { enabled: false, retention_days: 90, locations: [] },
  quarantine_retention_days: 14,
  heavy_threshold: 1024 ** 3,
  appearance: 'system',
  reduced_motion: null,
  has_rummaged_before: true,
  background_mode: false,
  background_checks: false,
  background_notify: false,
  launch_at_login: false,
  background_intro_seen: false,
  auto_check_updates: true,
  personality: 'full',
}

export const BACKGROUND_STATUS: BackgroundStatus = {
  tray_alive: true,
  mode: false,
  checks: false,
  notify: false,
  notifications_permitted: null,
  launch_at_login: false,
  launch_at_login_available: true,
  last_check_unix: 0,
  paused_until_unix: 0,
  now_unix: now,
  pending_review: null,
  waiting_because: 'Background checks are off.',
}


// ---- a move into the drawer, at each moment worth looking at ---------------

const MB = 1024 * 1024

function moveSnap(over: Partial<MoveSnapshot>): MoveSnapshot {
  return {
    job_id: 1,
    rev: 10,
    phase: 'moving',
    cancelling: false,
    total: 3001,
    processed: 1204,
    moved: 1190,
    skipped: 9,
    failed: 5,
    moved_bytes: 412 * MB,
    copied_bytes: 0,
    label: 'DirectX shader cache',
    report: null,
    ...over,
  }
}

function issue(over: Partial<IssueGroup>): IssueGroup {
  return {
    kind: 'in_use',
    phase: 'publish',
    os_code: 32,
    count: 6,
    samples: ['shader-0a41.bin', 'shader-77c2.bin'],
    next_step: 'close_app',
    explanation: 'Another program is using it.',
    ...over,
  }
}

function result(over: Partial<FindingResult>): FindingResult {
  return {
    finding_id: 'c1',
    display_name: 'DirectX shader cache',
    category: 'caches',
    unit: 'files',
    status: 'partial',
    moved: 418,
    skipped: 0,
    failed: 6,
    moved_bytes: 412 * MB,
    record_id: 'r1',
    needs_refresh: false,
    retryable: true,
    issues: [issue({})],
    refusal: null,
    ...over,
  }
}

function report(over: Partial<MoveReport>): MoveReport {
  return {
    outcome: 'partial',
    moved_files: 418,
    moved_bytes: 412 * MB,
    skipped: 0,
    failed: 6,
    remaining: 0,
    cancelled: false,
    kept: null,
    findings: [result({})],
    notice: null,
    ...over,
  }
}

export const MOVE_SCENES: { id: string; label: string; snapshot: MoveSnapshot | null; pending?: boolean }[] = [
  { id: 'none', label: 'No move', snapshot: null },
  { id: 'pending', label: 'Just clicked', snapshot: null, pending: true },
  { id: 'checking', label: 'Checking', snapshot: moveSnap({ phase: 'checking', total: null, processed: 0, moved: 0, skipped: 0, failed: 0, moved_bytes: 0 }) },
  { id: 'moving', label: 'Moving (renames)', snapshot: moveSnap({}) },
  { id: 'copying', label: 'Moving (copying)', snapshot: moveSnap({ copied_bytes: 6.2 * 1024 * MB, moved_bytes: 6.2 * 1024 * MB }) },
  { id: 'finalizing', label: 'Finalizing', snapshot: moveSnap({ phase: 'finalizing', processed: 3001, moved: 2987, skipped: 9, failed: 5 }) },
  { id: 'stopping', label: 'Stopping', snapshot: moveSnap({ cancelling: true }) },
  {
    id: 'partial',
    label: 'Done, some in use',
    snapshot: moveSnap({
      phase: 'partial',
      processed: 424,
      total: 424,
      moved: 418,
      skipped: 0,
      failed: 6,
      report: report({}),
    }),
  },
  {
    id: 'changed',
    label: 'Done, changed since scan',
    snapshot: moveSnap({
      phase: 'partial',
      processed: 22,
      total: 22,
      moved: 20,
      skipped: 2,
      failed: 0,
      report: report({
        moved_files: 20,
        skipped: 2,
        failed: 0,
        findings: [
          result({
            moved: 20,
            skipped: 2,
            failed: 0,
            needs_refresh: true,
            retryable: false,
            issues: [
              issue({ kind: 'stale', count: 1, os_code: null, phase: 'check', next_step: 'refresh', explanation: 'It changed since Scuttle looked at it.', samples: ['index.dat'] }),
              issue({ kind: 'missing', count: 1, os_code: null, phase: 'check', next_step: 'refresh', explanation: 'It was already gone.', samples: ['tmp-91.cache'] }),
            ],
          }),
        ],
      }),
    }),
  },
  {
    id: 'denied',
    label: 'Could not access',
    snapshot: moveSnap({
      phase: 'failed',
      processed: 1,
      total: 1,
      moved: 0,
      skipped: 0,
      failed: 1,
      report: report({
        outcome: 'failed',
        moved_files: 0,
        moved_bytes: 0,
        failed: 1,
        findings: [
          result({
            status: 'failed',
            moved: 0,
            failed: 1,
            moved_bytes: 0,
            record_id: null,
            retryable: true,
            issues: [issue({ kind: 'access_denied', os_code: 5, count: 1, next_step: 'leave_alone', explanation: "The system wouldn't let Scuttle change it. Scuttle uses your normal access and doesn't try to override that.", samples: ['NVIDIA'] })],
          }),
        ],
      }),
    }),
  },
  {
    id: 'cancelled',
    label: 'Stopped',
    snapshot: moveSnap({
      phase: 'cancelled',
      cancelling: true,
      processed: 12,
      total: 400,
      moved: 12,
      skipped: 0,
      failed: 0,
      report: report({ outcome: 'cancelled', cancelled: true, moved_files: 12, failed: 0, remaining: 388, findings: [result({ status: 'partial', moved: 12, failed: 0, issues: [], retryable: true })] }),
    }),
  },
]

// ---- updating ----------------------------------------------------------------
//
// Reachable in the workbench as `/preview.html?update=<name>`, because none of
// these can be produced on demand from a real build without a real release.

const UPDATE_INFO: UpdateInfo = {
  version: '0.1.0-alpha.3',
  notes:
    '### Added\n- Scuttle can now update itself, when asked.\n\n### Fixed\n- A move that was waiting on a slow disk no longer looks stuck.',
  date_unix: 1_790_000_000,
}

function updateScene(state: UpdatePhase, over: Partial<UpdateSnapshot> = {}): UpdateSnapshot {
  return {
    current_version: '0.1.0-alpha.2',
    channel: 'alpha',
    state,
    dismissed: false,
    blocked: null,
    error: null,
    ...over,
  }
}

export const UPDATE_SCENES: Record<string, UpdateSnapshot> = {
  available: updateScene({ phase: 'available', info: UPDATE_INFO }),
  dismissed: updateScene({ phase: 'available', info: UPDATE_INFO }, { dismissed: true }),
  downloading: updateScene({ phase: 'downloading', info: UPDATE_INFO, received: 7_300_000, total: 21_000_000 }),
  'downloading-unknown': updateScene({ phase: 'downloading', info: UPDATE_INFO, received: 7_300_000, total: null }),
  ready: updateScene({ phase: 'ready', info: UPDATE_INFO }),
  blocked: updateScene(
    { phase: 'ready', info: UPDATE_INFO },
    { blocked: 'Scuttle can’t restart while it’s moving files into the Drawer. Try again once that finishes.' },
  ),
  installing: updateScene({ phase: 'installing', info: UPDATE_INFO }),
  failed: updateScene(
    { phase: 'available', info: UPDATE_INFO },
    {
      error: {
        stage: 'download',
        message: 'The download stopped partway. Nothing was installed, and it can be tried again.',
        manual: true,
      },
    },
  ),
  current: updateScene({ phase: 'up_to_date', checked_unix: 1_790_000_000 }),
}

// ---- reviewing a move ------------------------------------------------------


function planned(partial: Partial<PlannedItem> & Pick<PlannedItem, 'finding_id' | 'display_name' | 'path'>): PlannedItem {
  return {
    shape: 'file',
    size: 120 * 1024 ** 2,
    contains: null,
    pieces: [],
    cost: null,
    confidence: 'high',
    reasons: [],
    remark: null,
    impact: 'personal_file',
    eligibility: 'by_choice',
    cautions: [],
    status: 'ready',
    note: null,
    look_again: false,
    kept_until_removed: true,
    ...partial,
  }
}

/** How many things would be inside, had anybody built this. */
function invented(c: Candidate): number | null {
  if (c.target_kind === 'file') return null
  if (c.target_kind === 'set') return c.details.parts.length || Math.ceil(c.size / (128 * 1024 ** 2))
  return Math.ceil(c.size / 190_000)
}

/** What "clean up what's recommended" shows for the findings in the workbench. */
function recommended(): MovePlan {
  const items = CANDIDATES.filter((c) => c.assessment.eligibility === 'suggested').map((c) =>
    planned({
      finding_id: c.id,
      display_name: c.display_name,
      path: c.path,
      shape: c.target_kind === 'set' ? 'pieces' : c.target_kind === 'file' ? 'file' : 'folder',
      size: c.size,
      contains: invented(c),
      pieces: c.details.parts.slice(0, 12).map((part) => part.rel),
      cost: c.details.cost,
      impact: c.assessment.impact,
      eligibility: 'suggested',
      kept_until_removed: false,
      reasons: c.evidence.map((e) => ({ summary: e.summary, negative: e.negative })),
    }),
  )
  return {
    items,
    cautions: [],
    ready: items.length,
    ready_bytes: items.reduce((total, item) => total + item.size, 0),
    drawers: [
      '/Users/rummager/Library/Application Support/Scuttle/Quarantine',
      '/Volumes/Studio/.scuttle-drawer',
      '/Volumes/Games/.scuttle-drawer',
    ],
    retention_days: 14,
  }
}

export const REVIEW_SCENES: { id: string; label: string; plan: MovePlan }[] = [
  { id: 'recommended', label: "Review: what's recommended", plan: recommended() },
  {
    id: 'batch',
    label: 'Review: a batch with cautions',
    plan: {
      items: [
        planned({
          finding_id: 'r1',
          display_name: 'DiscordSetup.exe',
          path: 'C:\\Users\\rummager\\Downloads\\DiscordSetup.exe',
          size: 94 * 1024 ** 2,
          impact: 'redownloadable',
          kept_until_removed: false,
          reasons: [
            { summary: 'A .exe installer package', negative: false },
            { summary: 'Discord is already installed', negative: false },
            { summary: 'Untouched for 140 days', negative: false },
          ],
        }),
        planned({
          finding_id: 'r2',
          display_name: 'thesis-draft-final-FINAL.pdf',
          path: '/Users/rummager/Downloads/thesis-draft-final-FINAL.pdf',
          size: 18 * 1024 ** 2,
          reasons: [
            { summary: '18.0 MB on disk', negative: false },
            { summary: 'Touched 2 days ago', negative: true },
          ],
          cautions: [{ kind: 'recently_changed', detail: 'Changed 2 days ago.' }],
        }),
        planned({
          finding_id: 'r3',
          display_name: 'old-renders',
          path: '/Users/rummager/Movies/old-renders',
          shape: 'folder',
          contains: 214,
          size: 6.2 * 1024 ** 3,
          confidence: 'low',
          reasons: [{ summary: '6.20 GB on disk', negative: false }],
          cautions: [{ kind: 'uncertain', detail: 'Scuttle is unsure what this is: the evidence is thin or points both ways.' }],
        }),
        planned({
          finding_id: 'r4',
          display_name: 'take-3.mov',
          path: '/Users/rummager/Movies/old-renders/take-3.mov',
          status: 'included',
          note: 'Inside old-renders, which moves as a whole.',
        }),
        planned({
          finding_id: 'r5',
          display_name: '.ssh backup',
          path: '/Users/rummager/Downloads/backup',
          shape: 'folder',
          status: 'refused',
          eligibility: 'blocked',
          note: 'This folder contains something protected (SSH keys). Moving the folder would move that too, so Scuttle will not.',
        }),
        planned({
          finding_id: 'r6',
          display_name: 'com.oldstudio.viewer',
          path: '/Users/rummager/Library/Application Support/com.oldstudio.viewer',
          shape: 'folder',
          contains: 96,
          size: 310 * 1024 ** 2,
          impact: 'application_data',
          status: 'refused',
          look_again: true,
          note: 'Something in com.oldstudio.viewer changed since Scuttle looked. Look again before moving it.',
        }),
      ],
      cautions: [
        { kind: 'recently_changed', headline: 'Some of this changed recently. You may still be using it.', count: 1 },
        { kind: 'uncertain', headline: 'Scuttle is not sure what some of this is.', count: 1 },
      ],
      ready: 3,
      ready_bytes: 6.5 * 1024 ** 3,
      drawers: ['/Users/rummager/Library/Application Support/Scuttle/Quarantine'],
      retention_days: 14,
    },
  },
  {
    id: 'app',
    label: 'Review: an application folder',
    plan: {
      items: [
        planned({
          finding_id: 'a1',
          display_name: 'Discord',
          path: 'C:\\Users\\rummager\\AppData\\Local\\Discord',
          shape: 'folder',
          contains: 1184,
          size: 412 * 1024 ** 2,
          impact: 'application_install',
          eligibility: 'explicit_only',
          reasons: [
            { summary: 'Part of Discord — an application with its own updater. Moving it would likely stop Discord working', negative: true },
          ],
          cautions: [{ kind: 'breaks_application', detail: 'Part of Discord (an application with its own updater).' }],
        }),
      ],
      cautions: [
        {
          kind: 'breaks_application',
          headline: 'This is part of an application. Moving it will probably stop that application working until you put it back.',
          count: 1,
        },
      ],
      ready: 1,
      ready_bytes: 412 * 1024 ** 2,
      drawers: ['C:\\Users\\rummager\\AppData\\Local\\Scuttle\\Quarantine'],
      retention_days: 14,
    },
  },
  {
    id: 'refused',
    label: 'Review: nothing can move',
    plan: {
      items: [
        planned({
          finding_id: 'x1',
          display_name: 'Discord.exe',
          path: 'C:\\Users\\rummager\\AppData\\Local\\Discord\\app-1.0.9001\\Discord.exe',
          status: 'refused',
          impact: 'application_install',
          eligibility: 'explicit_only',
          note: 'This is part of an application. Scuttle only moves an application folder when you open it and choose it on its own, never as part of a batch.',
        }),
      ],
      cautions: [],
      ready: 0,
      ready_bytes: 0,
      drawers: ['/drawer'],
      retention_days: 14,
    },
  },
]

const burrowBase: BurrowStatus = {
  now_unix: now,
  has_looked: true,
  last_look_unix: now - 3 * DAY,
  found: 23,
  suggested: 4,
  drawer_items: 0,
  drawer_bytes: 0,
  needs_attention: 0,
  busy: null,
  personality: 'full',
  reduced_motion: null,
  appearance: 'system',
}

export const BURROW_SCENES: { id: string; label: string; status: BurrowStatus; roll: number }[] = [
  { id: 'found', label: 'Burrow: found things', status: burrowBase, roll: 0.05 },
  {
    id: 'drawer',
    label: 'Burrow: drawer in use',
    status: { ...burrowBase, found: 0, suggested: 0, drawer_items: 6, drawer_bytes: 3.1 * 1024 ** 3 },
    roll: 0.3,
  },
  {
    id: 'busy',
    label: 'Burrow: moving',
    status: { ...burrowBase, busy: 'moving files into the Drawer' },
    roll: 0.1,
  },
  { id: 'new', label: 'Burrow: first time', status: { ...burrowBase, has_looked: false, last_look_unix: null, found: 0, suggested: 0 }, roll: 0.9 },
  { id: 'quiet', label: 'Burrow: quiet', status: { ...burrowBase, personality: 'quiet' }, roll: 0.05 },
  { id: 'attention', label: 'Burrow: needs a look', status: { ...burrowBase, needs_attention: 1, drawer_items: 2, drawer_bytes: 1024 ** 3 }, roll: 0.05 },
]
