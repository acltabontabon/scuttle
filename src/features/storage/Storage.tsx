import { useCallback, useEffect, useState } from 'react'

import { useStore } from '@/app/store'
import { Button, Page, PageBody, Track, Unavailable } from '@/components/ui'
import { bytes } from '@/lib/format'

import styles from './Storage.module.css'

/**
 * What the drive with the home folder is full of. The arithmetic and every
 * reservation in it are the core's.
 */
export function Storage() {
  const { space, refreshSpace, go, setProfile } = useStore()
  const [failed, setFailed] = useState(false)
  const [measuring, setMeasuring] = useState(false)

  const measure = useCallback(() => {
    setMeasuring(true)
    setFailed(false)
    void refreshSpace().then((ok) => {
      setFailed(!ok)
      setMeasuring(false)
    })
  }, [refreshSpace])

  // Measuring walks the disk, so opening the page only does it when there is
  // nothing to show. The figures are dropped whenever something changes them.
  useEffect(() => {
    if (space !== null) return
    let live = true
    void refreshSpace().then((ok) => {
      if (live) setFailed(!ok)
    })
    return () => {
      live = false
    }
  }, [space, refreshSpace])

  if (!space) {
    return (
      <Page title="Storage">
        {failed ? (
          <Unavailable what="this drive" onRetry={measure} />
        ) : (
          <div className={styles.content} role="status">
            <div>
              <p className={styles.headline}>Measuring folders</p>
              <p className={styles.aside}>Large ones take a moment.</p>
            </div>
            <Track fraction={null} label="Measuring folders" />
          </div>
        )}
      </Page>
    )
  }

  const measured = space.areas.reduce((total, area) => total + area.bytes, 0)
  // Shown, not hidden: a list that adds up to less than the disk without
  // saying so would be wrong.
  const rest = Math.max(0, space.volume_used - measured)
  const largest = Math.max(1, rest, ...space.areas.map((area) => area.bytes))
  const most = Math.max(1, ...space.worth_checking.map((tally) => tally.bytes))
  const [headline, ...more] = space.summary.split('\n\n')

  return (
    <Page
      title="Storage"
      aside={`${bytes(space.volume_free)} available of ${bytes(space.volume_total)}`}
      actions={
        <Button disabled={measuring} onClick={measure}>
          {measuring ? 'Measuring…' : 'Measure again'}
        </Button>
      }
    >
      <PageBody>
        <div className={styles.content}>
          <div>
            <p className={styles.headline}>{headline}</p>
            {more.length > 0 && <p className={styles.aside}>{more.join(' ')}</p>}
          </div>

          <section className={styles.section}>
            <h2>Folders</h2>
            <ul className={styles.rows}>
              {space.areas.map((area) => (
                <li key={area.label} className={styles.row}>
                  <span className={styles.name}>{area.label}</span>
                  <Gauge share={area.bytes / largest} />
                  <span className={styles.value}>
                    {area.complete ? '' : '≥ '}
                    {bytes(area.bytes)}
                  </span>
                </li>
              ))}
              {rest > 0 && (
                <li className={styles.row}>
                  <span className={styles.name}>
                    Everything else <small>not looked through</small>
                  </span>
                  <Gauge share={rest / largest} />
                  <span className={styles.value}>{bytes(rest)}</span>
                </li>
              )}
            </ul>
          </section>

          <section className={styles.section}>
            <h2>Worth checking</h2>
            {space.worth_checking.length === 0 ? (
              <p>
                {space.has_findings
                  ? 'Nothing is left from the last scan.'
                  : 'Scan to see what could go.'}
              </p>
            ) : (
              <ul className={styles.rows}>
                {space.worth_checking.map((tally) => (
                  <li key={tally.category}>
                    <button
                      type="button"
                      className={styles.row}
                      onClick={() => {
                        setProfile('deep_review')
                        go({ name: 'cleanup', category: tally.category })
                      }}
                    >
                      <span className={styles.name}>{tally.label}</span>
                      <Gauge share={tally.bytes / most} worth />
                      <span className={styles.value}>{bytes(tally.bytes)}</span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>

          {space.areas.some((area) => !area.complete) && (
            <p className={styles.foot}>
              ≥ marks a folder that was too large to measure completely, could not be read in full,
              or contains places Scuttle does not open. It holds at least that much.
            </p>
          )}
        </div>
      </PageBody>
    </Page>
  )
}

function Gauge({ share, worth = false }: { share: number; worth?: boolean }) {
  return (
    <span className={styles.gauge} data-worth={worth || undefined} aria-hidden="true">
      <span style={{ width: `${share * 100}%` }} />
    </span>
  )
}
