import { useStore } from '@/app/store'
import { useModal } from '@/components/useModal'
import { allOf, bytes, count, shortPath } from '@/lib/format'

import { sum } from './Drawer'

import styles from './Removal.module.css'

/**
 * The only irreversible step in the application.
 *
 * It names everything that would go, says what comes back, and does nothing
 * until it is told to. What it removes is what it showed: anything that
 * reaches the drawer while this is open is not part of it. No jokes anywhere
 * near this.
 */
export function Removal() {
  const { removal, confirmRemoval, closeRemoval } = useStore()
  const sheet = useModal<HTMLElement>(removal ? 'removal' : null, closeRemoval)
  if (!removal) return null

  const { items, running, progress } = removal
  const size = sum(items)
  const own = items.filter((item) => item.keep !== false).length
  const done = progress ? progress.done / Math.max(1, progress.total) : 0

  return (
    <>
      <div className={styles.scrim} onClick={closeRemoval} />
      <section
        ref={sheet}
        className={styles.sheet}
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="removal-title"
        aria-describedby="removal-what"
      >
        <header className={styles.head}>
          <h2 id="removal-title" className={styles.title}>
            {items.length === 1
              ? `Remove ${items[0]!.display_name} for good?`
              : `Remove these ${items.length} things for good?`}
          </h2>
          <p id="removal-what" className={styles.summary}>
            This gives back {bytes(size)}. Nothing goes to the {trash()} and nothing can be put back
            afterwards.
          </p>
        </header>

        <ul className={styles.items}>
          {items.map((item) => (
            <li key={item.id} className={styles.item}>
              <span className={styles.name}>{item.display_name}</span>
              <span className={styles.size}>{bytes(item.size)}</span>
              <span className={styles.from} title={item.original_path}>
                {shortPath(item.original_path)}
              </span>
            </li>
          ))}
        </ul>

        {own > 0 && (
          <p className={styles.own}>
            {own === items.length
              ? own === 1
                ? 'This was kept because it may not be possible to get it again.'
                : 'These were kept because it may not be possible to get them again.'
              : `${count(own, 'of these', 'of these')} ${own === 1 ? 'was' : 'were'} kept because it may not be possible to get ${own === 1 ? 'it' : 'them'} again.`}
          </p>
        )}

        <footer className={styles.actions}>
          {running && (
            <div className={styles.progress} role="status">
              <span>
                {progress
                  ? `${progress.done} of ${progress.total} removed · ${bytes(progress.bytes)} given back`
                  : 'Removing…'}
              </span>
              <span className={styles.track} aria-hidden="true">
                <span style={{ transform: `scaleX(${done})` }} />
              </span>
            </div>
          )}
          <button data-autofocus className={styles.action} disabled={running} onClick={closeRemoval}>
            Cancel
          </button>
          <button
            className={`${styles.action} ${styles.danger}`}
            disabled={running}
            onClick={() => void confirmRemoval()}
          >
            {running ? 'Removing…' : `Remove ${items.length === 1 ? 'it' : allOf(items.length)} for good`}
          </button>
        </footer>
      </section>
    </>
  )
}

function trash(): string {
  return /Win/.test(navigator.userAgent) ? 'Recycle Bin' : 'Trash'
}
