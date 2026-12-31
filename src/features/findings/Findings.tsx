import { useMemo, useRef, useState } from 'react'

import { useStore } from '@/app/store'
import { Unavailable } from '@/components/Unavailable'
import { CANCELLED_CAVEAT, GLANCE_CAVEAT } from '@/features/background/phrasing'
import { OrganizationOffers } from '@/features/organization/Organization'
import { atLeast, bytes, bytesParts, count, scatter } from '@/lib/format'
import type { Category, Findings as FindingsShape } from '@/lib/types'
import { CATEGORY_BLURB } from '@/visuals/CategoryMeta'
import { Icon } from '@/visuals/Icon'
import { Scuttle } from '@/visuals/Scuttle'

import { browse, chosen, figure, indexOf, nested, SORT_NAMES, type SortOrder } from './browse'
import { Heap } from './Heap'
import { canPick, LEVEL_MEANING, LEVEL_NAME, LEVELS, levelOf, organizable, potential, type Level } from './levels'
import { Place } from './Place'
import { ScanNotice } from './ScanNotice'
import { applyPick } from './selection'
import { SelectionBar } from './SelectionBar'

import styles from './Findings.module.css'

/**
 * Everything that turned up, on one page.
 *
 * It answers five questions in the order somebody asks them: how much is
 * there, how sure is Scuttle, what kind of thing is it, whose is it, and what
 * happens if I press this. Results are put together by what they belong to —
 * a project, a game, an application — because that is how people think about
 * their disk, and nothing on the way to a cleanup needs a folder opened by
 * hand.
 *
 * Nothing is ever ticked here before a person ticks it.
 */
export function Findings({
  category,
  level,
}: {
  category?: Category | undefined
  level?: Level | undefined
}) {
  const { findings, rummage, refreshFindings } = useStore()
  const [retrying, setRetrying] = useState(false)

  if (!findings) {
    return (
      <Unavailable
        what="the last rummage"
        onRetry={() => {
          if (retrying) return
          setRetrying(true)
          void refreshFindings().finally(() => setRetrying(false))
        }}
      />
    )
  }

  if (!findings.has_rummaged) {
    return (
      <div className={styles.empty}>
        <Scuttle mood="idle" size={92} />
        <p className={styles.emptyTitle}>Nothing to show yet.</p>
        <button className={styles.againLink} onClick={() => void rummage()}>
          Rummage
        </button>
      </div>
    )
  }

  const { hiccups, incomplete } = findings
  const skipped = hiccups.permission_denied + hiccups.unreadable + hiccups.vanished

  if (findings.groups.length === 0 && (skipped > 0 || incomplete.length > 0)) {
    return (
      <div className={styles.incompleteEmpty}>
        <Scuttle mood="shrug" size={84} />
        <h1 className={styles.emptyTitle}>Nothing found in the areas checked.</h1>
        <p className={styles.emptyLine}>
          Some places were skipped, so this isn&rsquo;t a complete look at your computer.
        </p>
        <ScanNotice hiccups={hiccups} incomplete={incomplete} />
        <button className={styles.againLink} onClick={() => void rummage()}>
          Scan again
        </button>
      </div>
    )
  }

  if (findings.groups.length === 0) {
    return (
      <NothingFound
        seed={String(findings.finished_unix ?? findings.files_seen)}
        onRummage={() => void rummage()}
      />
    )
  }

  return <Results findings={findings} category={category} level={level} />
}

/** How many places are listed before somebody asks for the rest. */
const FIRST = 40

function Results({
  findings,
  category,
  level,
}: {
  findings: FindingsShape
  category: Category | undefined
  level: Level | undefined
}) {
  const { go, scan, rummage, moving, quarantineMany } = useStore()
  const [query, setQuery] = useState('')
  const [sort, setSort] = useState<SortOrder>('space')
  const [picked, setPicked] = useState<ReadonlySet<string>>(() => new Set())
  /** What somebody opened or closed. Anything else follows the default. */
  const [touched, setTouched] = useState<Readonly<Record<string, boolean>>>({})
  const [limit, setLimit] = useState(FIRST)
  /** Anchor for shift-click, so a run of four hundred is one gesture. */
  const anchor = useRef<string | null>(null)

  const index = useMemo(() => indexOf(findings.groups), [findings.groups])
  const shown = useMemo(
    () => browse(findings.groups, { query, sort, category, level }, index),
    [findings.groups, query, sort, category, level, index],
  )
  const visible = shown.slice(0, limit)
  // The first one stands open, so what a finding looks like does not have to
  // be discovered; anything long stays closed until asked for.
  const isOpen = (id: string, at: number, size: number) =>
    touched[id] ?? (at === 0 && size <= 8)

  // Worked out from what is still here, so whatever moved drops out of the
  // selection by itself and anything left behind stays ticked.
  const selection = useMemo(() => chosen(picked, index), [picked, index])
  const recommended = useMemo(
    () => shown.flatMap((s) => s.items).filter((item) => levelOf(item) === 'recommended'),
    [shown],
  )
  const allRecommended =
    recommended.length > 0 && recommended.every((item) => picked.has(item.id))

  const set = (ids: readonly string[], on: boolean) => {
    anchor.current = null
    setPicked((current) => {
      const next = new Set(current)
      for (const id of ids) {
        if (on) next.add(id)
        else next.delete(id)
      }
      return next
    })
  }

  /**
   * Plain click toggles one; shift-click takes everything in between, over the
   * rows that are open. The anchor is read before `setPicked` and never from
   * inside it: React runs an updater later, when it would already have moved.
   */
  const click = (id: string, extend: boolean) => {
    const from = extend ? anchor.current : null
    anchor.current = id
    const order = visible
      .filter((s, at) => isOpen(s.group.id, at, s.items.length))
      .flatMap((s) => nested(s.items).map(({ item }) => item))
      .filter(canPick)
    setPicked((current) => applyPick(order, current, id, from))
  }

  const narrowed = category !== undefined || level !== undefined || query.trim() !== ''
  const summary = findings.categories.find((c) => c.category === category)
  const heaviest = findings.categories.reduce((most, c) => Math.max(most, figure(c.totals).bytes), 0)
  const show = (next: { category?: Category | undefined; level?: Level | undefined }) => {
    setLimit(FIRST)
    go({
      name: 'findings',
      ...(next.category !== undefined ? { category: next.category } : {}),
      ...(next.level !== undefined ? { level: next.level } : {}),
    })
  }

  return (
    <div className={styles.page}>
      <div className={styles.inner}>
        <Masthead findings={findings} />

        {findings.kind === 'glance' && <p className={styles.caveat}>{GLANCE_CAVEAT}</p>}
        {findings.cancelled && <p className={styles.caveat}>{CANCELLED_CAVEAT}</p>}
        {findings.incomplete.length > 0 && (
          <p className={styles.caveat}>
            <strong>Not a complete look.</strong>{' '}
            {findings.incomplete.map((what) => `${what}.`).join(' ')}
          </p>
        )}

        <Levels findings={findings} level={level} onPick={(next) => show({ category, level: next })} />

        {findings.categories.length > 1 && (
          <div className={styles.kinds} role="group" aria-label="Show only one kind">
            {findings.categories.map((kind, at) => (
              <Heap
                key={kind.category}
                kind={kind}
                index={at}
                weight={heaviest > 0 ? figure(kind.totals).bytes / heaviest : 1}
                active={kind.category === category}
                dimmed={category !== undefined && kind.category !== category}
                onPick={() =>
                  show({ category: kind.category === category ? undefined : kind.category, level })
                }
              />
            ))}
          </div>
        )}

        <div className={styles.toolbar}>
          <label className={styles.search}>
            <Icon name="search" size={16} />
            <input
              type="search"
              aria-label="Search the findings"
              placeholder="Find a project, an app or a file…"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
            />
          </label>
          {recommended.length > 0 && (
            <button
              className={styles.textButton}
              disabled={moving}
              onClick={() => set(recommended.map((item) => item.id), !allRecommended)}
            >
              {allRecommended ? 'Clear' : 'Select'} {recommended.length} recommended
            </button>
          )}
          <select
            aria-label="Sort the findings"
            value={sort}
            onChange={(event) => setSort(event.target.value as SortOrder)}
          >
            {(Object.keys(SORT_NAMES) as SortOrder[]).map((order) => (
              <option key={order} value={order}>
                {SORT_NAMES[order]}
              </option>
            ))}
          </select>
        </div>

        {narrowed && (
          <div className={styles.narrowed} role="status">
            <p>
              {[
                summary ? `${summary.title}: ${CATEGORY_BLURB[summary.category]}` : null,
                level ? `Only what is marked ${LEVEL_NAME[level]}.` : null,
                `${count(shown.length, 'place')} shown.`,
              ]
                .filter(Boolean)
                .join(' ')}
            </p>
            <button
              className={styles.textButton}
              onClick={() => {
                setQuery('')
                show({})
              }}
            >
              Show everything
            </button>
          </div>
        )}
        {organizable(category) && <OrganizationOffers kind={category} />}

        <div className={styles.places}>
          {visible.map((place, at) => (
            <Place
              key={place.group.id}
              shown={place}
              open={isOpen(place.group.id, at, place.items.length)}
              onToggle={() =>
                setTouched((now) => ({
                  ...now,
                  [place.group.id]: !isOpen(place.group.id, at, place.items.length),
                }))
              }
              picked={picked}
              index={index}
              onPick={click}
              onSet={set}
            />
          ))}
          {shown.length === 0 && (
            <div className={styles.noMatches}>
              <p>Nothing here matches that.</p>
            </div>
          )}
          {shown.length > visible.length && (
            <button className={styles.more} onClick={() => setLimit((n) => n + 100)}>
              Show {Math.min(100, shown.length - visible.length)} more
              {shown.length - visible.length > 100 ? ` of ${shown.length - visible.length}` : ''}
            </button>
          )}
        </div>

        <footer className={styles.foot}>
          <p className={styles.footRow}>
            <span className={styles.footFact}>
              {(scan.summary?.files_seen ?? findings.files_seen).toLocaleString('en-US')} files
              examined
            </span>
            <button className={styles.footAction} onClick={() => void rummage()}>
              Rummage again
            </button>
          </p>
          <ScanNotice hiccups={findings.hiccups} />
          {!organizable(category) && <OrganizationOffers />}
        </footer>
      </div>

      {(selection.length > 0 || moving) && (
        <SelectionBar
          items={selection}
          index={index}
          onClear={() => {
            anchor.current = null
            setPicked(new Set())
          }}
          onMove={() => void quarantineMany(selection.map((item) => item.id))}
        />
      )}
    </div>
  )
}

/**
 * How much there is, and the one thing most people came to do.
 *
 * The figure is what could be freed: recommended and up for review together.
 * Large files nobody but their owner can judge are left out of it, because
 * promising somebody their own films back as free space is not honest.
 */
function Masthead({ findings }: { findings: FindingsShape }) {
  const { go, drawer, moving, cleanRecommended } = useStore()
  const { totals } = findings
  const total = bytesParts(potential(totals))
  const floor = totals.recommended.at_least || totals.review.at_least
  const held = drawer?.held_bytes ?? 0

  return (
    <header className={styles.mast}>
      <div className={styles.mastText}>
        <p className={styles.eyebrow}>The collection · Your findings</p>
        <h1 className={styles.headline}>Look what turned up.</h1>
        {held > 0 ? (
          <p className={styles.held}>
            {bytes(held)} is in the Drawer and still takes up space.{' '}
            <button className={styles.textButton} onClick={() => go({ name: 'drawer' })}>
              Open the Drawer
            </button>
          </p>
        ) : (
          <p className={styles.safety}>
            <Icon name="shield" size={14} /> Nothing has been moved or deleted.
          </p>
        )}
      </div>
      <div className={styles.mastFigure}>
        <p className={styles.total}>
          {floor && <span className={styles.totalUnit}>at least </span>}
          {total.value}
          <span className={styles.totalUnit}>{total.unit}</span>
        </p>
        <p className={styles.aside}>could be freed</p>
      </div>
      <div className={styles.offer}>
        {totals.recommended.count > 0 ? (
          <>
            <button
              className={styles.offerAction}
              disabled={moving}
              onClick={() => void cleanRecommended()}
            >
              Clean up what&rsquo;s recommended… <Icon name="arrow" size={16} />
            </button>
            <p className={styles.offerNote}>
              {count(totals.recommended.count, 'thing')},{' '}
              {atLeast(totals.recommended.bytes, totals.recommended.at_least)}. You see exactly what
              moves first, and you can put it back.
            </p>
          </>
        ) : (
          <p className={styles.offerNote}>
            Nothing here is an obvious yes, so nothing is recommended. These are yours to judge.
          </p>
        )}
      </div>
    </header>
  )
}

/** The three answers, what each means, and how much is behind each of them. */
function Levels({
  findings,
  level,
  onPick,
}: {
  findings: FindingsShape
  level: Level | undefined
  onPick: (level: Level | undefined) => void
}) {
  const { recommended, review, noticed, protected: guarded } = findings.totals
  const tally: Record<Level, { count: number; line: string; more: string | null }> = {
    recommended: {
      count: recommended.count,
      line: atLeast(recommended.bytes, recommended.at_least),
      more: null,
    },
    review: {
      count: review.count + noticed.count,
      line: review.count > 0 ? atLeast(review.bytes, review.at_least) : '',
      more:
        noticed.count > 0
          ? `Things that are only large, old or unfamiliar, ${atLeast(noticed.bytes, noticed.at_least)}, are not counted in.`
          : null,
    },
    protected: { count: guarded.count, line: '', more: null },
  }
  return (
    <div className={styles.levels} role="group" aria-label="Show only one level">
      {LEVELS.map((each) => {
        const { count: n, line, more } = tally[each]
        return (
          <button
            key={each}
            className={styles.level}
            data-level={each}
            aria-pressed={level === each}
            disabled={n === 0}
            onClick={() => onPick(level === each ? undefined : each)}
          >
            <span className={styles.levelName}>
              <span className={styles.dot} data-level={each} aria-hidden="true" />
              {LEVEL_NAME[each]}
            </span>
            <span className={styles.levelCount}>
              {[line, n === 0 ? 'nothing' : count(n, 'thing')].filter(Boolean).join(' · ')}
            </span>
            <span className={styles.levelMeaning}>
              {LEVEL_MEANING[each]}
              {more && ` ${more}`}
            </span>
          </button>
        )
      })}
    </div>
  )
}

/**
 * The empty state, which gets real effort.
 *
 * A cleanup utility that finds nothing has exactly one honest thing to say,
 * and this is the moment most of them start inventing problems instead.
 */
function NothingFound({ seed, onRummage }: { seed: string; onRummage: () => void }) {
  // Rare enough to be a surprise rather than a bit. Seeded from the scan so
  // the same empty result reads the same way every time you look at it —
  // an Easter egg that flickers as the clock ticks is just a glitch.
  const oddity = useMemo(() => {
    const roll = scatter(seed)
    if (roll > 0.82) return 'It did drag out one empty folder, then lost interest.'
    if (roll > 0.64) return 'It checked twice.'
    return null
  }, [seed])

  return (
    <div className={styles.empty}>
      <Scuttle mood="asleep" size={104} />
      <p className={styles.emptyTitle}>Nothing to clear out.</p>
      <p className={styles.emptyLine}>Nothing needs a cleanup review in the areas checked.</p>
      {oddity && <p className={styles.sock}>{oddity}</p>}
      <button className={styles.againLink} onClick={onRummage} style={{ marginTop: 'var(--step)' }}>
        Rummage again
      </button>
    </div>
  )
}
