import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react'

import { describeReport, describeReturn } from '@/features/move/phrasing'
import { applySnapshot, isTerminal, seedJob } from '@/features/move/progress'
import { without } from '@/features/move/reviewing'
import type { Level } from '@/features/cleanup/levels'
import { count, bytes } from '@/lib/format'
import {
  api,
  watchBackground,
  watchIntents,
  watchMoves,
  watchRemovals,
  watchScan,
  type IgnoreScope,
} from '@/lib/ipc'
import {
  isScuttleError,
  type BackgroundStatus,
  type Candidate,
  type Category,
  type CautionKind,
  type Drive,
  type Findings,
  type HeldItem,
  type KeepChoice,
  type MovePlan,
  type MoveRequest,
  type MoveSnapshot,
  type Phase,
  type Profile,
  type Progress,
  type Project,
  type PutBack,
  type QuarantineView,
  type RemovalProgress,
  type RootDescription,
  type ScanSummary,
  type Session,
  type Settings,
  type SpaceOverview,
} from '@/lib/types'

import { recall, remember } from './remember'

/**
 * Application state.
 *
 * A context over `useState` rather than a state library: the Rust core is the
 * source of truth for everything that matters, and what lives here is which
 * page is open, what is ticked, and the last answer to each command.
 *
 * The running scan has a context of its own. It says something ten times a
 * second, and only what shows its progress should be drawn again for that.
 */

export type SettingsSection =
  | 'general'
  | 'scanning'
  | 'developer'
  | 'cleanup'
  | 'privacy'
  | 'about'

export type View =
  | { name: 'overview' }
  /** With one project opened, if somebody came for that one. */
  | { name: 'developer'; project?: string }
  /** What the profile takes in, or only one kind or one level of it. */
  | { name: 'cleanup'; category?: Category; level?: Level }
  | { name: 'quarantine' }
  | { name: 'history' }
  | { name: 'storage' }
  | { name: 'organize'; kind?: 'screenshots' | 'installers' }
  | { name: 'organization_history' }
  | { name: 'settings'; section?: SettingsSection }

export type ScanStatus = 'idle' | 'running' | 'done' | 'cancelled' | 'failed'

export interface ScanState {
  status: ScanStatus
  scanId: string | null
  phase: Phase
  progress: Progress
  roots: RootDescription[]
  /** The last few things to turn up, newest first. */
  latest: Candidate[]
  summary: ScanSummary | null
  error: string | null
}

export const EMPTY_SCAN: ScanState = {
  status: 'idle',
  scanId: null,
  phase: { phase: 'preparing' },
  progress: {
    files_seen: 0,
    bytes_seen: 0,
    candidates_found: 0,
    reclaimable_bytes: 0,
    projects_found: 0,
    elapsed_ms: 0,
    current_area: '',
  },
  roots: [],
  latest: [],
  summary: null,
  error: null,
}

/** A short-lived line of feedback. Never a notification, never persistent. */
export interface Note {
  id: number
  text: string
  tone: 'plain' | 'warn'
  /** What could be done about it, e.g. undoing a move. Two at most. */
  actions?: NoteAction[]
}

export interface NoteAction {
  label: string
  run: () => void
}

/**
 * Things about to be removed for good: exactly these, shown by name and size,
 * and nothing else that may arrive in the meantime.
 */
export interface Removal {
  items: HeldItem[]
  running: boolean
  progress: RemovalProgress | null
}

export type SettingsChange = Partial<Settings> | ((current: Settings) => Partial<Settings>)

export interface Store {
  view: View
  go: (view: View) => void

  /** A scan is running. What it says while it does is in `useScan`. */
  scanning: boolean
  startScan: () => Promise<void>
  cancelScan: () => Promise<void>

  /** Everything the last scan found. */
  findings: Findings | null
  /** The part of it the chosen profile covers. */
  scoped: Findings | null
  refreshFindings: () => Promise<boolean>
  profile: Profile
  setProfile: (profile: Profile) => void

  /**
   * What is ticked, on whichever page it was ticked. One selection for all of
   * them, so that several projects and a cache can go in one reviewed move.
   */
  picked: ReadonlySet<string>
  setPicked: (picked: ReadonlySet<string>) => void

  detail: Candidate | null
  openDetail: (candidate: Candidate | null) => void

  held: QuarantineView | null
  refreshHeld: () => Promise<boolean>

  drives: Drive[] | null
  refreshDrives: () => Promise<boolean>

  /** What was done, latest first. Null until it has been asked for. */
  sessions: Session[] | null
  refreshSessions: () => Promise<boolean>

  space: SpaceOverview | null
  refreshSpace: () => Promise<boolean>

  settings: Settings | null
  /** Reports whether the write actually landed. */
  updateSettings: (changes: SettingsChange) => Promise<boolean>

  /**
   * Where background mode stands, as the core reports it. Null until the
   * first answer arrives.
   *
   * Kept apart from `settings` because they answer different questions: the
   * settings are what the user asked for, and this is what the system
   * actually allowed.
   */
  background: BackgroundStatus | null
  refreshBackground: () => Promise<void>
  pauseBackground: (paused: boolean) => Promise<void>
  setLaunchAtLogin: (enabled: boolean) => Promise<void>

  note: Note | null
  say: (text: string, options?: {
    tone?: Note['tone']
    actions?: NoteAction[]
    /** Until it is dismissed or something else has to be said. */
    stay?: boolean
  }) => void
  dismissNote: () => void

  /**
   * The move into quarantine, if there is one to speak of. `snapshot` is the
   * running job or, once it has finished, its outcome — kept until dismissed,
   * so failures stay reachable after the toast is gone. `pending` covers the
   * moment between a click and the first word from the worker, so the
   * interface responds to the click itself.
   */
  move: { snapshot: MoveSnapshot | null; pending: boolean }
  /** True from the click until the outcome is in. Prevents a second start. */
  moving: boolean
  cancelMove: () => Promise<void>
  dismissMove: () => Promise<void>
  /** Try the unfinished findings of the last move again; never the moved ones. */
  retryMove: () => Promise<void>
  /**
   * Take a fresh look at findings that changed or were in use, and show what
   * moving them would do now: the open review once more, or one of its own.
   */
  reviewAgain: (ids: string[]) => Promise<void>
  /** Whether the details of the last move are open. */
  moveDetailsOpen: boolean
  setMoveDetailsOpen: (open: boolean) => void

  /**
   * The move being reviewed, before anything moves. Every way of starting a
   * move opens this first: the exact paths, file or folder, why, what needs
   * acknowledging and what will be refused. `plan` is null while it loads.
   */
  review: { request: MoveRequest; plan: MovePlan | null } | null
  /** Go ahead with the reviewed move, with these cautions accepted. */
  confirmReview: (acknowledged: CautionKind[]) => Promise<void>
  closeReview: () => void
  /** Scuttle is finishing a file operation before it quits. */
  quitting: boolean

  /**
   * All of these open a review of the move; nothing moves until the review
   * is confirmed. What happens after that is reported through `move`.
   */
  quarantine: (candidate: Candidate, memberIndex?: number) => Promise<void>
  quarantineGroup: (candidate: Candidate, keep: KeepChoice) => Promise<void>
  /** Everything Scuttle recommends in the chosen profile. */
  cleanRecommended: () => Promise<void>
  /** Move a selection. `through` is where it was made, for the history. */
  quarantineMany: (ids: string[], through?: Profile) => Promise<void>
  /** Do not bring these up again until there is something new about them. */
  keep: (candidates: Candidate[]) => Promise<void>
  ignore: (candidate: Candidate, scope: IgnoreScope) => Promise<void>
  /** Leave everything in a project alone from now on. */
  excludeProject: (project: Project) => Promise<void>
  /**
   * Put things back where they came from. It does not resolve before they
   * are, and says whether all of it is, so a control can stay disabled until
   * then and the failure can be shown where it happened.
   */
  restore: (ids: string[]) => Promise<boolean>
  /** Everything one cleanup moved that is still in quarantine. */
  restoreSession: (id: string) => Promise<boolean>

  /**
   * What is about to be removed for good, while a person
   * reads what that means or while it happens. Asking moves nothing; only
   * `confirmRemoval` destroys anything.
   */
  removal: Removal | null
  askRemoval: (ids: string[]) => Promise<void>
  confirmRemoval: () => Promise<void>
  closeRemoval: () => void
  reveal: (candidate: Candidate, origin?: boolean) => Promise<void>
}

/**
 * Exported so the dev-only design workbench (`src/dev`) can supply fixture
 * state. Nothing in the shipping application uses it directly.
 */
export const StoreContext = createContext<Store | null>(null)
export const ScanContext = createContext<ScanState>(EMPTY_SCAN)

/** Pages worth coming back to. The rest are places one is on the way to. */
const PAGES = ['overview', 'developer', 'cleanup', 'quarantine', 'history', 'storage'] as const
const PROFILES = ['recommended', 'developer', 'deep_review', 'custom'] as const

const NOTHING: ReadonlySet<string> = new Set()

/** Turn whatever came back from IPC into something worth showing a person. */
function readError(error: unknown): string {
  if (isScuttleError(error)) return error.message
  if (error instanceof Error) return error.message
  if (typeof error === 'string') return error
  return 'Something went wrong, and Scuttle cannot say what.'
}

/** Things that turned up most recently, for the progress to show. */
const LATEST = 5

/** Only recommended things, all of which can go, with nothing to be said first. */
function speaksForItself(plan: MovePlan): boolean {
  return (
    plan.cautions.length === 0 &&
    plan.items.every((item) => item.status !== 'refused' && item.eligibility === 'suggested')
  )
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const [view, setView] = useState<View>(() => ({ name: recall('page', PAGES, 'overview') }))
  const [scan, setScan] = useState<ScanState>(EMPTY_SCAN)
  const [findings, setFindings] = useState<Findings | null>(null)
  const [narrowed, setNarrowed] = useState<Findings | null>(null)
  const [profile, chooseProfile] = useState<Profile>(() =>
    recall('profile', PROFILES, 'recommended'),
  )
  const [picked, setPicked] = useState<ReadonlySet<string>>(NOTHING)
  const [detail, setDetail] = useState<Candidate | null>(null)
  const [held, setHeld] = useState<QuarantineView | null>(null)
  const [drives, setDrives] = useState<Drive[] | null>(null)
  const [sessions, setSessions] = useState<Session[] | null>(null)
  const [space, setSpace] = useState<SpaceOverview | null>(null)
  const [settings, setSettings] = useState<Settings | null>(null)
  const [background, setBackground] = useState<BackgroundStatus | null>(null)
  /** The last background check already pointed at, so it is offered once. */
  const handledReview = useRef<string | null>(null)

  const go = useCallback<Store['go']>((next) => {
    setDetail(null)
    setView(next)
    if ((PAGES as readonly string[]).includes(next.name)) remember('page', next.name)
  }, [])

  const [note, setNote] = useState<Note | null>(null)
  const [moveSnapshot, setMoveSnapshot] = useState<MoveSnapshot | null>(null)
  const [movePending, setMovePending] = useState(false)
  const [moveDetailsOpen, setMoveDetailsOpen] = useState(false)
  const [review, setReview] = useState<Store['review']>(null)
  const [removal, setRemoval] = useState<Removal | null>(null)
  const [quitting, setQuitting] = useState(false)
  // The cautions accepted for the last move, so a retry of what did not move
  // asks for nothing it has not already been told.
  const lastAcknowledged = useRef<CautionKind[]>([])

  const noteId = useRef(0)
  const noteTimer = useRef<number | null>(null)
  const activeScan = useRef<string | null>(null)
  const scanStarting = useRef(false)
  const scanSubscription = useRef<Promise<void> | null>(null)
  const earlyScanEvents = useRef<(() => void)[]>([])
  const settingsWrites = useRef<Promise<unknown>>(Promise.resolve())
  const spaceRequest = useRef<Promise<boolean> | null>(null)
  const spaceVersion = useRef(0)
  const findingsVersion = useRef(0)
  const findingsKey = useRef('')
  const profileRef = useRef(profile)
  const settingsRef = useRef<Settings | null>(null)
  // Mirrors of the move state for use inside event handlers, which must see
  // the latest value without being re-created on every progress event.
  const moveRef = useRef<MoveSnapshot | null>(null)
  const pendingRef = useRef(false)
  // The newest job whose outcome has been dismissed. Nothing at or below it is
  // taken back in: a straggling event from a job someone has already let go
  // of must not bring it back on screen.
  const dismissedJob = useRef(0)

  const say = useCallback<Store['say']>((text, options) => {
    noteId.current += 1
    setNote({ id: noteId.current, text, tone: options?.tone ?? 'plain', actions: options?.actions })
    if (noteTimer.current) window.clearTimeout(noteTimer.current)
    noteTimer.current = options?.stay
      ? null
      // An action needs longer to reach for than a statement does.
      : window.setTimeout(() => setNote(null), options?.actions ? 12_000 : 4600)
  }, [])

  const dismissNote = useCallback(() => setNote(null), [])

  useEffect(() => () => {
    if (noteTimer.current) window.clearTimeout(noteTimer.current)
  }, [])

  const refreshFindings = useCallback(async () => {
    const version = ++findingsVersion.current
    const chosen = profileRef.current
    try {
      const [next, part] = await Promise.all([
        api.findings(),
        chosen === 'deep_review' ? null : api.findings(chosen),
      ])
      if (version !== findingsVersion.current) return true
      setFindings(next)
      setNarrowed(part)
      // What is not there any more cannot stay ticked.
      const there = new Set(next.groups.flatMap((group) => group.items.map((item) => item.id)))
      setPicked((now) => {
        const left = [...now].filter((id) => there.has(id))
        return left.length === now.size ? now : new Set(left)
      })
      const key = JSON.stringify([next.scan_id, next.totals,
        next.groups.map((group) => [group.id, group.count])])
      if (key !== findingsKey.current) {
        findingsKey.current = key
        // An older measurement may still be in flight. Its answer belongs
        // to the old findings and must not overwrite the next measurement.
        spaceVersion.current += 1
        spaceRequest.current = null
        setSpace(null)
      }
      return true
    } catch (error) {
      say(readError(error), { tone: 'warn' })
      return false
    }
  }, [say])

  const setProfile = useCallback<Store['setProfile']>(
    (next) => {
      if (next === profileRef.current) return
      profileRef.current = next
      remember('profile', next)
      chooseProfile(next)
      setDetail(null)
      void refreshFindings()
    },
    [refreshFindings],
  )

  const refreshHeld = useCallback(async () => {
    try {
      setHeld(await api.quarantineList())
      return true
    } catch (error) {
      say(readError(error), { tone: 'warn' })
      return false
    }
  }, [say])

  const refreshDrives = useCallback(async () => {
    try {
      setDrives(await api.drives())
      return true
    } catch (error) {
      say(readError(error), { tone: 'warn' })
      return false
    }
  }, [say])

  const refreshSessions = useCallback(async () => {
    try {
      setSessions(await api.sessions())
      return true
    } catch (error) {
      say(readError(error), { tone: 'warn' })
      return false
    }
  }, [say])

  /** Everything a move, a restore or somebody at a terminal changes. */
  const refreshAll = useCallback(
    () => Promise.all([refreshFindings(), refreshHeld(), refreshDrives(), refreshSessions()]),
    [refreshDrives, refreshFindings, refreshHeld, refreshSessions],
  )

  const refreshSpace = useCallback(() => {
    // Asked for twice in one render, it is still measured once.
    if (spaceRequest.current) return spaceRequest.current
    const version = spaceVersion.current
    const request = (async () => {
      try {
        const next = await api.space()
        if (version === spaceVersion.current) setSpace(next)
        return true
      } catch (error) {
        say(readError(error), { tone: 'warn' })
        return false
      } finally {
        if (version === spaceVersion.current) spaceRequest.current = null
      }
    })()
    spaceRequest.current = request
    return request
  }, [say])

  // One subscription for the whole app lifetime. Events carry a scan id and
  // anything from a superseded scan is dropped.
  useEffect(() => {
    let dispose: (() => void) | undefined
    let cancelled = false

    // The worker can emit even its final event before the call's response
    // supplies the id. Hold those events until the response identifies them.
    const receive = (scanId: string, apply: () => void) => {
      const deliver = () => {
        if (!cancelled && activeScan.current === scanId) apply()
      }
      if (scanStarting.current) earlyScanEvents.current.push(deliver)
      else deliver()
    }
    const subscription = watchScan({
      onPhase: (phase, scanId) => {
        receive(scanId, () => setScan((previous) => ({ ...previous, phase })))
      },
      onProgress: (progress, scanId) => {
        receive(scanId, () => setScan((previous) => ({ ...previous, progress })))
      },
      onFound: (candidate, scanId) => {
        receive(scanId, () => setScan((previous) => ({
          ...previous,
          latest: [candidate, ...previous.latest].slice(0, LATEST),
        })))
      },
      onDone: (summary, scanId) => {
        receive(scanId, () => {
          activeScan.current = null
          const failed = 'error' in summary && summary.error !== undefined
          setScan((previous) => ({
            ...previous,
            status: failed ? 'failed' : summary.cancelled ? 'cancelled' : 'done',
            summary: failed ? null : summary,
            error: failed ? readError((summary as { error: unknown }).error) : null,
          }))
          void refreshFindings()
          void refreshDrives()
        })
      },
    }).then((off) => {
      if (cancelled) off()
      else dispose = off
    })
    scanSubscription.current = subscription
    void subscription.catch((error) => {
      if (!cancelled) say(readError(error), { tone: 'warn' })
    })

    return () => {
      cancelled = true
      dispose?.()
    }
  }, [refreshDrives, refreshFindings, say])

  // Initial load.
  useEffect(() => {
    void (async () => {
      try {
        setSettings(await api.settings())
      } catch (error) {
        say(readError(error), { tone: 'warn' })
      }
      await refreshAll()
      const about = await api.about().catch(() => null)
      if (about?.started_over) {
        say(
          'Scuttle’s database was damaged, so it has started a new one. Everything in ' +
            'quarantine is still there. Settings and exclusions are back to their defaults.',
          { tone: 'warn', stay: true },
        )
      }
    })()
  }, [refreshAll, say])

  useEffect(() => {
    settingsRef.current = settings
  }, [settings])

  // The command line works on the same database. Coming back to the window is
  // when somebody would notice that it changed.
  useEffect(() => {
    let last: number | null = null
    let stopped = false
    const look = () => {
      if (document.visibilityState !== 'visible') return
      void api
        .dataVersion()
        .then((version) => {
          if (stopped) return
          if (last !== null && version !== last) void refreshAll()
          last = version
        })
        .catch(() => undefined)
    }
    look()
    window.addEventListener('focus', look)
    document.addEventListener('visibilitychange', look)
    return () => {
      stopped = true
      window.removeEventListener('focus', look)
      document.removeEventListener('visibilitychange', look)
    }
  }, [refreshAll])

  const startScan = useCallback(async () => {
    if (scanStarting.current || activeScan.current) return
    scanStarting.current = true
    earlyScanEvents.current = []
    setScan({ ...EMPTY_SCAN, status: 'running' })
    try {
      await scanSubscription.current
      const started = await api.scan()
      activeScan.current = started.scan_id
      setScan((previous) => ({
        ...previous,
        scanId: started.scan_id,
        roots: started.roots,
      }))
      scanStarting.current = false
      const events = earlyScanEvents.current
      earlyScanEvents.current = []
      events.forEach((deliver) => deliver())
    } catch (error) {
      activeScan.current = null
      setScan({ ...EMPTY_SCAN, status: 'failed', error: readError(error) })
    } finally {
      scanStarting.current = false
      earlyScanEvents.current = []
    }
  }, [])

  const cancelScan = useCallback(async () => {
    try {
      await api.cancelScan()
    } catch (error) {
      say(readError(error), { tone: 'warn' })
    }
  }, [say])

  const updateSettings = useCallback<Store['updateSettings']>(
    (changes) => {
      // Merge against the latest saved preferences, inside one queue. Rapid
      // clicks must not send two whole copies of the same old settings.
      const write = settingsWrites.current.then(async () => {
        try {
          const latest = await api.settings()
          const patch = typeof changes === 'function' ? changes(latest) : changes
          setSettings(await api.saveSettings({ ...latest, ...patch }))
          return true
        } catch (error) {
          say(readError(error), { tone: 'warn' })
          return false
        }
      })
      settingsWrites.current = write
      return write
    },
    [say],
  )

  /**
   * Take a status update, and act on it if it carries news.
   *
   * A background check that found something sets `pending_review`, and
   * opening the window is the moment to point at it, but only from the
   * overview. Pulling somebody out of a list they are halfway through
   * would be worse than saying nothing at all. Either way it is offered once:
   * the core is told the user has seen it, and `handled` stops a second
   * status arriving before that lands from redirecting again.
   */
  const applyBackground = useCallback(
    (status: BackgroundStatus | null) => {
      setBackground(status)

      const pending = status?.pending_review
      if (!pending || handledReview.current === pending) return
      handledReview.current = pending

      void api.clearPendingReview().catch(() => undefined)
      void refreshFindings().then(() => {
        setDetail(null)
        setView((current) => (current.name === 'overview' ? { name: 'cleanup' } : current))
      })
    },
    [refreshFindings],
  )

  const refreshBackground = useCallback(async () => {
    try {
      applyBackground(await api.backgroundStatus())
    } catch {
      // Background mode is an extra. Failing to read its status must never
      // cost the user the rest of the application, and there is nothing here
      // worth interrupting them about.
      applyBackground(null)
    }
  }, [applyBackground])

  const pauseBackground = useCallback<Store['pauseBackground']>(
    async (paused) => {
      try {
        setBackground(await api.pauseBackground(paused))
      } catch (error) {
        say(readError(error), { tone: 'warn' })
      }
    },
    [say],
  )

  const setLaunchAtLogin = useCallback<Store['setLaunchAtLogin']>(
    async (enabled) => {
      const write = settingsWrites.current.then(async () => {
        try {
          // The answer is what the system did, not what was asked. A setting
          // that claims to be on while the platform refused is worse than one
          // that admits it could not.
          const actual = await api.setLaunchAtLogin(enabled)
          setSettings((previous) =>
            previous ? { ...previous, launch_at_login: actual } : previous,
          )
          if (enabled && !actual) {
            say('The system did not allow that, so it is still off.', { tone: 'warn' })
          }
        } catch (error) {
          say(readError(error), { tone: 'warn' })
        }
        await refreshBackground()
      })
      settingsWrites.current = write
      await write
    },
    [refreshBackground, say],
  )

  const askRemoval = useCallback<Store['askRemoval']>(
    async (ids) => {
      try {
        // Fresh from the core: what is shown is what would go.
        const now = await api.quarantineList()
        setHeld(now)
        const items = now.items.filter((item) => ids.includes(item.id) && item.connected)
        if (items.length === 0) {
          say('None of that is in quarantine any more.', { tone: 'warn' })
          return
        }
        setRemoval({ items, running: false, progress: null })
      } catch (error) {
        say(readError(error), { tone: 'warn' })
      }
    },
    [say],
  )

  const closeRemoval = useCallback(
    () => setRemoval((current) => (current?.running ? current : null)),
    [],
  )

  const confirmRemoval = useCallback<Store['confirmRemoval']>(async () => {
    if (!removal || removal.running) return
    setRemoval({ ...removal, running: true })
    let dispose: (() => void) | undefined
    try {
      dispose = await watchRemovals((progress) =>
        setRemoval((current) => (current?.running ? { ...current, progress } : current)),
      ).catch(() => undefined)
      const outcome = await api.removePermanently(removal.items.map((item) => item.id))
      if (outcome.failed.length > 0) {
        say(
          `${bytes(outcome.bytes)} freed. ${count(outcome.failed.length, 'item')} could not be removed: ${outcome.failed[0]!.reason}`,
          { tone: 'warn' },
        )
      } else {
        say(`${bytes(outcome.bytes)} freed.`)
      }
    } catch (error) {
      say(readError(error), { tone: 'warn' })
    } finally {
      dispose?.()
      setRemoval(null)
      setSpace(null)
      await Promise.all([refreshHeld(), refreshDrives(), refreshSessions()])
    }
  }, [refreshDrives, refreshHeld, refreshSessions, removal, say])

  const putBack = useCallback(
    async (work: () => Promise<PutBack[]>) => {
      try {
        const { text, whole } = describeReturn(await work())
        await refreshAll()
        say(text, whole ? undefined : { tone: 'warn' })
        return whole
      } catch (error) {
        say(readError(error), { tone: 'warn' })
        return false
      }
    },
    [refreshAll, say],
  )
  const restore = useCallback<Store['restore']>((ids) => putBack(() => api.restore(ids)), [putBack])
  const restoreSession = useCallback<Store['restoreSession']>(
    (id) => putBack(() => api.restoreSession(id)),
    [putBack],
  )

  /**
   * Take a snapshot from the worker — live, or fetched to catch up — and fold
   * it into what is known. Only a live transition into a finished state speaks
   * and refreshes: a snapshot fetched later about something that ended earlier
   * updates the picture and stays quiet.
   */
  const applyMove = useCallback(
    (incoming: MoveSnapshot, live: boolean) => {
      if (incoming.job_id <= dismissedJob.current) return
      const before = moveRef.current
      const next = applySnapshot(before, incoming)
      if (next === before || next === null) return
      moveRef.current = next
      setMoveSnapshot(next)
      pendingRef.current = false
      setMovePending(false)

      const justFinished =
        isTerminal(next.phase) &&
        !(before !== null && before.job_id === next.job_id && isTerminal(before.phase))
      if (!live || !justFinished) return

      setPicked(NOTHING)
      void refreshAll()
      if (next.report) {
        const outcome = describeReport(next.report)
        const actions: NoteAction[] = []
        const held = next.report.findings.flatMap((f) => (f.record_id ? [f.record_id] : []))
        if (outcome.hasDetails) {
          actions.push({ label: 'Details', run: () => setMoveDetailsOpen(true) })
        } else if (held.length > 0) {
          actions.push({
            label: 'Undo',
            run: () => {
              // The list is brought up to date with it, which can take a moment.
              say('Restoring…', { stay: true })
              void restore(held)
            },
          })
        }
        if (held.length > 0) {
          actions.push({ label: 'Free the space…', run: () => void askRemoval(held) })
        }
        say(outcome.headline, {
          tone: outcome.tone,
          actions: actions.length > 0 ? actions : undefined,
        })
        // A clean finish leaves nothing to look at, so nothing is kept. Anything
        // else stays in the header until it is dealt with or dismissed.
        if (next.report.outcome === 'completed' && !outcome.hasDetails) {
          dismissedJob.current = next.job_id
          moveRef.current = null
          setMoveSnapshot(null)
          void api.dismissMove().catch(() => undefined)
        }
      }
    },
    [askRemoval, refreshAll, restore, say],
  )

  // One subscription for the app's lifetime, plus a catch-up on load and
  // whenever the window comes back: events are not replayed, so a listener
  // that was not there for them asks where things stand instead.
  useEffect(() => {
    let dispose: (() => void) | undefined
    let stopped = false
    const catchUp = () => {
      void api
        .moveStatus()
        .then((snapshot) => {
          if (snapshot && !stopped) applyMove(snapshot, false)
        })
        .catch(() => undefined)
    }

    watchMoves((snapshot) => applyMove(snapshot, true)).then((off) => {
      if (stopped) off()
      else {
        dispose = off
        catchUp()
      }
    }).catch((error) => {
      if (!stopped) say(readError(error), { tone: 'warn' })
    })
    const onVisible = () => {
      if (document.visibilityState === 'visible') catchUp()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      stopped = true
      dispose?.()
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [applyMove, say])

  // The tray menu cannot navigate or start a scan itself; it says what it
  // wants and this decides what that means, so there is one place that owns
  // where the window goes.
  useEffect(() => {
    let dispose: (() => void) | undefined
    let stopped = false
    watchIntents((intent) => {
      if (stopped) return
      if (intent === 'settings') go({ name: 'settings' })
      if (intent === 'drawer') go({ name: 'quarantine' })
      if (intent === 'quitting') setQuitting(true)
      if (intent === 'rummage') {
        go({ name: 'overview' })
        void startScan()
      }
    }).then((off) => {
      if (stopped) off()
      else dispose = off
    }).catch((error) => {
      if (!stopped) say(readError(error), { tone: 'warn' })
    })
    return () => {
      stopped = true
      dispose?.()
    }
  }, [go, say, startScan])

  // Background status, on the same arrangement as moves: one subscription,
  // plus a catch-up whenever the window comes back. A window that was hidden
  // missed every event sent while it was away, and polling for them would be
  // exactly the cost this feature is supposed to avoid.
  useEffect(() => {
    let dispose: (() => void) | undefined
    let stopped = false

    watchBackground((status) => {
      if (!stopped) applyBackground(status)
    }).then((off) => {
      if (stopped) off()
      else {
        dispose = off
        void refreshBackground()
      }
    }).catch(() => undefined)

    const onVisible = () => {
      if (document.visibilityState === 'visible') void refreshBackground()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      stopped = true
      dispose?.()
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [applyBackground, refreshBackground])

  /**
   * Start a move. The interface answers the click at once — `pending` flips
   * before anything is sent — and a second start while one is running is
   * refused here as well as in the core.
   */
  const startMove = useCallback(
    async (request: MoveRequest): Promise<boolean> => {
      const running = moveRef.current !== null && !isTerminal(moveRef.current.phase)
      if (running || pendingRef.current) return false
      pendingRef.current = true
      setMovePending(true)
      setDetail(null)
      setMoveDetailsOpen(false)
      try {
        const { job_id } = await api.startMove(request)
        // Events may already have arrived, even the last one; only fill in
        // what is still missing.
        const seeded = job_id > dismissedJob.current ? seedJob(moveRef.current, job_id) : moveRef.current
        if (seeded !== moveRef.current) {
          moveRef.current = seeded
          setMoveSnapshot(seeded)
        }
        return true
      } catch (error) {
        pendingRef.current = false
        setMovePending(false)
        say(readError(error), { tone: 'warn' })
        if (isScuttleError(error) && error.code === 'busy') {
          void api
            .moveStatus()
            .then((snapshot) => snapshot && applyMove(snapshot, false))
            .catch(() => undefined)
        }
        return false
      }
    },
    [applyMove, say],
  )

  const cancelMove = useCallback(async () => {
    try {
      await api.cancelMove()
    } catch (error) {
      say(readError(error), { tone: 'warn' })
    }
  }, [say])

  const dismissMove = useCallback(async () => {
    const current = moveRef.current
    if (current === null || !isTerminal(current.phase)) return
    dismissedJob.current = current.job_id
    moveRef.current = null
    setMoveSnapshot(null)
    setMoveDetailsOpen(false)
    try {
      await api.dismissMove()
    } catch {
      /* the interface has already let go; the core forgets on the next job */
    }
  }, [])

  const retryMove = useCallback(async () => {
    const report = moveRef.current?.report
    if (!report) return
    const ids = describeReport(report).retryIds
    if (ids.length === 0) return
    setMoveDetailsOpen(false)
    await startMove({
      kind: 'selection',
      ids,
      retry: true,
      acknowledged: lastAcknowledged.current,
    })
  }, [startMove])

  /**
   * Open the review of a move. The core works out what it would do — reading
   * only — and the sheet shows it; nothing moves until `confirmReview`.
   * `outdated` is looked at again before anything is said about it.
   */
  const reviewMove = useCallback(
    async (request: MoveRequest, outdated: string[] = []) => {
      const quick = settingsRef.current?.confirm_moves === 'when_needed' && outdated.length === 0
      if (moveRef.current !== null && !isTerminal(moveRef.current.phase)) {
        say('Another move is still running. Wait for it to finish.', { tone: 'warn' })
        return
      }
      setReview({ request, plan: null })
      try {
        let left: MoveRequest | null = request
        if (outdated.length > 0) {
          const fresh = await api.refreshFindings(outdated)
          await refreshFindings()
          left = without(request, outdated.filter((id) => !fresh.some((c) => c.id === id)))
        }
        const plan = left && (await api.previewMove(left))
        const next = left && plan && plan.items.length > 0 ? { request: left, plan } : null
        if (!next) say('None of that is there to move any more.')
        if (quick && next && speaksForItself(next.plan)) {
          setReview((current) => (current?.request === request ? null : current))
          lastAcknowledged.current = []
          await startMove(next.request)
          return
        }
        setReview((current) => (current?.request === request ? next : current))
      } catch (error) {
        setReview(null)
        say(readError(error), { tone: 'warn' })
      }
    },
    [refreshFindings, say, startMove],
  )

  const reviewAgain = useCallback<Store['reviewAgain']>(
    async (ids) => {
      if (ids.length === 0) return
      // A request of its own: what was accepted for the old one was accepted
      // for something else.
      const request: MoveRequest = review ? { ...review.request } : { kind: 'selection', ids }
      await reviewMove(request, ids)
    },
    [review, reviewMove],
  )

  const confirmReview = useCallback<Store['confirmReview']>(
    async (acknowledged) => {
      const current = review
      if (!current?.plan) return
      setReview(null)
      lastAcknowledged.current = acknowledged
      const request = current.request
      // A sweep carries no acknowledgements: it only ever takes what needs none.
      const withAck: MoveRequest =
        request.kind === 'confident' ? request : { ...request, acknowledged }
      await startMove(withAck)
    },
    [review, startMove],
  )

  const closeReview = useCallback(() => setReview(null), [])

  const quarantine = useCallback<Store['quarantine']>(
    async (candidate, memberIndex) => {
      await reviewMove(
        memberIndex === undefined
          ? { kind: 'single', id: candidate.id }
          : { kind: 'member', id: candidate.id, member_index: memberIndex },
      )
    },
    [reviewMove],
  )

  const quarantineGroup = useCallback<Store['quarantineGroup']>(
    async (candidate, keepWhich) => {
      await reviewMove({ kind: 'group', id: candidate.id, keep: keepWhich })
    },
    [reviewMove],
  )

  const cleanRecommended = useCallback<Store['cleanRecommended']>(
    async () => {
      await reviewMove({ kind: 'confident', category: null, profile: profileRef.current })
    },
    [reviewMove],
  )

  const quarantineMany = useCallback<Store['quarantineMany']>(
    async (ids, through) => {
      if (ids.length === 0) return
      await reviewMove({ kind: 'selection', ids, profile: through ?? profileRef.current })
    },
    [reviewMove],
  )

  const keep = useCallback<Store['keep']>(
    async (candidates) => {
      if (candidates.length === 0) return
      try {
        await api.keep(candidates.map((candidate) => candidate.id))
        setDetail(null)
        await refreshFindings()
        const only = candidates.length === 1 ? candidates[0]! : null
        say(
          only
            ? `Keeping ${only.display_name}. It is listed again only if it changes.`
            : `Keeping ${count(candidates.length, 'item')}. They are listed again only if they change.`,
        )
      } catch (error) {
        say(readError(error), { tone: 'warn' })
      }
    },
    [refreshFindings, say],
  )

  const ignore = useCallback<Store['ignore']>(
    async (candidate, scope) => {
      try {
        await api.ignore(candidate.id, scope)
        setDetail(null)
        await refreshFindings()
        const what = {
          path: candidate.display_name,
          app: candidate.associated_app ?? candidate.display_name,
          origin: candidate.details.origin?.name ?? candidate.display_name,
          category: 'Everything in that category',
        }[scope]
        say(`${what} is excluded from now on. Undo that in Settings, under Privacy.`)
      } catch (error) {
        say(readError(error), { tone: 'warn' })
      }
    },
    [refreshFindings, say],
  )

  const excludeProject = useCallback<Store['excludeProject']>(
    async (project) => {
      try {
        await api.excludeProject(project.id)
        setDetail(null)
        await refreshFindings()
        say(`${project.name} is excluded from now on. Undo that in Settings, under Privacy.`)
      } catch (error) {
        say(readError(error), { tone: 'warn' })
      }
    },
    [refreshFindings, say],
  )

  const reveal = useCallback<Store['reveal']>(
    async (candidate, origin) => {
      try {
        await api.reveal(candidate.id, origin)
      } catch (error) {
        say(readError(error), { tone: 'warn' })
      }
    },
    [say],
  )

  /**
   * The list leaves out how a finding is made up; opening one asks for the
   * rest. What is already known is shown at once.
   */
  const openDetail = useCallback<Store['openDetail']>((candidate) => {
    setDetail(candidate)
    if (candidate?.target_kind !== 'set') return
    void api
      .finding(candidate.id)
      .then((whole) =>
        setDetail((current) =>
          current?.id === whole.id ? { ...current, details: whole.details } : current,
        ),
      )
      .catch(() => undefined)
  }, [])

  const move = useMemo(
    () => ({ snapshot: moveSnapshot, pending: movePending }),
    [moveSnapshot, movePending],
  )
  const moving =
    movePending || (moveSnapshot !== null && !isTerminal(moveSnapshot.phase))

  const scanning = scan.status === 'running'
  const scoped = profile === 'deep_review' ? findings : narrowed

  const value = useMemo<Store>(
    () => ({
      view,
      go,
      scanning,
      startScan,
      cancelScan,
      findings,
      scoped,
      refreshFindings,
      profile,
      setProfile,
      picked,
      setPicked,
      detail,
      openDetail,
      held,
      refreshHeld,
      drives,
      refreshDrives,
      sessions,
      refreshSessions,
      space,
      refreshSpace,
      settings,
      updateSettings,
      background,
      refreshBackground,
      pauseBackground,
      setLaunchAtLogin,
      note,
      say,
      dismissNote,
      move,
      moving,
      cancelMove,
      dismissMove,
      retryMove,
      reviewAgain,
      moveDetailsOpen,
      setMoveDetailsOpen,
      review,
      confirmReview,
      closeReview,
      quitting,
      quarantine,
      quarantineGroup,
      cleanRecommended,
      quarantineMany,
      keep,
      ignore,
      excludeProject,
      restore,
      restoreSession,
      removal,
      askRemoval,
      confirmRemoval,
      closeRemoval,
      reveal,
    }),
    [
      view, go, scanning, startScan, cancelScan, findings, scoped, refreshFindings, profile,
      setProfile, picked, detail, openDetail, held, refreshHeld, drives, refreshDrives,
      sessions, refreshSessions, space, refreshSpace, settings, updateSettings, background,
      refreshBackground, pauseBackground, setLaunchAtLogin, note, say, dismissNote, move, moving,
      cancelMove, dismissMove, retryMove, reviewAgain, moveDetailsOpen, review, confirmReview,
      closeReview, quitting, quarantine, quarantineGroup, cleanRecommended, quarantineMany, keep,
      ignore, excludeProject, restore, restoreSession, removal, askRemoval, confirmRemoval,
      closeRemoval, reveal,
    ],
  )

  return (
    <StoreContext.Provider value={value}>
      <ScanContext.Provider value={scan}>{children}</ScanContext.Provider>
    </StoreContext.Provider>
  )
}

/** The running scan, or how the last one of this session ended. */
export function useScan(): ScanState {
  return useContext(ScanContext)
}

export function useStore(): Store {
  const store = useContext(StoreContext)
  if (!store) throw new Error('useStore was called outside the provider')
  return store
}
