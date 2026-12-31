import { useState } from 'react'

import { Button, Notice, Prose } from '@/components/ui'
import { duration } from '@/lib/format'
import { api } from '@/lib/ipc'
import { isScuttleError, type DryRunReport, type DryRunRow } from '@/lib/types'

import styles from './Settings.module.css'

/** As many of each as anybody reads. */
const MOST = 40

/**
 * Classify everything, change nothing. It answers "why did it say that" with
 * the exact paths and every reason for and against.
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
  const caches = report?.dependency_caches

  return (
    <>
      <div className={styles.actions}>
        <Button disabled={running} onClick={() => void run()}>
          {running ? 'Running…' : 'Start dry run'}
        </Button>
        <p>Nothing is changed. Full paths are shown.</p>
      </div>
      {error && (
        <div className={styles.notice}>
          <Notice tone="warn" role="alert">
            {error}
          </Notice>
        </div>
      )}
      {report && (
        <div className={styles.report} tabIndex={0} role="region" aria-label="Dry run">
          <p>
            {report.files_seen.toLocaleString('en-US')} files in {duration(report.duration_ms)}
          </p>
          {report.notes.map((note) => (
            <p key={note}>{note}</p>
          ))}
          <Rows title="Recommended" rows={report.recommended} />
          <Rows title="Review" rows={report.review} />
          <Rows title="Protected" rows={report.protected} />
          {caches && (
            <>
              <h3>Dependency caches</h3>
              <p>
                {caches.complete ? '' : 'Partial inventory. '}
                {caches.kept} kept, {caches.insufficient_evidence} with insufficient evidence. The
                Developer section lists every entry.
              </p>
              {caches.notes.map((note) => (
                <p key={note}>{note}</p>
              ))}
            </>
          )}
          <h3>Detectors</h3>
          <p>{report.detectors_run.join(', ')}</p>
        </div>
      )}
    </>
  )
}

function Rows({ title, rows }: { title: string; rows: DryRunRow[] }) {
  return (
    <>
      <h3>
        {title}: {rows.length.toLocaleString('en-US')}
      </h3>
      {rows.slice(0, MOST).map((row) => (
        <div key={`${row.path} ${row.display_name}`} className={styles.entry}>
          <p>
            <strong>{row.display_name}</strong>, {row.size_human}
          </p>
          <p className={styles.exact}>{row.path}</p>
          <p className={styles.exact}>
            {row.category}, confidence {row.confidence}, risk {row.risk}, {row.detector}
          </p>
          {row.evidence.map((reason) => (
            <p key={reason} className={styles.for}>
              <Prose>{reason}</Prose>
            </p>
          ))}
          {row.negative_evidence.map((reason) => (
            <p key={reason} className={styles.against}>
              <Prose>{reason}</Prose>
            </p>
          ))}
          {row.cost && (
            <p>
              <Prose>{row.cost}</Prose>
            </p>
          )}
        </div>
      ))}
      {rows.length > MOST && <p>And {rows.length - MOST} more.</p>}
    </>
  )
}
