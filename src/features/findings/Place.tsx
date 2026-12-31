import { useId, useState } from 'react'

import { useStore } from '@/app/store'
import { Tick } from '@/components/Tick'
import { allOf, atLeast, bytes, count, findingBytes } from '@/lib/format'
import { platform } from '@/lib/platform'
import type { Candidate, OriginKind } from '@/lib/types'
import { Glyph } from '@/visuals/Glyph'
import { Icon } from '@/visuals/Icon'

import { because, bytesOf, coveredBy, figure, nameOf, nested, standingOf, type Index, type Shown } from './browse'
import { canPick, LEVEL_NAME, levelOf } from './levels'

import styles from './Place.module.css'

/** How many rows a long list shows before somebody asks for all of them. */
const SHORT = 8

const IGNORE: Record<OriginKind, string> = {
  project: 'Ignore this project',
  worktree: 'Ignore this worktree',
  application: 'Ignore this app',
  game: 'Ignore this game',
  tool: 'Ignore this tool',
  folder: 'Ignore this folder',
}

/**
 * One project, game, application or tool, and everything found about it.
 *
 * Closed, it says whose this is, whether anyone still uses it and how much is
 * certain. Open, it lists what there is in plain words and offers the few
 * things a person might want to do about all of it. The tick beside the name
 * only ever takes what is recommended: the rest is ticked one by one, having
 * been read.
 */
export function Place({
  shown,
  open,
  onToggle,
  picked,
  index,
  onPick,
  onSet,
}: {
  shown: Shown
  open: boolean
  onToggle: () => void
  picked: ReadonlySet<string>
  index: Index
  onPick: (id: string, extend: boolean) => void
  onSet: (ids: readonly string[], on: boolean) => void
}) {
  const { group, items, totals } = shown
  const { moving, quarantineMany, keep, ignore, reveal } = useStore()
  const [all, setAll] = useState(false)
  const inside = useId()

  const recommended = items.filter((item) => levelOf(item) === 'recommended')
  const pickable = items.filter(canPick)
  const ticked = pickable.filter((item) => picked.has(item.id))
  const every = recommended.length > 0 && recommended.every((item) => picked.has(item.id))
  const { bytes: size, at_least: floor } = figure(totals)

  const rows = nested(items)
  const short = !all && rows.length > SHORT + 2
  const first = items[0]!
  const origin = group.origin
  const ignorable = origin?.path
    ? ({ scope: 'origin', label: IGNORE[origin.kind] } as const)
    : first.associated_app
      ? ({ scope: 'app', label: 'Ignore this app' } as const)
      : null

  return (
    <section className={styles.place} data-open={open || undefined} aria-label={group.title}>
      <div className={styles.head}>
        {recommended.length > 0 ? (
          <Tick
            checked={every}
            some={!every && ticked.length > 0}
            disabled={moving}
            label={`Select what is recommended in ${group.title}: ${count(recommended.length, 'thing')}, ${bytes(totals.recommended.bytes)}`}
            onClick={() => onSet((every ? pickable : recommended).map((item) => item.id), !every)}
          />
        ) : (
          <span className={styles.noTick} aria-hidden="true" />
        )}
        <button
          className={styles.toggle}
          onClick={onToggle}
          aria-expanded={open}
          aria-controls={open ? inside : undefined}
        >
          <span className={styles.glyph}>
            <Glyph category={group.category} size={28} />
          </span>
          <span className={styles.title}>{group.title}</span>
          <span className={styles.size}>{atLeast(size, floor)}</span>
          <span className={styles.standing}>{standingOf(group)}</span>
          <span className={styles.split}>
            {totals.recommended.count > 0 && (
              <span>
                <span className={styles.dot} data-level="recommended" aria-hidden="true" />
                {bytes(totals.recommended.bytes)} recommended
              </span>
            )}
            {totals.review.count > 0 && (
              <span>
                <span className={styles.dot} data-level="review" aria-hidden="true" />
                {bytes(totals.review.bytes)} {totals.recommended.count > 0 ? 'more ' : ''}to review
              </span>
            )}
            {totals.recommended.count + totals.review.count === 0 && (
              <span>
                <span
                  className={styles.dot}
                  data-level={totals.noticed.count > 0 ? 'review' : 'protected'}
                  aria-hidden="true"
                />
                {totals.noticed.count > 0 ? 'only you can tell' : 'protected'}
              </span>
            )}
          </span>
          <span className={styles.chevron} aria-hidden="true">
            <Icon name="arrow" size={15} />
          </span>
        </button>
      </div>

      {open && (
        <div className={styles.inside} id={inside}>
          <ul className={styles.rows} aria-label={`Found in ${group.title}`}>
            {(short ? rows.slice(0, SHORT) : rows).map(({ item, depth }) => (
              <Row
                key={item.id}
                item={item}
                depth={depth}
                on={picked.has(item.id)}
                covered={coveredBy(item, (id) => picked.has(id), index)}
                onPick={onPick}
              />
            ))}
          </ul>
          {short && (
            <button className={styles.more} onClick={() => setAll(true)}>
              Show {allOf(rows.length)}
            </button>
          )}
          {!short && group.count > group.items.length && (
            <p className={styles.note}>
              These are the largest {group.items.length} of {group.count.toLocaleString('en-US')}.
              The rest come up once these are dealt with.
            </p>
          )}
          {group.note && <p className={styles.note}>{group.note}</p>}

          <div className={styles.actions}>
            {recommended.length > 0 && (
              <button
                className={styles.clean}
                disabled={moving}
                onClick={() => void quarantineMany(recommended.map((item) => item.id))}
              >
                Clean up {recommended.length === items.length ? '' : `${recommended.length} recommended `}·{' '}
                {bytes(bytesOf(recommended, index))}…
              </button>
            )}
            {pickable.length > 1 && pickable.length > recommended.length && !short && (
              <button
                className={styles.quiet}
                disabled={moving}
                onClick={() =>
                  onSet(
                    pickable.map((item) => item.id),
                    ticked.length < pickable.length,
                  )
                }
              >
                {ticked.length < pickable.length ? `Select ${allOf(pickable.length)}` : 'Select none'}
              </button>
            )}
            <button className={styles.quiet} disabled={moving} onClick={() => void keep(items)}>
              {items.length === 1 ? 'Keep it' : `Keep ${allOf(items.length)}`}
            </button>
            {ignorable && (
              <button
                className={styles.quiet}
                disabled={moving}
                onClick={() => void ignore(first, ignorable.scope)}
              >
                {ignorable.label}
              </button>
            )}
            {(origin?.path || items.length === 1) && (
              <button className={styles.quiet} onClick={() => void reveal(first, !!origin?.path)}>
                Show in {platform() === 'windows' ? 'Explorer' : 'Finder'}
              </button>
            )}
          </div>
        </div>
      )}
    </section>
  )
}

/** One finding: what it is, how sure Scuttle is, and why. */
function Row({
  item,
  depth,
  on,
  covered,
  onPick,
}: {
  item: Candidate
  depth: number
  on: boolean
  covered: boolean
  onPick: (id: string, extend: boolean) => void
}) {
  const { openDetail, moving } = useStore()
  const level = levelOf(item)
  const name = nameOf(item)
  const why = because(item)
  const locked = !canPick(item)
  const reason =
    level === 'protected'
      ? 'Protected. Scuttle will not move this.'
      : locked
        ? 'Part of an application. Never moved in a batch; open it to decide.'
        : covered
          ? 'Goes along with what it is part of.'
          : undefined

  return (
    <li
      className={styles.row}
      data-picked={on || covered || undefined}
      style={{ '--depth': depth } as React.CSSProperties}
    >
      <Tick
        checked={on || covered}
        disabled={locked || covered || moving}
        label={reason ? `${name}: ${reason}` : `Select ${name}, ${findingBytes(item)}`}
        title={reason}
        onClick={(event) => onPick(item.id, event.shiftKey)}
      />
      <button className={styles.item} onClick={() => openDetail(item)} title={item.path}>
        <span className={styles.name}>{name}</span>
        <span className={styles.itemSize}>
          {findingBytes(item)}
          {item.group.length > 1 && <span className={styles.whole}> of {bytes(item.group_bytes)}</span>}
        </span>
        <span className={styles.why}>
          <span className={styles.badge} data-level={level}>
            <span className={styles.dot} data-level={level} aria-hidden="true" />
            {LEVEL_NAME[level]}
          </span>
          {covered && ' Included above.'} {why}
          {why && !/[.?!]$/.test(why) && '.'}
        </span>
        {item.details.cost && level !== 'protected' && (
          <span className={styles.cost}>{item.details.cost}</span>
        )}
      </button>
    </li>
  )
}
