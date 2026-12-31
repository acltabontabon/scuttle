import { useEffect, useMemo, useRef, useState } from 'react'

import { useStore } from '@/app/store'
import { Menu, type MenuAt } from '@/components/Menu'
import table from '@/components/table.module.css'
import { Button, Empty, Page, PageBody, Search, Tick, Unavailable, Waiting } from '@/components/ui'
import { useRows } from '@/components/useRows'
import { expiryHint } from '@/features/background/phrasing'
import { applyPick } from '@/features/cleanup/selection'
import { allOf, bytes, count } from '@/lib/format'
import { api } from '@/lib/ipc'
import { Icon } from '@/visuals/Icon'

import { HELD_ORDER, ownerOf, sum, type HeldOrder } from './held'
import { HeldRow } from './HeldRow'

import styles from './Quarantine.module.css'

/**
 * Quarantine: what was moved out of the way, and can go back.
 *
 * It is also the only place space actually comes back from, so it says which
 * of the two figures is which: held, and freed.
 */
export function Quarantine() {
  const { held, refreshHeld, restore, askRemoval, go, background, say, moving } = useStore()
  const [failed, setFailed] = useState(false)
  const [picked, setPicked] = useState<ReadonlySet<string>>(() => new Set())
  const [open, setOpen] = useState<string | null>(null)
  const [order, setOrder] = useState<HeldOrder>('date')
  const [query, setQuery] = useState('')
  const [busy, setBusy] = useState(false)
  const [menu, setMenu] = useState<MenuAt | null>(null)
  const anchor = useRef<string | null>(null)
  const walk = useRows()

  useEffect(() => {
    void refreshHeld().then((ok) => setFailed(!ok))
  }, [refreshHeld])

  const items = useMemo(() => {
    const needle = query.trim().toLocaleLowerCase()
    return [...(held?.items ?? [])]
      .filter((item) =>
        [item.display_name, item.original_path, ownerOf(item) ?? ''].some((text) =>
          text.toLocaleLowerCase().includes(needle),
        ),
      )
      .sort(HELD_ORDER[order])
  }, [held, order, query])

  if (!held) {
    return (
      <Page title="Quarantine">
        {failed ? (
          <Unavailable
            what="quarantine"
            onRetry={() => {
              setFailed(false)
              void refreshHeld().then((ok) => setFailed(!ok))
            }}
          />
        ) : (
          <Waiting what="Loading quarantine…" />
        )}
      </Page>
    )
  }

  const here = items.filter((item) => item.connected)
  const chosen = here.filter((item) => picked.has(item.id))
  const back = chosen.filter((item) => item.status !== 'removing')
  const ids = (of: typeof items) => of.map((item) => item.id)
  const reveal = () =>
    void api
      .revealQuarantineRoot()
      .catch(() => say('Could not open the quarantine folder.', { tone: 'warn' }))
  const bringBack = async () => {
    setBusy(true)
    await restore(ids(back))
    setPicked(new Set())
    setBusy(false)
  }

  const column = (by: HeldOrder, name: string, more = '') => (
    <button
      type="button"
      className={more}
      data-sorted={order === by ? 'down' : undefined}
      aria-pressed={order === by}
      aria-label={`Sort by ${name.toLowerCase()}`}
      onClick={() => setOrder(by)}
    >
      {name}
      {order === by && <Icon name="down" size={10} />}
    </button>
  )

  return (
    <Page
      title="Quarantine"
      aside={held.items.length > 0 ? count(held.items.length, 'item') : undefined}
      actions={
        held.items.length > 0 && (
          <>
            <Button kind="plain" icon="external" onClick={reveal}>
              Open folder
            </Button>
            {chosen.length === 0 && here.length > 0 && query === '' && (
              <Button disabled={moving} onClick={() => void askRemoval(ids(here))}>
                {here.length === 1
                  ? 'Remove it permanently…'
                  : `Remove ${allOf(here.length)} permanently…`}
              </Button>
            )}
          </>
        )
      }
    >
      <PageBody>
        <div className={styles.summary}>
          <dl>
            <dt>Held in quarantine</dt>
            <dd>{bytes(held.held_bytes)}</dd>
          </dl>
          <dl>
            <dt>Freed by removing permanently</dt>
            <dd>{bytes(held.released_bytes)}</dd>
          </dl>
          <p>
            Items here still take up space on the drive they came from. What can be rebuilt or
            downloaded again is removed permanently after {held.retention_days} days.{' '}
            {expiryHint(background?.mode ?? false)} Everything else stays until you remove it.
          </p>
        </div>

        {held.items.length === 0 ? (
          <Empty
            icon="quarantine"
            title="Quarantine is empty"
            actions={<Button onClick={() => go({ name: 'cleanup' })}>Open cleanup</Button>}
          >
            What you clean up waits here first, and can be restored to where it was.
          </Empty>
        ) : (
          <>
            {held.items.length > 8 && (
              <div className={table.toolbar}>
                <Search label="Search by name, path or project" value={query} onChange={setQuery} />
              </div>
            )}
            <div role="group" aria-label="Items in quarantine" onKeyDown={walk}>
              <div className={`${table.head} ${styles.cols}`}>
                <Tick
                  checked={here.length > 0 && chosen.length === here.length}
                  some={chosen.length > 0}
                  disabled={here.length === 0}
                  label="Select everything listed"
                  onClick={() =>
                    setPicked(new Set(chosen.length === here.length ? [] : ids(here)))
                  }
                />
                {column('name', 'Name')}
                <span className={styles.optional}>Belongs to</span>
                {column('date', 'Moved', styles.optional)}
                {column('expiry', 'Expires')}
                {column('space', 'Size', styles.end)}
                <span />
                <span />
              </div>
              {items.map((item) => (
                <HeldRow
                  key={item.id}
                  item={item}
                  picked={picked.has(item.id)}
                  open={open === item.id}
                  onPick={(run) => {
                    setPicked(applyPick(here, picked, item.id, run ? anchor.current : null))
                    anchor.current = item.id
                  }}
                  onToggle={() => setOpen(open === item.id ? null : item.id)}
                  onMenu={setMenu}
                />
              ))}
              {items.length === 0 && <p className={table.end}>Nothing in quarantine matches that.</p>}
            </div>
          </>
        )}
      </PageBody>

      {chosen.length > 0 && (
        <div className={styles.bar} role="region" aria-label="Selected">
          <p role="status">
            {count(chosen.length, 'item')} selected · {bytes(sum(chosen))}
          </p>
          <Button kind="plain" onClick={() => setPicked(new Set())}>
            Clear
          </Button>
          <Button disabled={busy || moving} onClick={() => void askRemoval(ids(chosen))}>
            Remove permanently…
          </Button>
          <Button
            kind="primary"
            disabled={busy || moving || back.length === 0}
            onClick={() => void bringBack()}
          >
            {busy ? 'Restoring…' : 'Restore'}
          </Button>
        </div>
      )}
      {menu && <Menu at={menu} onClose={() => setMenu(null)} />}
    </Page>
  )
}
