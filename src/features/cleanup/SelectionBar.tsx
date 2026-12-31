import { useEffect, useRef } from 'react'

import { useStore } from '@/app/store'
import { Button } from '@/components/ui'
import { MoveLine, MoveTrack } from '@/features/move/MoveStatus'
import { isTerminal } from '@/features/move/progress'
import { atLeast, count, hasPartialSize } from '@/lib/format'
import type { Profile, Tally } from '@/lib/types'

import type { Picking } from './usePicking'

import styles from './SelectionBar.module.css'

/**
 * What is selected, what it comes to, and the one button that acts on it.
 *
 * It stays at the foot of the page, so a selection made by scrolling never has
 * to be scrolled back to. With nothing selected it offers what Scuttle itself
 * would take; while things move it shows how far that has come.
 */
export function SelectionBar({
  picking,
  suggestion,
  onSuggested,
  through,
}: {
  picking: Picking
  suggestion: Tally
  onSuggested: () => void
  /** The profile a selection made here belongs to, if not the chosen one. */
  through?: Profile
}) {
  const { move, moving, cancelMove, quarantineMany } = useStore()
  const { items, bytes } = picking
  const act = useRef<HTMLButtonElement>(null)
  const stop = useRef<HTMLButtonElement>(null)

  // Focus follows the button that was pressed: to the one that takes its
  // place while things move, and back again when that is done.
  const wasMoving = useRef(moving)
  useEffect(() => {
    if (moving && !wasMoving.current) stop.current?.focus({ preventScroll: true })
    else if (!moving && wasMoving.current && document.activeElement === document.body) {
      act.current?.focus({ preventScroll: true })
    }
    wasMoving.current = moving
  }, [moving])

  if (moving) {
    const { snapshot } = move
    const winding = snapshot?.cancelling === true && !isTerminal(snapshot.phase)
    return (
      <div className={styles.bar} role="region" aria-label="Moving to quarantine">
        <div className={styles.progress}>
          <p>
            <MoveLine snapshot={snapshot} />
          </p>
          <MoveTrack snapshot={snapshot} />
        </div>
        <Button
          ref={stop}
          disabled={winding || snapshot === null || snapshot.phase === 'finalizing'}
          onClick={() => void cancelMove()}
        >
          {winding ? 'Stopping…' : 'Stop'}
        </Button>
      </div>
    )
  }

  if (items.length > 0) {
    return (
      <div className={styles.bar} role="region" aria-label="Selected">
        <div className={styles.text}>
          <p className={styles.figure} role="status">
            {count(items.length, 'item')} selected ·{' '}
            {atLeast(bytes, items.some(hasPartialSize))}
          </p>
          <p className={styles.hint}>Moves to quarantine. Nothing is deleted, and all of it can be restored.</p>
        </div>
        <Button kind="plain" onClick={picking.clear}>
          Clear
        </Button>
        <Button
          ref={act}
          kind="primary"
          data-review-selected
          onClick={() => void quarantineMany(items.map((item) => item.id), through)}
        >
          Review and move…
        </Button>
      </div>
    )
  }

  if (suggestion.count === 0) return null
  return (
    <div className={styles.bar} role="region" aria-label="Recommended">
      <div className={styles.text}>
        <p className={styles.figure}>
          {atLeast(suggestion.bytes, suggestion.at_least)} recommended in{' '}
          {count(suggestion.count, 'item')}
        </p>
        <p className={styles.hint}>Select items yourself, or review everything recommended at once.</p>
      </div>
      <Button ref={act} kind="primary" onClick={onSuggested}>
        Review recommended…
      </Button>
    </div>
  )
}
