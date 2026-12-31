import { act, useEffect } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import {
  CANDIDATES, EMPTY_FINDINGS, FINDINGS, HELD, REVIEW_SCENES, SETTINGS, SPACE,
} from '@/dev/fixtures'
import { api, watchMoves, watchRemovals, watchScan } from '@/lib/ipc'
import type { Candidate, MoveSnapshot, PutBack, ScanSummary } from '@/lib/types'
import { StoreProvider, useScan, useStore, type ScanState, type Store } from './store'

vi.mock('@/lib/ipc', () => ({
  api: {
    about: vi.fn(), settings: vi.fn(), saveSettings: vi.fn(), findings: vi.fn(), scan: vi.fn(),
    dataVersion: vi.fn(async () => 1), drives: vi.fn(), sessions: vi.fn(), restoreSession: vi.fn(), excludeProject: vi.fn(), startMove: vi.fn(),
    space: vi.fn(), moveStatus: vi.fn(), backgroundStatus: vi.fn(),
    cancelScan: vi.fn(), quarantineList: vi.fn(), removePermanently: vi.fn(), restore: vi.fn(),
    dismissMove: vi.fn(async () => {}), previewMove: vi.fn(), keep: vi.fn(), ignore: vi.fn(),
    refreshFindings: vi.fn(),
  },
  watchScan: vi.fn(),
  watchMoves: vi.fn(async () => () => {}),
  watchRemovals: vi.fn(async () => () => {}),
  watchBackground: vi.fn(async () => () => {}),
  watchIntents: vi.fn(async () => () => {}),
}))

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (error: unknown) => void
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no })
  return { promise, resolve, reject }
}

let root: Root
let host: HTMLDivElement
let store: Store
let scan: ScanState
let events: Parameters<typeof watchScan>[0]

function Probe() {
  const current = useStore()
  const running = useScan()
  useEffect(() => { store = current; scan = running }, [current, running])
  return null
}

const summary: ScanSummary = {
  scan_id: 'fast', files_seen: 0, bytes_seen: 0, candidates_found: 0,
  reclaimable_bytes: 0, duration_ms: 1,
  cancelled: false,
  hiccups: { permission_denied: 0, vanished: 0, unreadable: 0, loops_avoided: 0 },
}

beforeEach(async () => {
  vi.clearAllMocks()
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  vi.mocked(api.about).mockResolvedValue({ version: '1', platform: 'test', quarantine_root: '/drawer' })
  vi.mocked(api.settings).mockResolvedValue({ ...SETTINGS })
  vi.mocked(api.findings).mockResolvedValue(EMPTY_FINDINGS)
  vi.mocked(api.drives).mockResolvedValue([])
  vi.mocked(api.sessions).mockResolvedValue([])
  vi.mocked(api.quarantineList).mockResolvedValue(HELD)
  localStorage.clear()
  vi.mocked(api.moveStatus).mockResolvedValue(null)
  vi.mocked(api.backgroundStatus).mockRejectedValue(new Error('unavailable'))
  vi.mocked(watchScan).mockImplementation(async (handlers) => {
    events = handlers
    return () => {}
  })
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  await act(async () => { root.render(<StoreProvider><Probe /></StoreProvider>) })
})

afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
})

describe('a scan', () => {
  it('keeps completion sent before the start response, ignoring another scan', async () => {
    vi.mocked(api.scan).mockImplementation(async () => {
      events.onDone?.({ ...summary, scan_id: 'old' }, 'old')
      events.onProgress?.({
        files_seen: 3, bytes_seen: 10, candidates_found: 0, current_area: 'Downloads',
        reclaimable_bytes: 0, projects_found: 0, elapsed_ms: 20,
      }, 'fast')
      events.onDone?.(summary, 'fast')
      return { scan_id: 'fast', roots: [] }
    })
    await act(async () => { await store.startScan() })
    expect(scan.status).toBe('done')
    expect(scan.summary).toEqual(summary)
    expect(scan.progress.files_seen).toBe(3)
  })

  it('does not let a repeated start overwrite the running scan', async () => {
    const start = deferred<{ scan_id: string; roots: [] }>()
    vi.mocked(api.scan).mockReturnValue(start.promise)
    await act(async () => {
      const first = store.startScan()
      await store.startScan()
      start.resolve({ scan_id: 'fast', roots: [] })
      await first
    })
    expect(api.scan).toHaveBeenCalledTimes(1)
    expect(scan.status).toBe('running')
    await act(async () => { events.onDone?.(summary, 'fast') })
    expect(scan.status).toBe('done')
  })

  it('reports cancellation errors without rejecting the action', async () => {
    vi.mocked(api.cancelScan).mockRejectedValue({ code: 'io', message: 'Could not stop' })
    await act(async () => { await store.cancelScan() })
    expect(store.note?.text).toBe('Could not stop')
  })
})

describe('settings writes', () => {
  it('preserves both rapid changes and backend-owned preferences', async () => {
    let saved = { ...SETTINGS, has_rummaged_before: false }
    vi.mocked(api.settings).mockImplementation(async () => ({ ...saved }))
    const firstSave = deferred<typeof SETTINGS>()
    vi.mocked(api.saveSettings)
      .mockImplementationOnce(async (next) => {
        await firstSave.promise
        saved = { ...next, has_rummaged_before: true }
        return saved
      })
      .mockImplementationOnce(async (next) => { saved = next; return next })
    await act(async () => {
      const first = store.updateSettings({ appearance: 'dark' })
      const second = store.updateSettings({ confirm_moves: 'when_needed' })
      await Promise.resolve()
      firstSave.resolve(saved)
      expect(await first).toBe(true)
      expect(await second).toBe(true)
    })
    expect(store.settings).toMatchObject({ appearance: 'dark', confirm_moves: 'when_needed', has_rummaged_before: true })
  })

  it('continues saving after a rejected write', async () => {
    vi.mocked(api.saveSettings)
      .mockRejectedValueOnce(new Error('disk full'))
      .mockImplementationOnce(async (next) => next)
    await act(async () => {
      expect(await store.updateSettings({ appearance: 'dark' })).toBe(false)
      expect(await store.updateSettings({ confirm_moves: 'when_needed' })).toBe(true)
    })
    expect(store.settings?.confirm_moves).toBe('when_needed')
    expect(store.settings?.appearance).toBe(SETTINGS.appearance)
  })

  it('applies folder toggles against the latest selection', async () => {
    let saved = { ...SETTINGS, scan_roots: ['/a', '/b', '/c'] }
    vi.mocked(api.settings).mockImplementation(async () => saved)
    vi.mocked(api.saveSettings).mockImplementation(async (next) => { saved = next; return next })
    await act(async () => {
      const first = store.updateSettings((latest) => ({ scan_roots: latest.scan_roots.filter((p) => p !== '/a') }))
      const second = store.updateSettings((latest) => ({ scan_roots: latest.scan_roots.filter((p) => p !== '/b') }))
      await Promise.all([first, second])
    })
    expect(store.settings?.scan_roots).toEqual(['/c'])
  })
})

it('shares simultaneous space measurements', async () => {
  const measurement = deferred<typeof SPACE>()
  vi.mocked(api.space).mockReturnValue(measurement.promise)
  await act(async () => {
    const first = store.refreshSpace()
    const second = store.refreshSpace()
    expect(api.space).toHaveBeenCalledTimes(1)
    measurement.resolve(SPACE)
    expect(await first).toBe(true)
    expect(await second).toBe(true)
  })
  expect(store.space).toEqual(SPACE)
})

it('does not overwrite a new scan’s space figures with an older measurement', async () => {
  const old = deferred<typeof SPACE>()
  vi.mocked(api.space).mockReturnValueOnce(old.promise).mockResolvedValueOnce({ ...SPACE, reclaimable_estimate: 1 })
  vi.mocked(api.findings).mockResolvedValue({ ...EMPTY_FINDINGS, scan_id: 'new' })
  await act(async () => {
    const previous = store.refreshSpace()
    await store.refreshFindings()
    await store.refreshSpace()
    old.resolve(SPACE)
    await previous
  })
  expect(store.space?.reclaimable_estimate).toBe(1)
})

describe('removing permanently', () => {
  const ask = async (ids: string[]) => {
    vi.mocked(api.quarantineList).mockResolvedValue(HELD)
    await act(async () => { await store.askRemoval(ids) })
  }

  it('asks what is in quarantine now, and leaves out what cannot be reached', async () => {
    await ask(['q1', 'q5', 'gone'])
    expect(store.removal?.items.map((item) => item.id)).toEqual(['q1'])
    expect(api.removePermanently).not.toHaveBeenCalled()
    await act(async () => store.closeRemoval())
    expect(store.removal).toBeNull()
    await ask(['gone'])
    expect(store.removal).toBeNull()
    expect(store.note?.text).toBe('None of that is in quarantine any more.')
  })

  it('removes what was shown, once, and says what really came back', async () => {
    await ask(['q1', 'q3'])
    const done = deferred<Awaited<ReturnType<typeof api.removePermanently>>>()
    vi.mocked(api.removePermanently).mockReturnValue(done.promise)
    let report: Parameters<typeof watchRemovals>[0] | undefined
    vi.mocked(watchRemovals).mockImplementation(async (tell) => { report = tell; return () => {} })
    let first!: Promise<void>
    await act(async () => { first = store.confirmRemoval() })
    await act(async () => { report?.({ done: 1, total: 2, bytes: 100 }) })
    expect(store.removal).toMatchObject({ running: true, progress: { done: 1 } })
    // Neither a second press nor Escape gets in the way of one under way.
    await act(async () => { await store.confirmRemoval(); store.closeRemoval() })
    expect(api.removePermanently).toHaveBeenCalledTimes(1)
    expect(api.removePermanently).toHaveBeenCalledWith(['q1', 'q3'])
    expect(store.removal?.running).toBe(true)
    await act(async () => {
      done.resolve({ removed: 1, bytes: 2 * 1024 ** 3, failed: [{ display_name: 'Google Chrome.dmg', reason: 'It is in use.' }] })
      await first
    })
    expect(store.removal).toBeNull()
    expect(store.note).toMatchObject({ tone: 'warn', text: '2.00 GB freed. 1 item could not be removed: It is in use.' })
  })
})

describe('another look before a move', () => {
  const { plan } = REVIEW_SCENES.find((scene) => scene.id === 'batch')!
  const [first, second] = CANDIDATES as [Candidate, Candidate]
  const open = async (ids: string[]) => {
    vi.mocked(api.previewMove).mockResolvedValue(plan)
    await act(async () => { await store.quarantineMany(ids) })
  }

  it('shows the same review anew, without what is gone', async () => {
    await open([first.id, second.id])
    const before = store.review!.request
    const look = deferred<Candidate[]>()
    vi.mocked(api.refreshFindings).mockReturnValue(look.promise)
    let again!: Promise<void>
    await act(async () => { again = store.reviewAgain([first.id, second.id]) })
    expect(store.review?.plan).toBeNull()
    await act(async () => { look.resolve([second]); await again })
    expect(api.refreshFindings).toHaveBeenCalledWith([first.id, second.id])
    expect(store.review).toEqual({ request: { kind: 'selection', ids: [second.id], profile: 'recommended' }, plan })
    // Cautions are accepted for one request, and this is another.
    expect(store.review!.request).not.toBe(before)
  })

  it('closes when nothing of it is left', async () => {
    await open([first.id])
    vi.mocked(api.previewMove).mockClear()
    vi.mocked(api.refreshFindings).mockResolvedValue([])
    await act(async () => { await store.reviewAgain([first.id]) })
    expect(store.review).toBeNull()
    expect(api.previewMove).not.toHaveBeenCalled()
    expect(store.note?.text).toBe('None of that is there to move any more.')
  })

  it('stays closed when somebody closed it in the meantime', async () => {
    await open([first.id])
    const look = deferred<Candidate[]>()
    vi.mocked(api.refreshFindings).mockReturnValue(look.promise)
    await act(async () => {
      const again = store.reviewAgain([first.id])
      store.closeReview()
      look.resolve([first])
      await again
    })
    expect(store.review).toBeNull()
  })

  it('opens a review of what a move left behind', async () => {
    vi.mocked(api.previewMove).mockResolvedValue(plan)
    vi.mocked(api.refreshFindings).mockResolvedValue([first])
    await act(async () => { await store.reviewAgain([first.id]) })
    expect(store.review?.request).toMatchObject({ kind: 'selection', ids: [first.id] })
    expect(store.review?.plan).toEqual(plan)
  })
})

describe('after a move', () => {
  const finished: MoveSnapshot = {
    job_id: 7, rev: 9, phase: 'completed', cancelling: false, total: 1, processed: 1, moved: 1,
    skipped: 0, failed: 0, moved_bytes: 3 * 1024 ** 3, copied_bytes: 0, label: 'x',
    report: {
      outcome: 'completed', moved_files: 1, moved_bytes: 3 * 1024 ** 3, skipped: 0, failed: 0,
      remaining: 0, cancelled: false, kept: null, notice: null, session_id: null,
      findings: [{
        finding_id: 'b4', display_name: 'silakbo: release build files', category: 'developer_debris',
        unit: 'pieces', status: 'moved', moved: 12, skipped: 0, failed: 0, moved_bytes: 3 * 1024 ** 3,
        record_id: 'q1', needs_refresh: false, retryable: false, issues: [], refusal: null,
      }],
    },
  }
  const finish = async (snapshot = finished) => {
    const tell = vi.mocked(watchMoves).mock.calls.at(-1)![0]
    await act(async () => { tell(snapshot) })
  }
  const offer = (label: string) => store.note!.actions!.find((action) => action.label === label)!

  it('says it still takes up space, and offers both ways on', async () => {
    await finish()
    expect(store.note?.text).toBe(
      'Moved silakbo: release build files to quarantine. It still takes up 3.00 GB there until removed permanently.',
    )
    expect(store.note?.actions?.map((action) => action.label)).toEqual(['Undo', 'Free the space…'])
  })

  it('asks before removing it permanently, for exactly what moved', async () => {
    vi.mocked(api.quarantineList).mockResolvedValue(HELD)
    await finish()
    await act(async () => offer('Free the space…').run())
    expect(store.removal?.items.map((item) => item.id)).toEqual(['q1'])
    expect(api.removePermanently).not.toHaveBeenCalled()
  })

  it('undoes it, and is honest when part of it could not go back', async () => {
    vi.mocked(api.quarantineList).mockResolvedValue(HELD)
    const outcome = { path: '/x', restored: 10, remaining: 2, renamed: false, failed: [] }
    let answer: (back: PutBack[]) => void = () => {}
    vi.mocked(api.restore).mockReturnValue(new Promise((resolve) => { answer = resolve }))
    await finish()
    await act(async () => offer('Undo').run())
    expect(api.restore).toHaveBeenCalledWith(['q1'])
    expect(store.note?.text).toBe('Restoring…')
    await act(async () => answer([{ id: 'q1', outcome, refusal: null }]))
    expect(store.note).toMatchObject({ tone: 'warn', text: 'Restored 10 of 12. 2 could not go back and are still in quarantine.' })
  })
})

describe('decisions', () => {
  const [group] = FINDINGS.groups

  it('keeps several things in one go', async () => {
    await act(async () => { await store.keep(group!.items) })
    expect(api.keep).toHaveBeenCalledWith(group!.items.map((item) => item.id))
    expect(store.note?.text).toBe(
      'Keeping 5 items. They are listed again only if they change.',
    )
  })

  it('names the project it excludes', async () => {
    await act(async () => { await store.ignore(group!.items[0]!, 'origin') })
    expect(api.ignore).toHaveBeenCalledWith(group!.items[0]!.id, 'origin')
    expect(store.note?.text).toContain('silakbo is excluded from now on')
  })
})

describe('starting', () => {
  it('says nothing when all is well', () => {
    expect(store.note).toBeNull()
  })

  it('says so, for as long as it takes, when its own notes had to be started again', async () => {
    vi.useFakeTimers()
    try {
      vi.mocked(api.about).mockResolvedValue({
        version: '1', platform: 'test', quarantine_root: '/drawer', started_over: true,
      })
      await act(async () => root.unmount())
      root = createRoot(host)
      await act(async () => { root.render(<StoreProvider><Probe /></StoreProvider>) })
      await act(async () => { vi.advanceTimersByTime(60_000) })
      expect(store.note).toMatchObject({ tone: 'warn' })
      expect(store.note?.text).toContain('Everything in quarantine is still there')
      await act(async () => store.dismissNote())
      expect(store.note).toBeNull()
    } finally {
      vi.useRealTimers()
    }
  })
})

describe('what is remembered', () => {
  it('opens on the page and the profile of last time', async () => {
    await act(async () => {
      store.go({ name: 'developer' })
      store.setProfile('deep_review')
    })
    await act(async () => root.unmount())
    root = createRoot(host)
    await act(async () => { root.render(<StoreProvider><Probe /></StoreProvider>) })
    expect(store.view.name).toBe('developer')
    expect(store.profile).toBe('deep_review')
  })

  it('forgets ticks on what is gone after the next look', async () => {
    vi.mocked(api.findings).mockResolvedValue(FINDINGS)
    await act(async () => { await store.refreshFindings() })
    await act(async () => store.setPicked(new Set(['b2', 'b3'])))
    vi.mocked(api.findings).mockResolvedValue(EMPTY_FINDINGS)
    await act(async () => { await store.refreshFindings() })
    expect(store.picked.size).toBe(0)
  })
})
