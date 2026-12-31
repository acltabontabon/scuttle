import { useState } from 'react'

import { allOf } from '@/lib/format'
import { api } from '@/lib/ipc'
import type { IgnoredEntry } from '@/lib/types'

import styles from './Settings.module.css'

/**
 * What Scuttle has been told: things to keep, and things not to mention.
 *
 * None of this touches a file. Each is a note saying "do not bring this up
 * again", so taking one back only makes the thing eligible to appear in the
 * next rummage. Every decision can be seen and undone on its own.
 */
const KIND: Record<IgnoredEntry['kind'], string> = {
  path: 'never mentioned',
  app: 'app, never mentioned',
  category: 'kind, never looked for',
  kept: 'kept, until it changes',
}

export function Ignored({
  entries,
  failed = false,
  onChanged,
  say,
}: {
  entries: IgnoredEntry[] | null
  failed?: boolean
  onChanged: () => void
  say: (text: string, options?: { tone?: 'plain' | 'warn' }) => void
}) {
  const [open, setOpen] = useState(false)
  const [busy, setBusy] = useState<string | null>(null)
  const count = entries?.length ?? 0

  const stop = async (entry: IgnoredEntry) => {
    if (busy) return
    setBusy(entry.value)
    try {
      await api.stopIgnoring(entry.kind, entry.value)
      onChanged()
    } catch {
      say('That one would not budge.', { tone: 'warn' })
    } finally {
      setBusy(null)
    }
  }

  const clear = async () => {
    if (busy) return
    setBusy('all')
    try {
      await api.clearIgnores()
      onChanged()
      say('Scuttle has a clean slate again.')
    } catch {
      say('Could not take those back. Try again.', { tone: 'warn' })
    } finally {
      setBusy(null)
    }
  }

  return (
    <section className={styles.group}>
      <h3 className={styles.groupTitle}>Kept and ignored</h3>

      {failed ? (
        <p className={styles.trouble} role="alert">
          Could not load what you kept and ignored.{' '}
          <button className={styles.link} onClick={onChanged}>Try again</button>
        </p>
      ) : count === 0 ? (
        <p className={styles.rowHint}>
          {entries === null
            ? 'Looking…'
            : 'Nothing yet. Anything you keep, or tell Scuttle to ignore, is listed here so you can change your mind.'}
        </p>
      ) : (
        <>
          <div className={styles.row}>
            <div className={styles.rowText}>
              <div className={styles.rowLabel}>
                {count} {count === 1 ? 'thing' : 'things'} Scuttle will not mention
              </div>
              <p className={styles.rowHint}>
                Take one back and it may turn up in the next rummage again. No files are
                affected either way.
              </p>
            </div>
            <button
              className={styles.link}
              onClick={() => setOpen((on) => !on)}
              aria-expanded={open}
            >
              {open ? 'Hide' : 'Show'}
            </button>
          </div>

          {open && (
            <>
              <ul className={styles.ignoreList}>
                {entries!.map((entry) => (
                  <li key={`${entry.kind}:${entry.value}`} className={styles.ignoreItem}>
                    <span className={styles.ignoreLabel} title={entry.label}>
                      {entry.label}
                    </span>
                    <span className={styles.ignoreKind}>{KIND[entry.kind]}</span>
                    <button
                      className={styles.link}
                      disabled={busy !== null}
                      onClick={() => void stop(entry)}
                      aria-label={`Take back ${entry.label}`}
                    >
                      {busy === entry.value ? 'One moment…' : 'Take it back'}
                    </button>
                  </li>
                ))}
              </ul>

              {count > 1 && (
                <div className={styles.row}>
                  <div className={styles.rowText} />
                  <button
                    className={`${styles.link} ${styles.danger}`}
                    disabled={busy !== null}
                    onClick={() => void clear()}
                  >
                    Take back {allOf(count)}
                  </button>
                </div>
              )}
            </>
          )}
        </>
      )}
    </section>
  )
}
