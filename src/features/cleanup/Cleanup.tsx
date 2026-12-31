import { useEffect, useMemo, useRef, useState } from 'react'

import { recall, remember } from '@/app/remember'
import { useStore } from '@/app/store'
import { Menu } from '@/components/Menu'
import table from '@/components/table.module.css'
import {
  Button,
  Empty,
  LevelTag,
  Link,
  Notice,
  Page,
  PageBody,
  Search,
  Segmented,
  Select,
  Tick,
  Waiting,
} from '@/components/ui'
import { useRows } from '@/components/useRows'
import { CANCELLED_CAVEAT, GLANCE_CAVEAT } from '@/features/background/phrasing'
import { atLeast, bytes, count, whenish } from '@/lib/format'
import type { Category, Profile } from '@/lib/types'
import { CATEGORY } from '@/visuals/categories'
import { Icon } from '@/visuals/Icon'

import {
  browse,
  figure,
  levelIn,
  nameOf,
  nested,
  SORT_NAMES,
  SORTS,
  standingOf,
  type Shown,
  type SortOrder,
} from './browse'
import { ItemRow } from './ItemRow'
import { levelOf, organizable, potential, type Level } from './levels'
import { ScanNotice } from './ScanNotice'
import { SelectionBar } from './SelectionBar'
import { isWhole, standsFor, usePicking, type Picking } from './usePicking'

import styles from './Cleanup.module.css'

export const PROFILE_NAME: Record<Profile, string> = {
  recommended: 'Recommended',
  developer: 'Developer',
  deep_review: 'Deep review',
  custom: 'Custom',
}

const PROFILE_MEANING: Record<Profile, string> = {
  recommended: 'Only what there is strong evidence for.',
  developer: 'Everything that comes of making software.',
  deep_review: 'Everything Scuttle has something to say about. Nothing is selected for you.',
  custom: 'The categories, projects and drives chosen in Settings.',
}

/** Rows drawn at first, and added whenever the end comes into view. */
const PAGE = 80

/** Everything found, in one list: what it is, why, and what to do about it. */
export function Cleanup({ category, level }: { category?: Category; level?: Level }) {
  const store = useStore()
  const { findings, scoped, profile, setProfile, startScan, scanning, go, cleanRecommended } = store
  const picking = usePicking()
  const { index, menu, setMenu } = picking
  const [query, setQuery] = useState('')
  const [only, setOnly] = useState<Category | 'all'>(category ?? 'all')
  const [at, setAt] = useState<Level | 'all'>(level ?? 'all')
  const [sort, setSort] = useState<SortOrder>(() => recall('cleanup.sort', SORTS, 'space'))
  const [reversed, setReversed] = useState(false)
  const [guarded, setGuarded] = useState(level === 'protected')
  const [open, setOpen] = useState<ReadonlySet<string>>(() => new Set())
  const [drawn, setDrawn] = useState(PAGE)
  const end = useRef<HTMLDivElement>(null)
  const walk = useRows()

  const shown = useMemo(
    () =>
      browse(
        scoped?.groups ?? [],
        {
          query,
          sort,
          reversed,
          guarded,
          category: only === 'all' ? undefined : only,
          level: at === 'all' ? undefined : at,
        },
        index,
      ),
    [scoped, query, sort, reversed, guarded, only, at, index],
  )
  const rows = shown.slice(0, drawn)
  // Somebody who searches wants to see what matched, not where to look for it.
  const isOpen = (row: Shown) =>
    open.has(row.group.id) || (query.trim() !== '' && row.items.length <= 12)

  const { inOrder } = picking
  useEffect(() => {
    inOrder(shown.flatMap((row) => row.items))
  })

  const more = shown.length > drawn
  useEffect(() => {
    if (!more || !end.current) return
    if (typeof IntersectionObserver === 'undefined') return
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) setDrawn((now) => now + PAGE)
      },
      { rootMargin: '400px' },
    )
    observer.observe(end.current)
    return () => observer.disconnect()
  }, [more, drawn])

  const reset = () => setDrawn(PAGE)
  const sortBy = (next: SortOrder) => {
    reset()
    if (next === sort) return setReversed(!reversed)
    setReversed(false)
    setSort(next)
    remember('cleanup.sort', next)
  }
  const toggle = (id: string) =>
    setOpen((now) => {
      const next = new Set(now)
      if (!next.delete(id)) next.add(id)
      return next
    })

  if (!findings || !scoped) {
    return (
      <Page title="Cleanup">
        <Waiting what="Loading the last scan…" />
      </Page>
    )
  }
  if (!findings.has_rummaged) {
    return (
      <Page title="Cleanup">
        <Empty
          icon="scan"
          title="Nothing scanned yet"
          actions={
            <Button kind="primary" disabled={scanning} onClick={() => void startScan()}>
              {scanning ? 'Scanning…' : 'Scan'}
            </Button>
          }
        >
          A scan looks for things that are probably not needed any more. It moves nothing.
        </Empty>
      </Page>
    )
  }

  const { totals } = scoped
  const guardedCount = scoped.groups
    .flatMap((group) => group.items)
    .filter(
      (item) => levelOf(item) === 'protected' && (only === 'all' || item.category === only),
    ).length
  const recommended = shown
    .flatMap((row) => row.items)
    .filter((item) => levelOf(item) === 'recommended')
    .map((item) => item.id)
  const narrowed = query.trim() !== '' || only !== 'all' || at !== 'all'

  return (
    <Page
      title="Cleanup"
      aside={
        <>
          {atLeast(totals.recommended.bytes, totals.recommended.at_least)} recommended
          {totals.review.count > 0 &&
            ` · ${atLeast(totals.review.bytes, totals.review.at_least)} to review`}
        </>
      }
      actions={
        <Segmented
          label="Profile"
          value={profile}
          options={(Object.keys(PROFILE_NAME) as Profile[]).map((value) => ({
            value,
            label: PROFILE_NAME[value],
          }))}
          onPick={(next) => {
            reset()
            setOnly('all')
            setAt('all')
            setProfile(next)
          }}
        />
      }
    >
      <div className={table.toolbar}>
        <Search
          label="Search by name, path or project"
          value={query}
          onChange={(next) => {
            reset()
            setQuery(next)
          }}
        />
        <Select
          label="Category"
          value={only}
          options={[
            { value: 'all', label: 'All categories' },
            ...scoped.categories.map((each) => ({ value: each.category, label: each.title })),
          ]}
          onPick={(next) => {
            reset()
            setOnly(next)
          }}
        />
        {profile !== 'recommended' && (
          <Select
            label="Level"
            value={at}
            options={[
              { value: 'all', label: 'All levels' },
              { value: 'recommended', label: 'Recommended' },
              { value: 'review', label: 'Review' },
              { value: 'protected', label: 'Protected' },
            ]}
            onPick={(next) => {
              reset()
              setAt(next)
            }}
          />
        )}
        <span className={table.gap} />
        {only !== 'all' && organizable(only) && (
          <Button kind="plain" icon="organize" onClick={() => go({ name: 'organize', kind: only })}>
            Organize instead
          </Button>
        )}
        {profile === 'custom' && (
          <Button
            kind="plain"
            icon="settings"
            onClick={() => go({ name: 'settings', section: 'cleanup' })}
          >
            Edit profile
          </Button>
        )}
        <Button
          kind="plain"
          className={styles.takeAll}
          disabled={recommended.length === 0}
          onClick={() => picking.pickAll(recommended)}
          data-select-recommended
        >
          Select recommended
        </Button>
      </div>

      <PageBody>
        <div className={styles.notices}>
          {scanning && (
            <Notice role="status">
              A scan is running. This is what the one before it found, until it finishes.
            </Notice>
          )}
          {findings.cancelled && <Notice>{CANCELLED_CAVEAT}</Notice>}
          {findings.kind === 'glance' && <Notice>{GLANCE_CAVEAT}</Notice>}
          <ScanNotice hiccups={findings.hiccups} incomplete={findings.incomplete} />
        </div>

        {rows.length === 0 ? (
          <Nothing
            narrowed={narrowed}
            profile={profile}
            onClear={() => {
              setQuery('')
              setOnly('all')
              setAt('all')
            }}
            elsewhere={potential(findings.totals) + findings.totals.noticed.bytes > 0}
            onDeep={() => setProfile('deep_review')}
          />
        ) : (
          <div role="group" aria-label="Findings" onKeyDown={walk}>
            <Head sort={sort} reversed={reversed} onSort={sortBy} />
            {rows.map((row) => (
              <Row
                key={row.group.id}
                row={row}
                open={isOpen(row)}
                onToggle={() => toggle(row.group.id)}
                picking={picking}
                detail={store.detail?.id ?? null}
              />
            ))}
          </div>
        )}
        <div className={table.end} ref={end}>
          {more ? (
            <Button onClick={() => setDrawn(drawn + PAGE)}>Show more</Button>
          ) : (
            <>
              {PROFILE_MEANING[profile]}
              {guardedCount > 0 && at !== 'protected' && (
                <>
                  {' '}
                  {count(guardedCount, 'protected item')} {guardedCount === 1 ? 'is' : 'are'}{' '}
                  {guarded ? 'listed, and cannot be moved.' : 'not listed.'}{' '}
                  <Link onClick={() => setGuarded(!guarded)}>{guarded ? 'Hide' : 'Show'}</Link>
                </>
              )}
            </>
          )}
        </div>
      </PageBody>

      <SelectionBar
        picking={picking}
        suggestion={totals.recommended}
        onSuggested={() => void cleanRecommended()}
      />
      {menu && <Menu at={menu} onClose={() => setMenu(null)} />}
    </Page>
  )
}

function Head({
  sort,
  reversed,
  onSort,
}: {
  sort: SortOrder
  reversed: boolean
  onSort: (by: SortOrder) => void
}) {
  const column = (by: SortOrder, more = '') => (
    <button
      type="button"
      className={more}
      data-sorted={sort === by ? (reversed ? 'up' : 'down') : undefined}
      aria-label={`Sort by ${SORT_NAMES[by].toLowerCase()}`}
      aria-pressed={sort === by}
      onClick={() => onSort(by)}
    >
      {SORT_NAMES[by]}
      {sort === by && <Icon name="down" size={10} />}
    </button>
  )
  return (
    <div className={`${table.head} ${styles.cleanup}`}>
      <span />
      {column('name')}
      {column('kind', styles.optional)}
      {column('activity', styles.optional)}
      {column('space', styles.headSize)}
      {column('confidence')}
      <span />
    </div>
  )
}

function Row({
  row,
  open,
  onToggle,
  picking,
  detail,
}: {
  row: Shown
  open: boolean
  onToggle: () => void
  picking: Picking
  detail: string | null
}) {
  const { group, items, totals } = row
  const { picked, isCovered, deeds } = picking

  // One thing on its own needs no row to open and another one inside it.
  if (items.length === 1) {
    const item = items[0]!
    const label = nameOf(item)
    return (
      <ItemRow
        item={item}
        title={label === group.title ? group.title : `${group.title}: ${label}`}
        picked={picked.has(item.id)}
        covered={isCovered(item)}
        open={detail === item.id}
        layout="cleanup"
        deeds={deeds}
      />
    )
  }

  const ids = standsFor(items)
  const whole = isWhole(items, picking)
  const sum = figure(totals)
  return (
    <>
      <div
        className={`${table.row} ${styles.cleanup}`}
        data-row
        data-picked={whole || undefined}
      >
        <Tick
          checked={whole}
          some={items.some((item) => picked.has(item.id))}
          disabled={ids.length === 0}
          label={`Select ${group.title}`}
          title={
            totals.recommended.count > 0
              ? `Selects ${count(totals.recommended.count, 'recommended item')}`
              : undefined
          }
          onClick={() => picking.pickAll(ids)}
        />
        <span className={table.lead}>
          <button
            type="button"
            className={table.twist}
            data-twist
            aria-expanded={open}
            aria-label={`${open ? 'Close' : 'Open'} ${group.title}`}
            tabIndex={-1}
            onClick={onToggle}
          >
            <Icon name="chevron" size={12} />
          </button>
          <button
            type="button"
            className={table.main}
            data-main
            aria-expanded={open}
            onClick={onToggle}
          >
            <span className={table.name}>{group.title}</span>
            <span className={table.sub}>
              {[count(row.whole ? group.count : items.length, 'item'), standingOf(group)]
                .filter(Boolean)
                .join(' · ')}
            </span>
          </button>
        </span>
        <span className={`${table.cell} ${styles.optional}`}>{CATEGORY[group.category].title}</span>
        <span className={`${table.cell} ${styles.optional}`}>
          {group.last_active_unix === null ? 'unknown' : whenish(group.last_active_unix)}
        </span>
        <span className={table.number} data-strong>
          {sum.at_least ? `≥ ${bytes(sum.bytes)}` : bytes(sum.bytes)}
        </span>
        <span className={table.cell}>
          <LevelTag level={levelIn(totals)} />
        </span>
        <span />
      </div>
      {open &&
        nested(items).map(({ item, depth }) => (
          <ItemRow
            key={item.id}
            item={item}
            inside
            depth={depth}
            picked={picked.has(item.id)}
            covered={isCovered(item)}
            open={detail === item.id}
            layout="cleanup"
            deeds={deeds}
          />
        ))}
      {open && row.whole && group.count > group.items.length && (
        <p className={table.end}>
          The {group.items.length} largest are listed. {group.count - group.items.length} smaller
          ones are part of the total.
        </p>
      )}
    </>
  )
}

function Nothing({
  narrowed,
  profile,
  elsewhere,
  onClear,
  onDeep,
}: {
  narrowed: boolean
  profile: Profile
  elsewhere: boolean
  onClear: () => void
  onDeep: () => void
}) {
  if (narrowed) {
    return (
      <Empty title="No matches" actions={<Button onClick={onClear}>Clear filters</Button>}>
        Nothing from the last scan matches this search and these filters.
      </Empty>
    )
  }
  if (elsewhere && profile !== 'deep_review') {
    return (
      <Empty
        icon="check"
        title={profile === 'recommended' ? 'Nothing to recommend' : 'Nothing in this profile'}
        actions={<Button onClick={onDeep}>Open deep review</Button>}
      >
        There are other things from the last scan that only you can judge.
      </Empty>
    )
  }
  return (
    <Empty icon="check" title="Nothing to clean up">
      The last scan found nothing that looks unnecessary.
    </Empty>
  )
}
