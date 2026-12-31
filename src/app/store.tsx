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
import type { Level } from '@/features/findings/levels'
import { bytes } from '@/lib/format'
import {
  api,
  watchBackground,
  watchIntents,
  watchMoves,
  watchRemovals,
  watchRummage,
  type IgnoreScope,
} from '@/lib/ipc'
import {
  isScuttleError,
  type BackgroundStatus,
  type Candidate,
  type Category,
  type CautionKind,
  type Findings,
  type HeldItem,
  type KeepChoice,
  type MovePlan,
  type MoveRequest,
  type MoveSnapshot,
  type Phase,
  type Progress,
  type QuarantineView,
  type RemovalProgress,
  type RootDescription,
  type ScanSummary,
  type Settings,
  type SpaceOverview,
} from '@/lib/types'

/**
 * Application state.
 *
 * Deliberately a single context over `useState` rather than a state library:
 * the Rust core is the source of truth for everything that matters, and what
 * lives here is which view is open, what the running scan has said so far,
 * and a cache of the last answer from each command. Reaching for Redux to
 * hold six values would be its own kind of mess.
 */

export type View =
  | { name: 'home' }
  /** Everything found, or only one kind or one level of it. */
  | { name: 'findings'; category?: Category; level?: Level }
  | { name: 'organize'; kind: 'screenshots' | 'installers' }
  | { name: 'organization_history' }
  | { name: 'drawer' }
  | { name: 'space' }
  | { name: 'settings' }

export type ScanStatus = 'idle' | 'running' | 'done' | 'cancelled' | 'failed'

export interface ScanState {
  status: ScanStatus
  scanId: string | null
  phase: Phase
  progress: Progress
  roots: RootDescription[]
  /** The most recent thing to turn up. */
  latest: Candidate | null
  /** How many have turned up so far. */
  foundCount: number
  /** The largest single finding so far. */
  heaviestBytes: number
  summary: ScanSummary | null
  error: string | null
}

const EMPTY_SCAN: ScanState = {
  status: 'idle',
  scanId: null,
  phase: { phase: 'preparing' },
  progress: { files_seen: 0, bytes_seen: 0, candidates_found: 0, current_area: '' },
  roots: [],
  latest: null,
  foundCount: 0,
  heaviestBytes: 0,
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
 * Things about to be removed from the drawer for good: exactly these, shown
 * by name and size, and nothing else that may arrive in the meantime.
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

  scan: ScanState
  rummage: () => Promise<void>
  cancel: () => Promise<void>

  findings: Findings | null
  refreshFindings: () => Promise<boolean>

  detail: Candidate | null
  openDetail: (candidate: Candidate | null) => void

  drawer: QuarantineView | null
  refreshDrawer: () => Promise<boolean>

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
   * The move into the drawer, if there is one to speak of. `snapshot` is the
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
  /** Everything Scuttle recommends, or everything of one kind. */
  cleanRecommended: (category?: Category) => Promise<void>
  /** Move a selection the user ticked by hand. */
  quarantineMany: (ids: string[]) => Promise<void>
  /** Do not bring these up again until there is something new about them. */
  keep: (candidates: Candidate[]) => Promise<void>
  ignore: (candidate: Candidate, scope: IgnoreScope) => Promise<void>
  /**
   * Reports whether the operation actually completed, so a caller can keep a
   * control disabled until it has, and say what failed where it failed. It
   * does not resolve before the file has moved.
   */
  /** Put things back where they came from. True when all of it is back. */
  restore: (ids: string[]) => Promise<boolean>

  /**
   * What is about to be removed from the drawer for good, while a person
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

/** Turn whatever came back from IPC into something worth showing a person. */
function readError(error: unknown): string {
  if (isScuttleError(error)) return error.message
  if (error instanceof Error) return error.message
  if (typeof error === 'string') return error
  return 'Something went wrong, and Scuttle is not sure what.'
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const [view, setView] = useState<View>({ name: 'home' })
  const [scan, setScan] = useState<ScanState>(EMPTY_SCAN)
  const [findings, setFindings] = useState<Findings | null>(null)
  const [detail, setDetail] = useState<Candidate | null>(null)
  const [drawer, setDrawer] = useState<QuarantineView | null>(null)
  const [space, setSpace] = useState<SpaceOverview | null>(null)
  const [settings, setSettings] = useState<Settings | null>(null)
  const [background, setBackground] = useState<BackgroundStatus | null>(null)
  /** The last background check already pointed at, so it is offered once. */
  const handledReview = useRef<string | null>(null)

  const go = useCallback<Store['go']>((next) => {
    setDetail(null)
    setView(next)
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
    try {
      const next = await api.findings()
      if (version !== findingsVersion.current) return true
      setFindings(next)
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

  const refreshDrawer = useCallback(async () => {
    try {
      setDrawer(await api.quarantineList())
      return true
    } catch (error) {
      say(readError(error), { tone: 'warn' })
      return false
    }
  }, [say])

  const refreshSpace = useCallback(() => {
    // App prefetch and the Space screen can ask in the same render. Share
    // that measurement instead of walking the disk twice concurrently.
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

    // The worker can emit even its final event before rummage's response
    // supplies the id. Hold those events until the response identifies them.
    const receive = (scanId: string, apply: () => void) => {
      const deliver = () => {
        if (!cancelled && activeScan.current === scanId) apply()
      }
      if (scanStarting.current) earlyScanEvents.current.push(deliver)
      else deliver()
    }
    const subscription = watchRummage({
      onPhase: (phase, scanId) => {
        receive(scanId, () => setScan((previous) => ({ ...previous, phase })))
      },
      onProgress: (progress, scanId) => {
        receive(scanId, () => setScan((previous) => ({ ...previous, progress })))
      },
      onFound: (candidate, scanId) => {
        receive(scanId, () => setScan((previous) => ({
          ...previous,
          latest: candidate,
          foundCount: previous.foundCount + 1,
          heaviestBytes: Math.max(previous.heaviestBytes, candidate.size),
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
  }, [refreshFindings, say])

  // Initial load.
  useEffect(() => {
    void (async () => {
      try {
        setSettings(await api.settings())
      } catch (error) {
        say(readError(error), { tone: 'warn' })
      }
      await refreshFindings()
      const about = await api.about().catch(() => null)
      if (about?.started_over) {
        say(
          'Scuttle’s own notes were damaged, so it has started new ones. Everything in the ' +
            'Drawer is still there. Your settings, and what you asked to have left alone, are ' +
            'back to how they began.',
          { tone: 'warn', stay: true },
        )
      }
    })()
  }, [refreshFindings, say])

  const rummage = useCallback(async () => {
    if (scanStarting.current || activeScan.current) return
    scanStarting.current = true
    earlyScanEvents.current = []
    setScan({ ...EMPTY_SCAN, status: 'running' })
    try {
      await scanSubscription.current
      const started = await api.rummage()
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

  const cancel = useCallback(async () => {
    try {
      await api.cancelRummage()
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
   * opening the window is the moment to point at it — but only from the home
   * screen. Pulling somebody out of a pile they are halfway through reviewing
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
        setView((current) => (current.name === 'home' ? { name: 'findings' } : current))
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
            say('Your system would not set that up, so it is still off.', { tone: 'warn' })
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
        setDrawer(now)
        const items = now.items.filter((item) => ids.includes(item.id) && item.connected)
        if (items.length === 0) {
          say('None of that is in the Drawer any more.', { tone: 'warn' })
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
          `${bytes(outcome.bytes)} given back. ${outcome.failed.length} would not go: ${outcome.failed[0]!.reason}`,
          { tone: 'warn' },
        )
      } else {
        say(`${bytes(outcome.bytes)} given back.`)
      }
    } catch (error) {
      say(readError(error), { tone: 'warn' })
    } finally {
      dispose?.()
      setRemoval(null)
      await Promise.all([refreshDrawer(), refreshSpace()])
    }
  }, [refreshDrawer, refreshSpace, removal, say])

  const restore = useCallback<Store['restore']>(
    async (ids) => {
      try {
        const { text, whole } = describeReturn(await api.restore(ids))
        await Promise.all([refreshDrawer(), refreshFindings()])
        say(text, whole ? undefined : { tone: 'warn' })
        return whole
      } catch (error) {
        say(readError(error), { tone: 'warn' })
        return false
      }
    },
    [refreshDrawer, refreshFindings, say],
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

      void Promise.all([refreshFindings(), refreshDrawer()])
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
              say('Putting it back…', { stay: true })
              void restore(held)
            },
          })
        }
        if (held.length > 0) {
          actions.push({ label: 'Get the space back…', run: () => void askRemoval(held) })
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
    [askRemoval, refreshDrawer, refreshFindings, restore, say],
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
      if (intent === 'drawer') go({ name: 'drawer' })
      if (intent === 'quitting') setQuitting(true)
      if (intent === 'rummage') {
        go({ name: 'home' })
        void rummage()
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
  }, [go, rummage, say])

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
      if (moveRef.current !== null && !isTerminal(moveRef.current.phase)) {
        say('Scuttle is still moving something. One thing at a time.', { tone: 'warn' })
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
        if (!next) say('There is nothing left of that to move.')
        setReview((current) => (current?.request === request ? next : current))
      } catch (error) {
        setReview(null)
        say(readError(error), { tone: 'warn' })
      }
    },
    [refreshFindings, say],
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
    async (category) => {
      await reviewMove({ kind: 'confident', category: category ?? null })
    },
    [reviewMove],
  )

  const quarantineMany = useCallback<Store['quarantineMany']>(
    async (ids) => {
      if (ids.length === 0) return
      await reviewMove({ kind: 'selection', ids })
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
            ? `Keeping ${only.display_name}. It comes up again only if something changes about it.`
            : `Keeping ${candidates.length} things. They come up again only if something changes about them.`,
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
          category: 'anything of that kind',
        }[scope]
        say(`Scuttle will not bring up ${what} again. You can undo that in Settings.`)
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

  const value = useMemo<Store>(
    () => ({
      view,
      go,
      scan,
      rummage,
      cancel,
      findings,
      refreshFindings,
      detail,
      openDetail,
      drawer,
      refreshDrawer,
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
      restore,
      removal,
      askRemoval,
      confirmRemoval,
      closeRemoval,
      reveal,
    }),
    [
      view, go, scan, rummage, cancel, findings, refreshFindings, detail, openDetail,
      drawer, refreshDrawer, space, refreshSpace, settings, updateSettings, background,
      refreshBackground, pauseBackground, setLaunchAtLogin, note, say, dismissNote,
      move, moving, cancelMove, dismissMove, retryMove, reviewAgain, moveDetailsOpen,
      review, confirmReview, closeReview, quitting, quarantine, quarantineGroup,
      cleanRecommended, quarantineMany, keep, ignore, restore, removal, askRemoval,
      confirmRemoval, closeRemoval, reveal,
    ],
  )

  return <StoreContext.Provider value={value}>{children}</StoreContext.Provider>
}

export function useStore(): Store {
  const store = useContext(StoreContext)
  if (!store) throw new Error('useStore was called outside the provider')
  return store
}
