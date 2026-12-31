import { IconButton, LevelTag, Prose, Tick } from '@/components/ui'
import table from '@/components/table.module.css'
import { bytes, findingBytes, whenish } from '@/lib/format'
import type { Candidate } from '@/lib/types'
import { CATEGORY } from '@/visuals/categories'
import { Icon } from '@/visuals/Icon'

import { because, nameOf } from './browse'
import { canPick, levelOf } from './levels'

import styles from './Cleanup.module.css'

export interface RowDeeds {
  onPick: (id: string, run: boolean) => void
  onOpen: (item: Candidate) => void
  onMenu: (item: Candidate, x: number, y: number) => void
}

/**
 * One finding in a list: on its own, or inside what it belongs to.
 *
 * `covered` is something that goes anyway, because what it lies in is ticked.
 */
export function ItemRow({
  item,
  title,
  inside = false,
  depth = 0,
  picked,
  covered,
  open,
  layout,
  deeds,
}: {
  item: Candidate
  /** What it is called here, if not by its own name. */
  title?: string
  inside?: boolean
  depth?: number
  picked: boolean
  covered: boolean
  open: boolean
  layout: 'cleanup' | 'developer'
  deeds: RowDeeds
}) {
  const level = levelOf(item)
  const pickable = canPick(item)
  const name = title ?? nameOf(item)
  const why = because(item)
  return (
    <div
      className={`${table.row} ${styles[layout]}`}
      data-row
      data-inside={inside || undefined}
      data-picked={picked || covered || undefined}
      data-open={open || undefined}
      onContextMenu={(event) => {
        event.preventDefault()
        deeds.onMenu(item, event.clientX, event.clientY)
      }}
    >
      <Tick
        checked={picked || covered}
        disabled={!pickable || covered}
        label={`Select ${name}`}
        title={
          covered
            ? 'Included: it is inside something you selected'
            : pickable
              ? undefined
              : level === 'protected'
                ? 'Protected'
                : 'Part of an application. Open it to move it on its own.'
        }
        onClick={(event) => deeds.onPick(item.id, event.shiftKey)}
      />
      <span className={table.lead} style={{ paddingLeft: inside ? 21 + depth * 16 : undefined }}>
        {!inside && (
          <span className={table.icon}>
            <Icon name={CATEGORY[item.category].icon} />
          </span>
        )}
        <button
          type="button"
          className={table.main}
          data-main
          aria-label={`${name}, ${findingBytes(item)}, ${level}. Show details`}
          onClick={() => deeds.onOpen(item)}
        >
          <span className={table.name}>{name}</span>
          {why && (
            <span className={table.sub}>
              <Prose>{why}</Prose>
            </span>
          )}
        </button>
      </span>
      {layout === 'cleanup' && (
        <span className={`${table.cell} ${styles.optional}`}>
          {inside ? '' : CATEGORY[item.category].title}
        </span>
      )}
      <span className={`${table.cell} ${styles.optional}`}>
        {item.modified_unix === null ? 'unknown' : whenish(item.modified_unix)}
      </span>
      {layout === 'developer' && (
        <span className={`${table.cell} ${styles.levelWide}`}>
          <LevelTag level={level} />
        </span>
      )}
      <span className={table.number} data-strong={!inside || undefined}>
        {item.details.disk?.partial ? `≥ ${bytes(item.size)}` : bytes(item.size)}
      </span>
      {layout === 'cleanup' && (
        <span className={table.cell}>
          <LevelTag level={level} />
        </span>
      )}
      <IconButton
        icon="more"
        label={`More about ${name}`}
        aria-haspopup="menu"
        onClick={(event) => {
          const box = event.currentTarget.getBoundingClientRect()
          deeds.onMenu(item, box.right - 190, box.bottom + 2)
        }}
      />
    </div>
  )
}
