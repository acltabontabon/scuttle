/**
 * The only place the frontend talks to Rust.
 *
 * Two rules:
 *  - Everything is addressed by id. There is no wrapper here that takes a
 *    filesystem path and asks the backend to do something with it.
 *  - Errors come back as `ScuttleError`, so callers can react to `stale` or
 *    `refused` specifically instead of matching on prose.
 */

import type { OrganizationKind, OrganizationGrouping, OrganizationInventory, OrganizationPreference, OrganizationDestination, OrganizationPlan, OrganizationBatch } from '@/features/organization/types'

import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

import type {
  BackgroundStatus,
  Candidate,
  DryRunReport,
  DependencyCacheReport,
  Drive,
  Findings,
  IgnoredEntry,
  MovePlan,
  MoveRequest,
  MoveSnapshot,
  Phase,
  Profile,
  Progress,
  ProjectNow,
  PurgeOutcome,
  QuarantineView,
  RemovalProgress,
  PutBack,
  RootDescription,
  RummageStarted,
  ScanSummary,
  Session,
  Settings,
  SpaceOverview,
  UpdateSnapshot,
} from './types'

const EVENTS = {
  phase: 'scuttle://phase',
  progress: 'scuttle://progress',
  found: 'scuttle://found',
  done: 'scuttle://done',
  move: 'scuttle://move',
  /** How far removing things for good has come. */
  removal: 'scuttle://removal',
  background: 'scuttle://background',
  /** The whole state of updating, sent whole whenever any of it changes. */
  update: 'scuttle://update',
  /** Something the tray asked the window to do. */
  intent: 'scuttle://intent',
} as const

export type WebPage = 'website' | 'source' | 'license' | 'issues'

/** How much to stop mentioning: one thing, or everything it belongs to. */
export type IgnoreScope = 'path' | 'app' | 'category' | 'origin'

/** Scan events all carry the id of the scan they belong to. */
type WithScan<T> = T & { scan_id: string }

export const api = {
  organizationInventory: () => invoke<OrganizationInventory>('organization_inventory'),
  organizationPreference: (kind: OrganizationKind) => invoke<OrganizationPreference>('organization_preference', { kind }),
  chooseOrganizationDestination: () => invoke<OrganizationDestination | null>('choose_organization_destination'),
  planOrganization: (kind: OrganizationKind, ids: string[], destinationId: string, grouping: OrganizationGrouping) => invoke<OrganizationPlan>('plan_organization', { kind, ids, destinationId, grouping }),
  startOrganization: (planId: string) => invoke<OrganizationBatch>('start_organization', { planId }),
  undoOrganization: (id: string) => invoke<OrganizationBatch>('undo_organization', { id }),
  organizationStatus: (id: string) => invoke<OrganizationBatch>('organization_status', { id }),
  organizationHistory: (offset = 0) => invoke<OrganizationBatch[]>('organization_history', { offset }),
  cancelOrganization: (id: string) => invoke<void>('cancel_organization', { id }),
  organizationThumbnail: (id: string) => invoke<string | null>('organization_thumbnail', { id }),
  revealOrganization: (id: string) => invoke<void>('reveal_organization', { id }),
  dependencyCachePreview: () => invoke<DependencyCacheReport>('dependency_cache_preview'),
  cancelDependencyCachePreview: () => invoke<void>('cancel_dependency_cache_preview'),
  developerRoots: () => invoke<string[]>('developer_roots'),
  /** The system's own folder picker. Null when nothing was chosen. */
  chooseFolder: () => invoke<string | null>('choose_folder'),
  /** Looks where Settings says; there is no other way to choose a place. */
  scan: () => invoke<RummageStarted>('rummage'),
  cancelScan: () => invoke<boolean>('cancel_rummage'),

  /** What the last scan found, all of it or what a profile covers. */
  findings: (profile?: Profile) => invoke<Findings>('findings', { profile: profile ?? null }),
  finding: (id: string) => invoke<Candidate>('finding', { id }),

  drives: () => invoke<Drive[]>('drives'),
  /** Asked when a project is opened: what is running in it at this moment. */
  projectNow: (id: string) => invoke<ProjectNow>('project_now', { id }),
  revealProject: (id: string) => invoke<void>('reveal_project', { id }),
  /** Leave everything in a project alone from now on. Undone in Settings. */
  excludeProject: (id: string) => invoke<void>('exclude_project', { id }),

  /**
   * Start moving findings into quarantine. Returns as soon as the work has
   * been handed to a worker; progress arrives on the move channel, and
   * `moveStatus` tells a listener that missed it where things stand.
   *
   * Findings are named by id, never by path. Which are eligible for a sweep is
   * the core's decision, so there is no request shape that can ask for a
   * risky one to be swept up with the safe ones; a hand-picked selection may
   * name any finding the person ticked, and the core's safety gate still
   * checks every one against the live filesystem.
   */
  startMove: (request: MoveRequest) => invoke<{ job_id: number }>('start_move', { request }),
  /**
   * What a move would do — exact paths, file or folder, why, what needs
   * acknowledging and what will be refused. Reads only; moves nothing.
   */
  previewMove: (request: MoveRequest) => invoke<MovePlan>('preview_move', { request }),
  cancelMove: () => invoke<boolean>('cancel_move'),
  /** The running move's snapshot, or the last finished one's until dismissed. */
  moveStatus: () => invoke<MoveSnapshot | null>('move_status'),
  dismissMove: () => invoke<void>('dismiss_move'),
  /**
   * Take a fresh look at findings that have changed since they were scanned,
   * so they can be reviewed and chosen again. Moves nothing.
   */
  refreshFindings: (ids: string[]) => invoke<Candidate[]>('refresh_findings', { ids }),
  quarantineList: () => invoke<QuarantineView>('quarantine_list'),
  restore: (ids: string[]) => invoke<PutBack[]>('restore', { ids }),
  /** Everything one cleanup moved that is still in quarantine. */
  restoreSession: (id: string) => invoke<PutBack[]>('restore_session', { id }),
  /**
   * Remove things from quarantine for good. This is the only call that gives
   * disk space back: quarantining is a move. It takes exactly what somebody
   * was shown and confirmed, never "everything".
   */
  removePermanently: (ids: string[]) => invoke<PurgeOutcome>('remove_permanently', { ids }),

  keep: (ids: string[]) => invoke<void>('keep', { ids }),
  ignore: (id: string, scope: IgnoreScope) => invoke<void>('ignore', { id, scope }),
  ignored: () => invoke<IgnoredEntry[]>('ignored'),
  stopIgnoring: (kind: IgnoredEntry['kind'], value: string) =>
    invoke<void>('stop_ignoring', { kind, value }),
  clearIgnores: () => invoke<void>('clear_ignores'),

  /** `origin` shows the whole project or game a finding belongs to. */
  reveal: (id: string, origin = false) => invoke<void>('reveal', { id, origin }),
  revealQuarantined: (id: string) => invoke<void>('reveal_quarantined', { id }),
  revealQuarantineRoot: () => invoke<void>('reveal_quarantine_root'),
  /** One of Scuttle's own pages, in the browser. The core knows the address. */
  openPage: (page: WebPage) => invoke<void>('open_page', { page }),

  space: () => invoke<SpaceOverview>('space'),
  settings: () => invoke<Settings>('settings'),
  saveSettings: (settings: Settings) => invoke<Settings>('save_settings', { settings }),
  suggestedRoots: () => invoke<RootDescription[]>('suggested_roots'),
  sessions: () => invoke<Session[]>('sessions'),
  clearHistory: () => invoke<void>('clear_history'),
  /** Forget what scans found. Quarantine, settings and exclusions stay. */
  clearScans: () => invoke<void>('clear_scans'),
  /**
   * A number that changes when another program, which is to say the command
   * line, wrote to Scuttle's database.
   */
  dataVersion: () => invoke<number>('data_version'),
  dryRun: () => invoke<DryRunReport>('dry_run'),
  about: () =>
    invoke<{
      version: string
      platform: string
      quarantine_root: string
      /** The database was damaged, and this run began a new one. */
      started_over?: boolean
    }>('about'),

  backgroundStatus: () => invoke<BackgroundStatus>('background_status'),

  /**
   * Pause until the start of tomorrow, or start again now.
   *
   * The offset goes with it because the core has no business deciding what day
   * it is where the user lives.
   */
  pauseBackground: (paused: boolean) =>
    invoke<BackgroundStatus>('pause_background', {
      paused,
      utcOffsetSecs: -new Date().getTimezoneOffset() * 60,
    }),

  /** Returns what the system actually did, not what was asked for. */
  setLaunchAtLogin: (enabled: boolean) => invoke<boolean>('set_launch_at_login', { enabled }),

  /** Asked for only when the user turns notifications on. */
  requestNotificationPermission: () => invoke<boolean>('request_notification_permission'),

  clearPendingReview: () => invoke<void>('clear_pending_review'),

  // ---- updates ---------------------------------------------------------
  //
  // Each of these returns the whole snapshot, and the same snapshot arrives as
  // an event. Installing is refused with the `busy` code while anything is
  // changing files; the reason is in the snapshot's `blocked` as well.
  updateStatus: () => invoke<UpdateSnapshot>('update_status'),
  /** `manual` is what makes a failed check worth showing. */
  checkForUpdate: (manual: boolean) => invoke<UpdateSnapshot>('check_for_update', { manual }),
  downloadUpdate: () => invoke<UpdateSnapshot>('download_update'),
  installUpdate: () => invoke<UpdateSnapshot>('install_update'),
  dismissUpdate: () => invoke<UpdateSnapshot>('dismiss_update'),
}

/** Subscribe to things being removed for good. */
export async function watchRemovals(
  onProgress: (progress: RemovalProgress) => void,
): Promise<UnlistenFn> {
  return listen<RemovalProgress>(EVENTS.removal, ({ payload }) => onProgress(payload))
}

/** Subscribe to updating. */
export async function watchUpdates(
  onSnapshot: (snapshot: UpdateSnapshot) => void,
): Promise<UnlistenFn> {
  return listen<UpdateSnapshot>(EVENTS.update, ({ payload }) => onSnapshot(payload))
}

/** Subscribe to background-mode status. */
export async function watchBackground(
  onStatus: (status: BackgroundStatus) => void,
): Promise<UnlistenFn> {
  return listen<BackgroundStatus>(EVENTS.background, ({ payload }) => onStatus(payload))
}

/** Things the tray menu asks the window to do. */
export type Intent = 'rummage' | 'settings' | 'drawer' | 'quitting'

export async function watchIntents(onIntent: (intent: Intent) => void): Promise<UnlistenFn> {
  return listen<string>(EVENTS.intent, ({ payload }) => {
    if (
      payload === 'rummage' ||
      payload === 'settings' ||
      payload === 'drawer' ||
      payload === 'quitting'
    )
      onIntent(payload)
  })
}

/** Subscribe to a whole scan. Returns a single unsubscribe function. */
export async function watchScan(handlers: {
  onPhase?: (phase: Phase, scanId: string) => void
  onProgress?: (progress: Progress, scanId: string) => void
  onFound?: (candidate: Candidate, scanId: string) => void
  onDone?: (summary: ScanSummary & { error?: unknown }, scanId: string) => void
}): Promise<UnlistenFn> {
  const subscriptions = await Promise.allSettled([
    listen<WithScan<Phase>>(EVENTS.phase, ({ payload }) => {
      const { scan_id, ...phase } = payload
      handlers.onPhase?.(phase as Phase, scan_id)
    }),
    listen<WithScan<Progress>>(EVENTS.progress, ({ payload }) => {
      const { scan_id, ...progress } = payload
      handlers.onProgress?.(progress as Progress, scan_id)
    }),
    listen<WithScan<Candidate>>(EVENTS.found, ({ payload }) => {
      const { scan_id, ...candidate } = payload
      handlers.onFound?.(candidate as Candidate, scan_id)
    }),
    listen<WithScan<ScanSummary>>(EVENTS.done, ({ payload }) => {
      const { scan_id, ...summary } = payload
      handlers.onDone?.(summary as ScanSummary, scan_id)
    }),
  ])

  const unlisteners: UnlistenFn[] = subscriptions.flatMap((result) =>
    result.status === 'fulfilled' ? [result.value] : [],
  )
  const failed = subscriptions.find((result) => result.status === 'rejected')
  if (failed?.status === 'rejected') {
    unlisteners.forEach((off) => off())
    throw failed.reason
  }

  return () => unlisteners.forEach((off) => off())
}

/**
 * Subscribe to move snapshots. Delivery may be delayed, repeated or reordered;
 * the receiver is expected to keep only what is newer than what it has (see
 * `features/move/progress.ts`).
 */
export async function watchMoves(onSnapshot: (snapshot: MoveSnapshot) => void): Promise<UnlistenFn> {
  return listen<MoveSnapshot>(EVENTS.move, ({ payload }) => onSnapshot(payload))
}
