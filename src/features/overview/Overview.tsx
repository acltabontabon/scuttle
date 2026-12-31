import { useEffect } from 'react'

import { useScan, useStore } from '@/app/store'
import { Button, Link, Notice, Page, PageBody, Waiting } from '@/components/ui'
import { ScanNotice } from '@/features/cleanup/ScanNotice'
import { potential } from '@/features/cleanup/levels'
import { freed, headline } from '@/features/history/sessions'
import { CANCELLED_CAVEAT, GLANCE_CAVEAT } from '@/features/background/phrasing'
import { outcomeLine, standingLine } from '@/features/scan/phrasing'
import { ScanProgress } from '@/features/scan/ScanProgress'
import { atLeast, bytes, bytesParts, count, duration, moment } from '@/lib/format'
import type { Findings, Tally } from '@/lib/types'
import { CATEGORY } from '@/visuals/categories'
import { Icon } from '@/visuals/Icon'

import { DriveBar } from './DriveBar'

import styles from './Overview.module.css'

/** Where things stand, and the one thing to do about it. */
export function Overview() {
  const { findings, scanning, startScan, moving } = useStore()
  const scanned = findings?.has_rummaged === true

  return (
    <Page
      title="Overview"
      aside={
        scanned && findings.finished_unix !== null
          ? `Last scan ${moment(findings.finished_unix)}`
          : undefined
      }
      actions={
        scanned && (
          <Button icon="scan" disabled={scanning || moving} onClick={() => void startScan()}>
            {scanning ? 'Scanning…' : 'Scan again'}
          </Button>
        )
      }
    >
      <PageBody>
        {!findings ? (
          <Waiting what="Loading…" />
        ) : (
          <div className={styles.content}>
            <Outcome />
            {!scanned && !scanning && <First />}
            <ScanProgress />
            <Drives />
            {scanned && <Results findings={findings} />}
            <Recent />
          </div>
        )}
      </PageBody>
    </Page>
  )
}

/** How the scan somebody has just watched ended, if that is worth a word. */
function Outcome() {
  const scan = useScan()
  const { startScan } = useStore()
  if (scan.status === 'failed') {
    return (
      <Notice tone="warn" role="alert">
        The scan did not finish: {scan.error}{' '}
        <Link onClick={() => void startScan()}>Try again</Link>
      </Notice>
    )
  }
  if (scan.status !== 'done' && scan.status !== 'cancelled') return null
  return (
    <p className="visually-hidden" role="status">
      {outcomeLine(scan.summary, scan.status === 'cancelled')}
    </p>
  )
}

function First() {
  const { startScan } = useStore()
  return (
    <section className={styles.first}>
      <h2>See what is taking up space</h2>
      <p>
        Scuttle looks for stale builds, abandoned caches, leftovers of removed applications and other
        files that are probably no longer needed. It explains each one, and nothing moves until you
        have reviewed it.
      </p>
      <div>
        <Button kind="primary" icon="scan" onClick={() => void startScan()}>
          Scan
        </Button>
        <small>Reads only. Everything stays on this computer.</small>
      </div>
    </section>
  )
}

function Drives() {
  const { drives, go } = useStore()
  if (!drives || drives.length === 0) return null
  const any = drives.some(({ totals }) => potential(totals) > 0)
  return (
    <section className={styles.section} aria-label="Storage">
      <header>
        <h2>Storage</h2>
        <Link tone="quiet" onClick={() => go({ name: 'storage' })}>
          Explore storage
        </Link>
      </header>
      <ul className={styles.drives}>
        {drives.map((drive) => (
          <DriveBar key={drive.id} drive={drive} />
        ))}
      </ul>
      <ul className={styles.keys} style={{ marginTop: 10 }}>
        <Key part="used">Used</Key>
        {any && <Key part="review">To review</Key>}
        {any && <Key part="recommended">Recommended</Key>}
        <Key part="free">Available</Key>
      </ul>
    </section>
  )
}

function Key({ part, children }: { part: string; children: string }) {
  return (
    <li>
      <i className={styles.key} data-part={part} aria-hidden="true" />
      {children}
    </li>
  )
}

function Results({ findings }: { findings: Findings }) {
  const { go, setProfile, scanning } = useStore()
  const { totals, categories, hiccups, incomplete } = findings
  const { recommended, review, noticed } = totals
  const all = potential(totals)
  const floor = recommended.at_least || review.at_least
  const { value, unit } = bytesParts(all)
  const rows = categories.filter((each) => potential(each.totals) > 0)
  const open = (category?: (typeof rows)[number]['category']) => {
    // A row counts everything of its kind, so what opens has to list it all.
    setProfile(category || recommended.count === 0 ? 'deep_review' : 'recommended')
    go(category ? { name: 'cleanup', category } : { name: 'cleanup' })
  }

  return (
    <section className={styles.section} aria-label="Last scan">
      <div className={styles.result}>
        <div>
          <p className={styles.total}>
            {value} {unit}
            <small>{floor ? 'or more could be freed' : 'could be freed'}</small>
          </p>
          <p className={styles.standing}>{standingLine(totals)}</p>
        </div>
        {recommended.count + review.count > 0 && (
          <div className={styles.actions}>
            <Button kind="primary" disabled={scanning} onClick={() => open()}>
              {recommended.count > 0 ? 'Review recommendations' : 'Review findings'}
            </Button>
          </div>
        )}
      </div>

      <div className={styles.notices}>
        {findings.cancelled && <Notice tone="warn">{CANCELLED_CAVEAT}</Notice>}
        {findings.kind === 'glance' && !findings.cancelled && <Notice>{GLANCE_CAVEAT}</Notice>}
        <ScanNotice hiccups={hiccups} incomplete={incomplete} />
      </div>

      {rows.length > 0 && (
        <>
          <div className={styles.rowHead}>
            <span />
            <span>Category</span>
            <span className={styles.figure}>Recommended</span>
            <span className={styles.figure}>To review</span>
            <span />
          </div>
          <ul className={styles.rows}>
            {rows.map(({ category, title, totals: each }) => (
              <li key={category}>
                <button type="button" className={styles.row} onClick={() => open(category)}>
                  <Icon name={CATEGORY[category].icon} />
                  <span className={styles.what}>
                    {title}
                    <small>{CATEGORY[category].what}</small>
                  </span>
                  <Figure of={each.recommended} strong />
                  <Figure of={each.review} />
                  <Icon name="chevron" size={12} />
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      <p className={styles.noted}>
        {[
          `${count(findings.files_seen, 'file')} inspected`,
          findings.projects.length > 0 && count(findings.projects.length, 'project'),
          findings.duration_ms > 0 && `took ${duration(findings.duration_ms)}`,
        ]
          .filter(Boolean)
          .join(' · ')}
        {noticed.count > 0 && (
          <>
            {'. '}
            {count(noticed.count, 'more item is', 'more items are')} listed for being large or
            unfamiliar, {atLeast(noticed.bytes, noticed.at_least)}, and not counted here.
          </>
        )}
      </p>
    </section>
  )
}

function Figure({ of, strong = false }: { of: Tally; strong?: boolean }) {
  return (
    <span
      className={styles.figure}
      data-none={of.count === 0 || undefined}
      data-strong={(strong && of.count > 0) || undefined}
    >
      {of.count === 0 ? '–' : `${of.at_least ? '≥ ' : ''}${bytes(of.bytes)}`}
    </span>
  )
}

function Recent() {
  const { sessions, refreshSessions, go } = useStore()
  useEffect(() => {
    if (sessions === null) void refreshSessions()
  }, [sessions, refreshSessions])
  if (!sessions || sessions.length === 0) return null
  return (
    <section className={styles.section} aria-label="Recent cleanups">
      <header>
        <h2>Recent cleanups</h2>
        <Link tone="quiet" onClick={() => go({ name: 'history' })}>
          All history
        </Link>
      </header>
      <ul className={styles.recent}>
        {sessions.slice(0, 3).map((session) => {
          const back = freed(session)
          return (
            <li key={session.id}>
              <span>{headline(session)}</span>
              <span>{back !== null ? `${bytes(back)} freed` : bytes(session.bytes)}</span>
              <span>{moment(session.started_unix)}</span>
            </li>
          )
        })}
      </ul>
    </section>
  )
}
