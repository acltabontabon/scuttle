import { useEffect, useState } from 'react'

import { bytes, whenish } from '@/lib/format'
import { api } from '@/lib/ipc'
import type { HistoryEntry, QuarantineView } from '@/lib/types'

import styles from './Drawer.module.css'

/** What came, went back and was removed: for the day somebody wonders. */
export function History({ drawer }: { drawer: QuarantineView }) {
  const [entries, setEntries] = useState<HistoryEntry[]>([])

  useEffect(() => {
    let current = true
    void api.history().then(
      (all) => {
        if (current) setEntries(all)
      },
      // Nothing hangs on it. What is in the Drawer is shown either way.
      () => {},
    )
    return () => {
      current = false
    }
  }, [drawer])

  if (entries.length === 0) return null
  return (
    <details className={styles.history}>
      <summary>History</summary>
      <ul>
        {entries.map((entry) => (
          <li key={entry.id}>
            <span>{happened(entry)}</span>
            <span className={styles.historyName} title={entry.display_name}>
              {entry.display_name}
            </span>
            <span>{bytes(entry.size)}</span>
            <span title={new Date(entry.at_unix * 1000).toLocaleString()}>
              {whenish(entry.at_unix)}
            </span>
          </li>
        ))}
      </ul>
    </details>
  )
}

function happened({ action, outcome }: HistoryEntry): string {
  if (action === 'restore') return 'Put back'
  if (action !== 'remove') return 'Moved here'
  if (outcome === 'expired') return 'Expired'
  return outcome === 'partly removed' ? 'Partly removed' : 'Removed for good'
}
