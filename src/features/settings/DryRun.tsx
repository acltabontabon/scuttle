import { useState } from 'react'

import { api } from '@/lib/ipc'
import { isScuttleError, type DryRunReport, type DryRunRow } from '@/lib/types'

import styles from './DryRun.module.css'

/**
 * Classify everything, change nothing.
 *
 * It looks where a rummage would and sorts what it finds the same way. Like
 * dependency cache preview, this shows full filesystem paths because you
 * explicitly asked what the detectors would do on *this* machine. It is the
 * tool for answering "why did it say that" without having to trust a
 * screenshot.
 */
export function DryRun() {
  const [report, setReport] = useState<DryRunReport | null>(null)
  const [running, setRunning] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const run = async () => {
    setRunning(true)
    setError(null)
    try {
      setReport(await api.dryRun())
    } catch (caught) {
      setError(isScuttleError(caught) ? caught.message : String(caught))
    } finally {
      setRunning(false)
    }
  }

  return (
    <div className={styles.panel}>
      <div className={styles.controls}>
        <button className={styles.run} onClick={() => void run()} disabled={running}>
          {running ? 'Rummaging…' : 'Run a dry run'}
        </button>
        <span className={styles.status}>
          Nothing is modified. Full paths are shown.
        </span>
      </div>

      {error && <p className={`${styles.notes} ${styles.reasonAgainst}`}>{error}</p>}

      {report && (
        <div className={styles.report}>
          <Group title="Recommended" rows={report.recommended} />
          <Group title="Review" rows={report.review} />
          <Group title="Protected" rows={report.protected} />

          {report.dependency_caches && <section className={styles.group}>
            <h4 className={styles.groupTitle}>Dependency cache preview</h4>
            <p>{report.dependency_caches.complete ? '' : 'Partial inventory · '}{report.dependency_caches.kept} kept · {report.dependency_caches.insufficient_evidence} with insufficient evidence. Nothing is moved.</p>
            {report.dependency_caches.notes.map((note) => <p key={note}>{note}</p>)}
            {report.dependency_caches.entries.slice(0, 40).map((entry) => <div key={entry.id} className={styles.row}>
              <p>{entry.kind} · {entry.artifact}{entry.version && ` @ ${entry.version}`} · {entry.decision === 'kept' ? 'Kept' : 'Insufficient evidence'}</p>
              <p className={styles.rowPath}>{entry.path}</p>
              {entry.explanations.map((explanation) => <p key={explanation}>{explanation}</p>)}
            </div>)}
            {report.dependency_caches.entries.length > 40 && <p>Showing 40 entries. Use Dependency caches in Settings to browse all reported entries.</p>}
          </section>}
          <div className={styles.notes}>
            {report.notes.map((note) => (
              <div key={note}>{note}</div>
            ))}
            <div>
              {report.files_seen.toLocaleString()} files in {report.duration_ms} ms ·
              detectors: {report.detectors_run.join(', ')}
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

function Group({ title, rows }: { title: string; rows: DryRunRow[] }) {
  return (
    <section className={styles.group}>
      <h4 className={styles.groupTitle}>
        {title}: {rows.length}
      </h4>
      {rows.slice(0, 40).map((row) => (
        <div key={`${row.path} ${row.display_name}`} className={styles.row}>
          <div className={styles.rowHead}>
            <span>{row.display_name}</span>
            <span>({row.size_human})</span>
            <span>[{row.category}]</span>
            <span>
              {row.confidence} / {row.risk} · {row.detector}
            </span>
          </div>
          <div className={styles.rowPath}>{row.path}</div>
          {row.evidence.map((reason) => (
            <div key={reason} className={styles.reason}>
              ✓ {reason}
            </div>
          ))}
          {row.negative_evidence.map((reason) => (
            <div key={reason} className={styles.reasonAgainst}>
              ✗ {reason}
            </div>
          ))}
          {row.cost && <div className={styles.rowPath}>→ {row.cost}</div>}
        </div>
      ))}
      {rows.length > 40 && <div className={styles.rowPath}>… and {rows.length - 40} more</div>}
    </section>
  )
}
