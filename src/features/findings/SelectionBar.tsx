import { useEffect, useRef } from 'react'

import { useStore } from '@/app/store'
import { MoveControls, MoveLine, MoveTrack } from '@/features/move/MoveStatus'
import { bytesParts, count, hasPartialSize } from '@/lib/format'
import type { Candidate } from '@/lib/types'

import { bytesOf, type Index } from './browse'

import styles from './SelectionBar.module.css'

/**
 * What is ticked, what it comes to, and the one button that acts on it.
 *
 * It stays at the foot of the window so that a selection made by scrolling
 * never has to be scrolled back to. While things move it shows how far that
 * has come, in the same place.
 */
export function SelectionBar({
  items,
  index,
  onClear,
  onMove,
}: {
  items: readonly Candidate[]
  index: Index
  onClear: () => void
  onMove: () => void
}) {
  const { move, moving, cancelMove } = useStore()
  const controls = useRef<HTMLDivElement>(null)
  const act = useRef<HTMLButtonElement>(null)
  const size = bytesParts(bytesOf(items, index))

  // Focus follows the button that was pressed: to the progress when it takes
  // the button's place, and back again when that is done.
  const wasMoving = useRef(moving)
  useEffect(() => {
    if (moving && !wasMoving.current) controls.current?.focus({ preventScroll: true })
    else if (!moving && wasMoving.current) act.current?.focus({ preventScroll: true })
    wasMoving.current = moving
  }, [moving])

  return (
    <div className={styles.bar} role="region" aria-label={moving ? 'Moving' : 'Selected'}>
      {moving ? (
        <>
          <div className={styles.progress}>
            <p className={styles.line}>
              <MoveLine snapshot={move.snapshot} />
            </p>
            <MoveTrack snapshot={move.snapshot} pending={move.pending} />
          </div>
          <MoveControls
            snapshot={move.snapshot}
            pending={move.pending}
            onCancel={() => void cancelMove()}
            controlRef={controls}
          />
        </>
      ) : (
        <>
          <p className={styles.figure}>
            {items.some(hasPartialSize) && <span className={styles.unit}>at least </span>}
            {size.value}
            <span className={styles.unit}>{size.unit}</span>
          </p>
          <p className={styles.line}>
            {count(items.length, 'thing')} selected
            <span className={styles.hint}>
              Moves to the Drawer first. Nothing is deleted until you say so there.
            </span>
          </p>
          <button className={styles.clear} onClick={onClear}>
            Clear
          </button>
          <button ref={act} className={styles.act} onClick={onMove}>
            Put in the Drawer…
          </button>
        </>
      )}
    </div>
  )
}
