import { useMemo, useState } from 'react'

import { App } from '@/app/App'
import { remember } from '@/app/remember'
import { ScanContext, StoreContext, type Note, type Store, type View } from '@/app/store'
import { BurrowView } from '@/features/burrow/Burrow'
import { isTerminal } from '@/features/move/progress'
import { UpdateProvider } from '@/features/updates/UpdateProvider'
import { indexOf, totalsOf } from '@/features/cleanup/browse'
import { potential } from '@/features/cleanup/levels'
import type { Findings, MovePlan, Profile, Settings } from '@/lib/types'
import { DEVELOPER } from '@/visuals/categories'

import {
  BACKGROUND_STATUS,
  CANDIDATES,
  DRIVES,
  EMPTY_FINDINGS,
  FINDINGS,
  GLANCE_FINDINGS,
  HELD,
  manyFindings,
  MOVE_SCENES,
  NO_FINDINGS,
  planFor,
  REMOVAL_SCENES,
  REVIEW_SCENES,
  SCAN_SCENES,
  SESSIONS,
  SETTINGS,
  SPACE,
  TRAY_SCENES,
  UPDATE_SCENES,
} from './fixtures'

import styles from './Preview.module.css'

/**
 * The design workbench: the real application over made-up state, so that every
 * page and every state of it can be looked at, the rare ones included. It is
 * only there while developing, at `/preview.html`, and is not in the build.
 *
 * What it opens with is in the address, for looking at one thing again and
 * again: `?focus&page=developer&project=…&data=many&theme=dark&detail=b2`, and
 * likewise `part`, `review`, `removal`, `move`, `scan`, `update`, `tray`, `section`,
 * `profile` and `note`. `still` turns motion off, for a picture.
 */
const DATA: Record<string, () => Findings> = {
  usual: () => FINDINGS,
  whole: () => ({ ...FINDINGS, incomplete: [], hiccups: EMPTY_FINDINGS.hiccups }),
  glance: () => GLANCE_FINDINGS,
  nothing: () => EMPTY_FINDINGS,
  first: () => NO_FINDINGS,
  many: () => manyFindings(400),
}

/** What the core does with a profile, near enough for looking at. */
function narrowed(findings: Findings, profile: Profile): Findings {
  if (profile === 'deep_review' || profile === 'custom') return findings
  const index = indexOf(findings.groups)
  const groups = findings.groups.flatMap((group) => {
    const items = group.items.filter((item) =>
      profile === 'developer'
        ? DEVELOPER.includes(item.category)
        : item.assessment.eligibility === 'suggested',
    )
    if (items.length === 0) return []
    return [{ ...group, items, count: items.length, totals: totalsOf(items, index) }]
  })
  groups.sort((a, b) => potential(b.totals) - potential(a.totals))
  return { ...findings, groups }
}

const asked = () => new URLSearchParams(window.location.search)

export function Preview() {
  const [first] = useState(() => {
    const query = asked()
    const part = query.get('part')
    if (part) remember('developer.part', part)
    return query
  })
  const [view, setView] = useState<View>(
    () =>
      ({
        name: first.get('page') ?? 'overview',
        ...(first.has('project') ? { project: first.get('project') } : {}),
        ...(first.has('category') ? { category: first.get('category') } : {}),
        ...(first.has('section') ? { section: first.get('section') } : {}),
        ...(first.has('kind') ? { kind: first.get('kind') } : {}),
      }) as View,
  )
  const [data, setData] = useState(first.get('data') ?? 'usual')
  const [profile, setProfile] = useState((first.get('profile') ?? 'recommended') as Profile)
  const [picked, setPicked] = useState<ReadonlySet<string>>(
    () => new Set(first.get('picked')?.split(',') ?? []),
  )
  const [detailId, setDetailId] = useState(first.get('detail'))
  const [settings, setSettings] = useState<Settings>({
    ...SETTINGS,
    appearance: (first.get('theme') ?? 'system') as Settings['appearance'],
    reduced_motion: first.has('still') ? true : null,
  })
  const [moveId, setMoveId] = useState(first.get('move') ?? 'none')
  const [detailsOpen, setDetailsOpen] = useState(first.has('details'))
  const [plan, setPlan] = useState<MovePlan | null>(
    () => REVIEW_SCENES.find((scene) => scene.id === first.get('review'))?.plan ?? null,
  )
  const [removalId, setRemovalId] = useState(first.get('removal'))
  const [scanId, setScanId] = useState(first.get('scan') ?? 'idle')
  const [trayId, setTrayId] = useState(first.get('tray'))
  const [note, setNote] = useState<Note | null>(() =>
    first.has('note')
      ? {
          id: 1,
          text: 'Moved 3 items to quarantine.',
          tone: 'plain',
          actions: [{ label: 'Undo', run: () => undefined }],
        }
      : null,
  )

  const findings = useMemo(() => DATA[data]!(), [data])
  const scoped = useMemo(() => narrowed(findings, profile), [findings, profile])
  const scan = SCAN_SCENES[scanId]!
  const move = MOVE_SCENES.find((scene) => scene.id === moveId)!

  const store = useMemo<Store>(() => {
    const nothing = async () => undefined
    const fine = async () => true
    const everything = findings.groups.flatMap((group) => group.items)
    const review = (ids: string[]) =>
      setPlan(planFor(everything.filter((item) => ids.includes(item.id))))
    const suggested = everything.filter((item) => item.assessment.eligibility === 'suggested')
    return {
      view,
      go: (next) => {
        setView(next)
        setDetailId(null)
      },
      scanning: scan.status === 'running',
      startScan: async () => {
        setScanId('running')
        if (data === 'first') setData('usual')
      },
      cancelScan: async () => setScanId('idle'),
      findings,
      scoped,
      refreshFindings: fine,
      profile,
      setProfile,
      picked,
      setPicked,
      detail: everything.find((item) => item.id === detailId) ?? null,
      openDetail: (candidate) => setDetailId(candidate?.id ?? null),
      held: data === 'first' ? { ...HELD, items: [], held_bytes: 0, released_bytes: 0 } : HELD,
      refreshHeld: fine,
      drives:
        data === 'first' || data === 'nothing'
          ? DRIVES.map((drive) => ({ ...drive, totals: findings.totals, held: 0 }))
          : DRIVES,
      refreshDrives: fine,
      sessions: data === 'first' ? [] : SESSIONS,
      refreshSessions: fine,
      space: SPACE,
      refreshSpace: fine,
      settings,
      updateSettings: async (next) => {
        setSettings((now) => ({ ...now, ...(typeof next === 'function' ? next(now) : next) }))
        return true
      },
      background: BACKGROUND_STATUS,
      refreshBackground: nothing,
      pauseBackground: nothing,
      setLaunchAtLogin: nothing,
      note,
      say: (text, options) =>
        setNote({ id: Date.now(), text, tone: options?.tone ?? 'plain', actions: options?.actions }),
      dismissNote: () => setNote(null),
      move: { snapshot: move.snapshot, pending: move.pending === true },
      moving:
        move.pending === true || (move.snapshot !== null && !isTerminal(move.snapshot.phase)),
      cancelMove: async () => setMoveId('cancelled'),
      dismissMove: async () => {
        setMoveId('none')
        setDetailsOpen(false)
      },
      retryMove: nothing,
      reviewAgain: nothing,
      moveDetailsOpen: detailsOpen,
      setMoveDetailsOpen: setDetailsOpen,
      review: plan ? { request: { kind: 'selection', ids: [] }, plan } : null,
      confirmReview: async () => {
        setPlan(null)
        setPicked(new Set())
      },
      closeReview: () => setPlan(null),
      quitting: false,
      quarantine: async (candidate) => review([candidate.id]),
      quarantineGroup: async (candidate) => review([candidate.id]),
      cleanRecommended: async () => review(suggested.map((item) => item.id)),
      quarantineMany: async (ids) => review(ids),
      keep: nothing,
      ignore: nothing,
      excludeProject: nothing,
      restore: fine,
      restoreSession: fine,
      removal: REMOVAL_SCENES.find((scene) => scene.id === removalId)?.removal ?? null,
      askRemoval: async () => setRemovalId('removal'),
      confirmRemoval: async () => setRemovalId('removal-running'),
      closeRemoval: () => setRemovalId(null),
      reveal: nothing,
    }
  }, [view, scan, data, findings, scoped, profile, picked, detailId, settings, note, move,
      detailsOpen, plan, removalId])

  const tray = trayId ? TRAY_SCENES[trayId] : undefined
  const focused = first.has('focus')
  return (
    <div className={`${styles.workbench} ${focused ? styles.focused : ''}`}>
      {!focused && (
        <aside className={styles.rail} aria-label="Workbench">
          <Scenes title="Data" now={data} of={Object.keys(DATA)} onPick={setData} />
          <Scenes title="Scan" now={scanId} of={Object.keys(SCAN_SCENES)} onPick={setScanId} />
          <Scenes
            title="Details"
            now={detailId}
            of={['b1', 'b2', 'g2', 'g3', 's1', 'h1', 'c1', 'o1']}
            names={(id) => CANDIDATES.find((item) => item.id === id)?.display_name ?? id}
            onPick={(id) => setDetailId(id === detailId ? null : id)}
          />
          <Scenes
            title="Review"
            now={REVIEW_SCENES.find((scene) => scene.plan === plan)?.id ?? null}
            of={REVIEW_SCENES.map((scene) => scene.id)}
            onPick={(id) => setPlan(REVIEW_SCENES.find((scene) => scene.id === id)!.plan)}
          />
          <Scenes
            title="Removal"
            now={removalId}
            of={REMOVAL_SCENES.map((scene) => scene.id)}
            onPick={setRemovalId}
          />
          <Scenes
            title="Move"
            now={moveId}
            of={MOVE_SCENES.map((scene) => scene.id)}
            onPick={setMoveId}
          />
          <Scenes
            title="Tray"
            now={trayId}
            of={Object.keys(TRAY_SCENES)}
            onPick={(id) => setTrayId(id === trayId ? null : id)}
          />
          <Scenes
            title="Theme"
            now={settings.appearance}
            of={['system', 'light', 'dark']}
            onPick={(appearance) =>
              setSettings({ ...settings, appearance: appearance as Settings['appearance'] })
            }
          />
          <p style={{ marginTop: 12 }}>
            {findings.groups.length} groups, {Math.round(potential(findings.totals) / 1024 ** 3)} GB
          </p>
        </aside>
      )}
      <div className={styles.window}>
        <StoreContext.Provider value={store}>
          <ScanContext.Provider value={scan}>
            <UpdateProvider live={false} initial={UPDATE_SCENES[first.get('update') ?? ''] ?? null}>
              <App />
            </UpdateProvider>
          </ScanContext.Provider>
        </StoreContext.Provider>
        {tray && (
          <div className={styles.tray}>
            <BurrowView status={tray} onAct={() => setTrayId(null)} />
          </div>
        )}
      </div>
    </div>
  )
}

function Scenes({
  title,
  of,
  now,
  names = (id) => id,
  onPick,
}: {
  title: string
  of: string[]
  now: string | null
  names?: (id: string) => string
  onPick: (id: string) => void
}) {
  return (
    <section aria-label={`Workbench: ${title}`}>
      <h2>{title}</h2>
      {of.map((id) => (
        <button key={id} type="button" aria-pressed={id === now} onClick={() => onPick(id)}>
          {names(id)}
        </button>
      ))}
    </section>
  )
}
