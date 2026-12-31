import { useRef, useState } from 'react'

import { bytes, count, daysUntil, shortPath } from '@/lib/format'
import type { HeldItem } from '@/lib/types'
import { Tick } from '@/components/Tick'
import { Glyph } from '@/visuals/Glyph'

import styles from './Drawer.module.css'

/**
 * One thing filed in the drawer.
 *
 * Split out from the drawer itself because each slip owns real state: an
 * operation in flight, and a failure that belongs beside the item it happened
 * to rather than in a toast at the edge of the screen.
 */
interface DrawerItemProps {
  item: HeldItem
  /** Staggers the settling animation. */
  index: number
  picked: boolean
  onPick: () => void
  onRestore: (ids: string[]) => Promise<boolean>
  /** Opens the sheet that says what removing it means. Removes nothing. */
  onRemove: (id: string) => void
}

export function DrawerItem({ item, index, picked, onPick, onRestore, onRemove }: DrawerItemProps) {
  const [busy, setBusy] = useState(false)
  const [failed, setFailed] = useState(false)
  const [showPath, setShowPath] = useState(false)
  const card = useRef<HTMLLIElement>(null)

  const left = daysUntil(item.expires_unix)
  // Started to go for good and not finished: what is left is not worth
  // putting back, so finishing is all there is to do.
  const leaving = item.status === 'removing'
  const inside = item.item_count ?? 0

  /**
   * Nothing is claimed before it has happened, and nothing can be asked for
   * twice: the control stays disabled until the core has answered. If it
   * answers badly the item is still here, so the reason belongs here too.
   */
  const putBack = async () => {
    if (busy) return
    setBusy(true)
    setFailed(false)
    const ok = await onRestore([item.id])
    if (!ok) {
      setFailed(true)
      // Focus would otherwise be lost on a control that is about to re-enable
      // under a message nobody was told about.
      card.current?.focus()
    }
    setBusy(false)
  }

  return (
    <li
      ref={card}
      className={styles.card}
      data-busy={busy || !item.connected || undefined}
      data-picked={picked || undefined}
      tabIndex={-1}
      style={{ animationDelay: `${Math.min(index, 8) * 45}ms` }}
    >
      <span className={styles.cardGlyph}>
        <Glyph category={item.category} size={22} />
        {item.connected && (
          <Tick
            checked={picked}
            disabled={busy}
            label={`Select ${item.display_name}`}
            onClick={onPick}
          />
        )}
      </span>
      <span className={styles.cardName} title={item.display_name}>
        {item.display_name}
      </span>
      <span className={styles.cardSize}>
        {bytes(item.size)}
        {inside > 1 && (item.mode === 'contents' || item.mode === 'parts') && (
          <span className={styles.cardCount}>
            {' · '}
            {count(inside, item.mode === 'parts' ? 'piece' : 'file')}
          </span>
        )}
      </span>

      <span className={styles.cardMeta}>
        {/*
          A real button, so the full original location is reachable by
          keyboard. It is labelled "from" because the path it shows is where
          this came from, not where it is now — it is in the drawer now, and
          those are easy to confuse.
        */}
        <button
          className={styles.cardFrom}
          onClick={() => setShowPath((on) => !on)}
          aria-expanded={showPath}
          title={item.original_path}
        >
          from {showPath ? item.original_path : shortPath(item.original_path)}
        </button>
        {leaving ? null : item.keep === false ? (
          <span className={styles.cardExpiry} data-state={expiryState(left)}>
            {expiryLabel(left)}
          </span>
        ) : (
          <span className={styles.cardExpiry} data-state="fine">
            kept until you remove it
          </span>
        )}
      </span>

      {item.connected ? (
        <span className={styles.cardActions}>
          {!leaving && (
            <button className={styles.restore} disabled={busy} onClick={() => void putBack()}>
              {busy ? 'Putting it back…' : 'Put it back'}
            </button>
          )}
          <button
            className={styles.forever}
            disabled={busy}
            onClick={() => onRemove(item.id)}
            aria-label={`Remove ${item.display_name} for good`}
          >
            {leaving ? 'Finish removing…' : 'Remove for good…'}
          </button>
        </span>
      ) : (
        <p className={styles.cardAttention}>
          On a drive that is not connected. Connect it to put this back or remove it.
        </p>
      )}

      {leaving && (
        <p className={styles.cardAttention}>
          Only part of this could be removed, because something in it would not go. What is left no
          longer works on its own.
        </p>
      )}

      {item.attention && (
        <p className={styles.cardAttention}>
          A move to the Drawer was interrupted, and Scuttle kept everything it was not sure
          about. Nothing was deleted, and the originals were left where they were.
        </p>
      )}

      {failed && (
        <p className={styles.cardFailure} role="status">
          Could not put that back. It is still here.
        </p>
      )}
    </li>
  )
}

/**
 * How much time is left, in words.
 *
 * Deliberately vague about the moment of deletion, because the sweep runs at
 * startup rather than on a timer: something can sit past its date for as long
 * as the application stays closed. "Goes at next start" is what actually
 * happens; "deleted today" would not be true.
 */
export function expiryLabel(daysLeft: number): string {
  if (daysLeft === 0) return 'expired · goes at next start'
  if (daysLeft === 1) return '1 day left'
  return `${daysLeft} days left`
}

/** Only the last couple of days get any emphasis; everything else is calm. */
export function expiryState(daysLeft: number): 'expired' | 'soon' | 'fine' {
  if (daysLeft === 0) return 'expired'
  if (daysLeft <= 2) return 'soon'
  return 'fine'
}
