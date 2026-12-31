import { useState } from 'react'

import { useStore } from '@/app/store'
import table from '@/components/table.module.css'
import { Button, IconButton, Link, Notice, Tick } from '@/components/ui'
import type { MenuAt } from '@/components/Menu'
import { revealLabel } from '@/features/cleanup/menus'
import { bytes, count, daysUntil, moment, shortPath, whenish } from '@/lib/format'
import { api } from '@/lib/ipc'
import type { HeldItem } from '@/lib/types'
import { CATEGORY } from '@/visuals/categories'
import { Icon } from '@/visuals/Icon'

import { expiryLabel, expiryState, ownerOf } from './held'

import styles from './Quarantine.module.css'

/**
 * One thing in quarantine. It owns what happens to it: the control stays
 * disabled until the core has answered, and a failure is said here, beside
 * the thing it happened to.
 */
export function HeldRow({
  item,
  picked,
  open,
  onPick,
  onToggle,
  onMenu,
}: {
  item: HeldItem
  picked: boolean
  open: boolean
  onPick: (run: boolean) => void
  onToggle: () => void
  onMenu: (at: MenuAt) => void
}) {
  const { restore, askRemoval, say, moving } = useStore()
  const [busy, setBusy] = useState(false)
  const [failed, setFailed] = useState(false)

  const left = daysUntil(item.expires_unix)
  // Started to go for good and not finished: what is left is not worth
  // restoring, so finishing is all there is to do.
  const leaving = item.status === 'removing'
  const inside = item.item_count ?? 0
  const pieces = item.mode === 'contents' || item.mode === 'parts'
  const expires = !leaving && item.keep === false

  const bringBack = async () => {
    if (busy) return
    setBusy(true)
    setFailed(false)
    setFailed(!(await restore([item.id])))
    setBusy(false)
  }
  const reveal = () =>
    void api
      .revealQuarantined(item.id)
      .catch(() => say(`Could not show ${item.display_name}.`, { tone: 'warn' }))
  const menu = (x: number, y: number) =>
    onMenu({
      x,
      y,
      items: [
        ...(leaving
          ? []
          : [
              {
                label: 'Restore',
                icon: 'restore' as const,
                disabled: !item.connected || moving,
                run: () => void bringBack(),
              },
            ]),
        { label: revealLabel(), icon: 'external', disabled: !item.connected, run: reveal },
        'line',
        {
          label: 'Remove permanently…',
          icon: 'trash',
          tone: 'danger',
          disabled: !item.connected || moving,
          run: () => void askRemoval([item.id]),
        },
      ],
    })

  const state = !item.connected
    ? 'Drive not connected'
    : leaving
      ? 'Removal unfinished'
      : item.attention
        ? 'Needs attention'
        : expires
          ? expiryLabel(left)
          : 'Kept'

  return (
    <>
      <div
        className={`${table.row} ${styles.cols}`}
        data-row
        data-picked={picked || undefined}
        data-open={open || undefined}
        aria-busy={busy || undefined}
        onContextMenu={(event) => {
          event.preventDefault()
          menu(event.clientX, event.clientY)
        }}
      >
        <Tick
          checked={picked}
          disabled={busy || !item.connected}
          label={`Select ${item.display_name}`}
          onClick={(event) => onPick(event.shiftKey)}
        />
        <span className={`${table.lead} ${item.connected ? '' : styles.away}`}>
          <span className={table.icon}>
            <Icon name={CATEGORY[item.category].icon} />
          </span>
          <button
            type="button"
            className={table.main}
            data-main
            aria-expanded={open}
            onClick={onToggle}
          >
            <span className={table.name}>{item.display_name}</span>
            <span className={table.sub}>{shortPath(item.original_path)}</span>
          </button>
        </span>
        <span className={`${table.cell} ${styles.optional}`}>
          {ownerOf(item) ?? CATEGORY[item.category].title}
        </span>
        <span className={`${table.cell} ${styles.optional}`}>{whenish(item.quarantined_unix)}</span>
        <span
          className={`${table.cell} ${
            leaving || item.attention || (expires && expiryState(left) !== 'fine') ? styles.soon : ''
          }`}
          title={expires ? undefined : item.connected ? 'Stays until you remove it' : undefined}
        >
          {state}
        </span>
        <span className={table.number} data-strong>
          {bytes(item.size)}
        </span>
        <span className={styles.end}>
          {!leaving && (
            <Link disabled={busy || !item.connected || moving} onClick={() => void bringBack()}>
              {busy ? 'Restoring…' : 'Restore'}
            </Link>
          )}
        </span>
        <IconButton
          icon="more"
          label={`More about ${item.display_name}`}
          aria-haspopup="menu"
          onClick={(event) => {
            const box = event.currentTarget.getBoundingClientRect()
            menu(box.right - 190, box.bottom + 2)
          }}
        />
      </div>

      {(open || failed) && (
        <div className={styles.open}>
          {failed && (
            <Notice tone="warn" role="status">
              This could not be restored. It is still in quarantine.
            </Notice>
          )}
          {!item.connected && (
            <Notice>Connect the drive it is on to restore or remove it.</Notice>
          )}
          {leaving && (
            <Notice tone="warn">
              Only part of this could be removed, because something in it was in use. What is left no
              longer works on its own.
            </Notice>
          )}
          {item.attention && (
            <Notice tone="warn">
              A move was interrupted, and Scuttle kept everything it was not sure about. Nothing was
              deleted, and the originals were left where they were.
            </Notice>
          )}
          <dl className={styles.facts}>
            <dt>Original location</dt>
            <dd className={`${styles.path} selectable`}>{item.original_path}</dd>
            <dt>Moved</dt>
            <dd>{moment(item.quarantined_unix)}</dd>
            <dt>Contents</dt>
            <dd>
              {pieces
                ? `${count(inside, item.mode === 'parts' ? 'piece' : 'file')} of that folder`
                : 'All of it'}
              , {bytes(item.size)}
            </dd>
            <dt>Retention</dt>
            <dd>
              {leaving
                ? 'Being removed permanently'
                : expires
                  ? `${expiryLabel(left)}: it can be rebuilt or downloaded again`
                  : 'Stays until you remove it'}
            </dd>
          </dl>
          <div className={styles.actions}>
            {!leaving && (
              <Button
                icon="restore"
                disabled={busy || !item.connected || moving}
                onClick={() => void bringBack()}
              >
                Restore
              </Button>
            )}
            <Button disabled={!item.connected} onClick={reveal}>
              {revealLabel()}
            </Button>
            <Button
              kind="plain"
              disabled={busy || !item.connected || moving}
              onClick={() => void askRemoval([item.id])}
            >
              {leaving ? 'Finish removing…' : 'Remove permanently…'}
            </Button>
          </div>
        </div>
      )}
    </>
  )
}
