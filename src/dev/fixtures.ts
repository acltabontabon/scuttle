/**
 * Fixtures for the design workbench: every page and state of the interface,
 * without waiting for a real scan to turn up the right combination. Only
 * `preview.html` and the tests use them; the application never does.
 *
 * The shapes are copied from what the core really sends.
 */

import { EMPTY_SCAN, type Removal, type ScanState } from '@/app/store'
import { sum } from '@/features/quarantine/held'
import type { BurrowStatus } from '@/features/burrow/phrasing'
import type {
  BackgroundStatus,
  Candidate,
  HeldItem,
  FindingResult,
  Drive,
  HistoryEntry,
  IssueGroup,
  MovePlan,
  MoveReport,
  MoveSnapshot,
  Origin,
  PlannedItem,
  QuarantineView,
  Session,
  Settings,
  SpaceOverview,
  UpdateInfo,
  UpdatePhase,
  UpdateSnapshot,
} from '@/lib/types'

import { CANDIDATES, FINDINGS, silakbo, worktree } from './findings'

export { CANDIDATES }
export {
  EMPTY_FINDINGS,
  FINDINGS,
  GLANCE_FINDINGS,
  manyFindings,
  NO_FINDINGS,
  PROJECTS,
} from './findings'

const DAY = 86400
const now = Math.floor(Date.now() / 1000)

function held(partial: Partial<HeldItem> & Pick<HeldItem, 'id' | 'display_name' | 'original_path' | 'category' | 'size'>): HeldItem {
  return {
    finding_id: partial.id,
    stored_path: `/Users/sam/Library/Application Support/Scuttle/Quarantine/${partial.id}`,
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

const of = (origin: Origin) => ({
  details: { label: null, origin, disk: null, cleanup: null, cost: null, parts: [] },
})

export const HELD: QuarantineView = {
  retention_days: 14,
  held_bytes: 24.6 * 1024 ** 3,
  released_bytes: 61.3 * 1024 ** 3,
  items: [
    held({
      id: 'q1',
      display_name: 'silakbo: debug output from another Rust version',
      original_path: '/Users/sam/Code/silakbo/target/debug',
      category: 'developer_debris',
      size: 11.2 * 1024 ** 3,
      mode: 'parts',
      item_count: 214,
      ...of(silakbo),
    }),
    held({
      id: 'q2',
      display_name: 'silakbo-fix-audio: debug build',
      original_path: '/Users/sam/Code/silakbo/.claude/worktrees/fix-audio/target/debug',
      category: 'developer_debris',
      size: 9.8 * 1024 ** 3,
      ...of(worktree),
    }),
    held({
      id: 'q3',
      display_name: 'Google Chrome.dmg',
      original_path: '/Users/sam/Downloads/Google Chrome.dmg',
      category: 'installers',
      size: 212 * 1024 ** 2,
      quarantined_unix: now - 13 * DAY,
      expires_unix: now + 1 * DAY,
    }),
    held({
      id: 'q4',
      display_name: 'com.sublimetext.4',
      original_path: '/Users/sam/Library/Application Support/com.sublimetext.4',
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

function entry(
  id: string,
  display_name: string,
  size: number,
  over: Partial<HistoryEntry> = {},
): HistoryEntry {
  return {
    id,
    action: 'quarantine',
    display_name,
    category: 'developer_debris',
    size,
    at_unix: now - 3600,
    outcome: 'held',
    session_id: null,
    item_id: null,
    project: null,
    held: false,
    ...over,
  }
}

function session(partial: Partial<Session> & Pick<Session, 'id' | 'action' | 'entries'>): Session {
  const { entries } = partial
  const at = partial.started_unix ?? now - 3600
  return {
    source: 'app',
    profile: null,
    started_unix: at,
    finished_unix: at + 4,
    items: entries.length,
    bytes: entries.reduce((total, each) => total + each.size, 0),
    skipped: 0,
    failed: 0,
    problems: [],
    projects: [],
    categories: ['developer_debris'],
    restorable: entries.filter((each) => each.held).length,
    ...partial,
  }
}

const GB = 1024 ** 3
export const SESSIONS: Session[] = [
  session({
    id: 'w1',
    action: 'quarantine',
    profile: 'recommended',
    projects: ['silakbo', 'silakbo-fix-audio'],
    skipped: 1,
    problems: [{ name: 'silakbo: old incremental debug caches', message: 'It changed since the scan, so it was left where it is.' }],
    entries: [
      entry('w1a', 'silakbo: debug output from another Rust version', 11.2 * GB, { held: true, item_id: 'q1' }),
      entry('w1b', 'silakbo-fix-audio: debug build', 9.8 * GB, { held: true, item_id: 'q2' }),
    ],
  }),
  session({
    id: 'w2',
    action: 'remove',
    started_unix: now - 26 * 3600,
    projects: ['talaan'],
    entries: [entry('w2a', 'talaan: release build files', 3.1 * GB, { action: 'remove', outcome: 'removed permanently' })],
  }),
  session({
    id: 'w3',
    action: 'restore',
    source: 'cli',
    started_unix: now - 3 * DAY,
    projects: ['Isla'],
    categories: ['game_dev'],
    entries: [entry('w3a', 'Isla: Unity imported assets', 6.4 * GB, { action: 'restore', category: 'game_dev', outcome: 'restored' })],
  }),
  session({
    id: 'w4',
    action: 'remove',
    source: 'automatic',
    started_unix: now - 12 * DAY,
    categories: ['installers'],
    entries: [entry('w4a', 'Slack-4.47.65.dmg', 178 * 1024 ** 2, { action: 'remove', category: 'installers', outcome: 'expired' })],
  }),
]

const part = (tally: { bytes: number; count: number; at_least: boolean }, share: number) => ({
  ...tally,
  bytes: tally.bytes * share,
})
function drive(over: Partial<Drive> & Pick<Drive, 'id' | 'name' | 'path' | 'total' | 'free'>, share: number): Drive {
  const { totals } = FINDINGS
  return {
    home: over.id === 'home',
    held: 0,
    totals: {
      recommended: part(totals.recommended, share),
      review: part(totals.review, share),
      noticed: part(totals.noticed, share),
      protected: part(totals.protected, share),
    },
    ...over,
  }
}
export const DRIVES: Drive[] = [
  drive({ id: 'home', name: 'Macintosh HD', path: '/', total: 994 * GB, free: 263 * GB, held: sum(HELD.items) }, 0.8),
  drive({ id: 'Studio', name: 'Studio', path: '/Volumes/Studio', total: 2000 * GB, free: 1240 * GB }, 0.15),
  drive({ id: 'Games', name: 'Games', path: '/Volumes/Games', total: 500 * GB, free: 61 * GB }, 0.05),
]

const running: ScanState = {
  ...EMPTY_SCAN,
  status: 'running',
  scanId: 'preview',
  phase: { phase: 'rummaging', area: 'Code' },
  progress: {
    files_seen: 418_233,
    bytes_seen: 210 * GB,
    candidates_found: 23,
    reclaimable_bytes: 31.4 * GB,
    projects_found: 6,
    elapsed_ms: 12_400,
    current_area: '~/Code/silakbo',
  },
  latest: CANDIDATES.slice(0, 5),
}
export const SCAN_SCENES: Record<string, ScanState> = {
  idle: EMPTY_SCAN,
  running,
  failed: { ...EMPTY_SCAN, status: 'failed', error: 'Scuttle could not read its database.' },
}

/** Things about to be removed permanently, and the same halfway through. */
export const REMOVAL_SCENES: { id: string; label: string; removal: Removal }[] = [
  {
    id: 'removal',
    label: 'Removing: before',
    removal: { items: HELD.items.filter((item) => item.connected), running: false, progress: null },
  },
  {
    id: 'removal-running',
    label: 'Removing: under way',
    removal: {
      items: HELD.items.filter((item) => item.connected),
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
    { category: 'developer_debris', label: 'Developer artifacts', bytes: 62 * 1024 ** 3, count: 41 },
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
  custom_profile: { categories: [], projects: [], drives: [], without_projects: [] },
  confirm_moves: 'always',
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


// ---- a move into quarantine, at each moment worth looking at ---------------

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
    session_id: null,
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
  version: '1.1.0',
  notes:
    '### Added\n- Projects have a page of their own.\n\n### Fixed\n- A move that was waiting on a slow disk no longer looks stuck.',
  date_unix: 1_790_000_000,
}

function updateScene(state: UpdatePhase, over: Partial<UpdateSnapshot> = {}): UpdateSnapshot {
  return {
    current_version: '1.0.0',
    channel: 'stable',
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
    { blocked: 'Scuttle can’t restart while it’s moving files. Try again once that finishes.' },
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

/** What the core would answer for these, had all of them been there. */
export function planFor(chosen: readonly Candidate[]): MovePlan {
  const items = chosen.map((c) =>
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
      eligibility: c.assessment.eligibility,
      kept_until_removed: c.assessment.eligibility !== 'suggested',
      reasons: c.evidence.map((e) => ({ summary: e.summary, negative: e.negative })),
    }),
  )
  return {
    items,
    cautions: [],
    ready: items.length,
    ready_bytes: items.reduce((total, item) => total + item.size, 0),
    drawers: [
      '/Users/sam/Library/Application Support/Scuttle/Quarantine',
      '/Volumes/Studio/.scuttle-drawer',
      '/Volumes/Games/.scuttle-drawer',
    ],
    retention_days: 14,
  }
}

export const REVIEW_SCENES: { id: string; label: string; plan: MovePlan }[] = [
  {
    id: 'recommended',
    label: 'Review: what is recommended',
    plan: planFor(CANDIDATES.filter((c) => c.assessment.eligibility === 'suggested')),
  },
  {
    id: 'batch',
    label: 'Review: a batch with cautions',
    plan: {
      items: [
        planned({
          finding_id: 'r1',
          display_name: 'DiscordSetup.exe',
          path: 'C:\\Users\\sam\\Downloads\\DiscordSetup.exe',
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
          path: '/Users/sam/Downloads/thesis-draft-final-FINAL.pdf',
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
          path: '/Users/sam/Movies/old-renders',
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
          path: '/Users/sam/Movies/old-renders/take-3.mov',
          status: 'included',
          note: 'Inside old-renders, which moves as a whole.',
        }),
        planned({
          finding_id: 'r5',
          display_name: '.ssh backup',
          path: '/Users/sam/Downloads/backup',
          shape: 'folder',
          status: 'refused',
          eligibility: 'blocked',
          note: 'This folder contains something protected (SSH keys). Moving the folder would move that too, so Scuttle will not.',
        }),
        planned({
          finding_id: 'r6',
          display_name: 'com.oldstudio.viewer',
          path: '/Users/sam/Library/Application Support/com.oldstudio.viewer',
          shape: 'folder',
          contains: 96,
          size: 310 * 1024 ** 2,
          impact: 'application_data',
          status: 'refused',
          look_again: true,
          note: 'Something in com.oldstudio.viewer changed since the scan. Check it again before moving it.',
        }),
      ],
      cautions: [
        { kind: 'recently_changed', headline: 'Some of this changed recently. You may still be using it.', count: 1 },
        { kind: 'uncertain', headline: 'Scuttle is not sure what some of this is.', count: 1 },
      ],
      ready: 3,
      ready_bytes: 6.5 * 1024 ** 3,
      drawers: ['/Users/sam/Library/Application Support/Scuttle/Quarantine'],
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
          path: 'C:\\Users\\sam\\AppData\\Local\\Discord',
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
      drawers: ['C:\\Users\\sam\\AppData\\Local\\Scuttle\\Quarantine'],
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
          path: 'C:\\Users\\sam\\AppData\\Local\\Discord\\app-1.0.9001\\Discord.exe',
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

const tray: BurrowStatus = {
  now_unix: now,
  has_looked: true,
  last_look_unix: now - 3 * DAY,
  found: 23,
  suggested: 14,
  suggested_bytes: 41.6 * GB,
  drawer_items: 6,
  drawer_bytes: sum(HELD.items),
  needs_attention: 0,
  busy: null,
  reduced_motion: null,
  appearance: 'system',
}

export const TRAY_SCENES: Record<string, BurrowStatus> = {
  found: tray,
  nothing: { ...tray, found: 0, suggested: 0, suggested_bytes: 0, drawer_items: 0, drawer_bytes: 0 },
  busy: { ...tray, busy: 'moving files into quarantine' },
  first: { ...tray, has_looked: false, last_look_unix: null, found: 0, suggested: 0, suggested_bytes: 0, drawer_items: 0 },
  attention: { ...tray, needs_attention: 1 },
}
