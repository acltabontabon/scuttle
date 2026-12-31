import { useEffect, useMemo, useState } from 'react'

import { useStore } from '@/app/store'
import { Unavailable, Waiting } from '@/components/Unavailable'
import { expiryHint } from '@/features/background/phrasing'
import { allOf, bytes, count } from '@/lib/format'
import { api } from '@/lib/ipc'
import type { HeldItem } from '@/lib/types'
import { Scuttle } from '@/visuals/Scuttle'

import { DrawerItem } from './DrawerItem'
import { History } from './History'

import styles from './Drawer.module.css'

/**
 * The drawer.
 *
 * Quarantine is the whole safety story made visible: things move *somewhere*
 * rather than disappearing, and the somewhere looks like a shallow open box
 * with the objects still sitting in it. Nothing here is a database table.
 *
 * It is also the only place space actually comes back from, so it says which
 * of the two figures is which: held, and given back.
 */
export function Drawer() {
  const { drawer, refreshDrawer, restore, askRemoval, go, background, say, moving } = useStore()
  const [failed, setFailed] = useState(false)
  const [picked, setPicked] = useState<ReadonlySet<string>>(() => new Set())

  const load = () => {
    setFailed(false)
    void refreshDrawer().then((ok) => setFailed(!ok))
  }

  useEffect(() => {
    void refreshDrawer().then((ok) => setFailed(!ok))
  }, [refreshDrawer])

  const items = useMemo(() => drawer?.items ?? [], [drawer])
  const here = items.filter((item) => item.connected)
  const chosen = here.filter((item) => picked.has(item.id))

  if (!drawer) {
    return failed ? (
      <Unavailable what="the Drawer" onRetry={load} />
    ) : (
      <Waiting what="Opening the Drawer…" />
    )
  }

  const going = chosen.length > 0 ? chosen : here
  const goingBytes = sum(going)
  const away = items.length - here.length

  return (
    <div className={styles.room}>
      <header className={styles.head}>
        <div className={styles.headText}>
          <h2 className={styles.title}>The Drawer</h2>
          {items.length === 0 ? (
            <p className={styles.line}>
              Nothing in here. Things you clean up wait here before they go anywhere.
            </p>
          ) : (
            <>
              <p className={styles.tally}>
                {count(items.length, 'thing')} · {bytes(drawer.held_bytes)} held
              </p>
              <p className={styles.line}>
                These still take up that much space. Put anything back whenever you like, or remove
                it for good to get the space.
              </p>
              {/*
                Retention: only rebuildable things expire, and the sweep runs
                on the application's schedule rather than at an hour, so the
                sentence says no more than that.
              */}
              <p className={styles.policy}>
                {`What can be rebuilt or downloaded again expires after ${drawer.retention_days} days. `}
                {items.some((item) => item.keep === false) && expiryHint(background?.mode ?? false)}
                {' Everything else stays until you remove it.'}
              </p>
            </>
          )}
          {drawer.released_bytes > 0 && (
            <p className={styles.released}>
              {bytes(drawer.released_bytes)} given back so far by removing things for good.
            </p>
          )}
        </div>

        {/*
          The one action that frees anything, standing opposite the tally it
          acts on. It opens a sheet that names what would go; nothing is
          removed from here directly.
        */}
        {here.length > 0 && (
          <div className={styles.headAction}>
            <button
              className={styles.emptyAction}
              disabled={moving}
              onClick={() => void askRemoval(going.map((item) => item.id))}
            >
              {chosen.length > 0
                ? `Remove ${chosen.length} for good…`
                : here.length === 1
                  ? 'Remove it for good…'
                  : `Remove ${allOf(here.length)} for good…`}
            </button>
            <span className={styles.emptyHint}>
              gives back {bytes(goingBytes)}
              {chosen.length > 0 && (
                <>
                  {' · '}
                  <button className={styles.forever} onClick={() => setPicked(new Set())}>
                    Clear
                  </button>
                </>
              )}
            </span>
          </div>
        )}
      </header>

      <div className={styles.drawer}>
        <div className={styles.tray}>
          {items.length === 0 ? (
            <div className={styles.empty}>
              <Scuttle mood="asleep" size={76} />
              {/* The route back already sits in the footer a few lines down;
                  repeating it here was two links to the same place. */}
              <p className={styles.emptyLine}>Empty, and that is fine.</p>
            </div>
          ) : (
            <ul className={styles.shelfGrid}>
              {items.map((item, index) => (
                <DrawerItem
                  key={item.id}
                  item={item}
                  index={index}
                  picked={picked.has(item.id)}
                  onPick={() =>
                    setPicked((now) => {
                      const next = new Set(now)
                      if (!next.delete(item.id)) next.add(item.id)
                      return next
                    })
                  }
                  onRestore={restore}
                  onRemove={(id) => void askRemoval([id])}
                />
              ))}
            </ul>
          )}
          <History drawer={drawer} />
        </div>
      </div>

      <div className={styles.foot}>
        <button className={styles.footLink} onClick={() => go({ name: 'findings' })}>
          ← Back to findings
        </button>
        {away > 0 && (
          <span>
            {count(away, 'thing')} {away === 1 ? 'is' : 'are'} on a drive that is not connected.
          </span>
        )}
        {items.length > 0 && (
          <button
            className={styles.footLink}
            onClick={() => {
              void api.revealQuarantineRoot().catch(() => {
                say('Could not open the Drawer folder.', { tone: 'warn' })
              })
            }}
          >
            Open the Drawer folder
          </button>
        )}
      </div>
    </div>
  )
}

export function sum(items: readonly HeldItem[]): number {
  return items.reduce((total, item) => total + item.size, 0)
}
