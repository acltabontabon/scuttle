import { useEffect, useMemo, useState } from 'react'

import { useStore } from '@/app/store'
import table from '@/components/table.module.css'
import { Button, Empty, Notice, Page, PageBody, Unavailable, Waiting } from '@/components/ui'
import { useRows } from '@/components/useRows'
import { bytes, count } from '@/lib/format'
import type { Session } from '@/lib/types'
import { CATEGORY } from '@/visuals/categories'
import { Icon } from '@/visuals/Icon'

import { about, byDay, fate, freed, headline, moved, origin, spoken } from './sessions'

import styles from './History.module.css'

/** What was moved, restored and removed, and how to take a cleanup back. */
export function History() {
  const { sessions, refreshSessions, go } = useStore()
  const [failed, setFailed] = useState(false)
  const [open, setOpen] = useState<string | null>(null)
  const walk = useRows()
  const days = useMemo(() => byDay(sessions ?? []), [sessions])

  useEffect(() => {
    void refreshSessions().then((ok) => setFailed(!ok))
  }, [refreshSessions])

  return (
    <Page title="History" aside="Kept on this computer only">
      {!sessions ? (
        failed ? (
          <Unavailable
            what="the history"
            onRetry={() => {
              setFailed(false)
              void refreshSessions().then((ok) => setFailed(!ok))
            }}
          />
        ) : (
          <Waiting what="Loading history…" />
        )
      ) : sessions.length === 0 ? (
        <Empty
          icon="history"
          title="No cleanups yet"
          actions={<Button onClick={() => go({ name: 'overview' })}>Go to overview</Button>}
        >
          Every cleanup, restore and removal is written down here, with what it was about.
        </Empty>
      ) : (
        <PageBody>
          <div role="group" aria-label="History" onKeyDown={walk}>
            <div className={`${table.head} ${styles.cols}`}>
              <span>Cleanup</span>
              <span className={styles.optional}>Through</span>
              <span className={styles.end}>Moved</span>
              <span className={styles.end}>Freed</span>
              <span className={styles.end}>Time</span>
            </div>
            {days.map(({ day, sessions: list }) => (
              <section key={day} aria-label={day}>
                <h2 className={styles.day}>{day}</h2>
                {list.map((session) => (
                  <Row
                    key={session.id}
                    session={session}
                    open={open === session.id}
                    onToggle={() => setOpen(open === session.id ? null : session.id)}
                  />
                ))}
              </section>
            ))}
            <p className={table.end}>
              Moving to quarantine frees nothing. Space comes back when something is removed
              permanently.
            </p>
          </div>
        </PageBody>
      )}
    </Page>
  )
}

function Row({
  session,
  open,
  onToggle,
}: {
  session: Session
  open: boolean
  onToggle: () => void
}) {
  const figure = (value: number | null) => (
    <span className={table.number} data-none={value === null || undefined}>
      {value === null ? '–' : bytes(value)}
    </span>
  )
  const what = about(session)
  return (
    <>
      <div className={`${table.row} ${styles.cols}`} data-row data-open={open || undefined}>
        <span className={table.lead}>
          <button
            type="button"
            className={table.twist}
            data-twist
            aria-expanded={open}
            aria-label={`${open ? 'Close' : 'Open'}: ${headline(session)}`}
            tabIndex={-1}
            onClick={onToggle}
          >
            <Icon name="chevron" size={12} />
          </button>
          <button
            type="button"
            className={table.main}
            data-main
            aria-expanded={open}
            aria-label={spoken(session)}
            onClick={onToggle}
          >
            <span className={table.name}>{headline(session)}</span>
            {what && <span className={table.sub}>{what}</span>}
          </button>
        </span>
        <span className={`${table.cell} ${styles.optional}`}>{origin(session)}</span>
        {figure(moved(session))}
        {figure(freed(session))}
        <span className={table.number}>
          {new Date(session.started_unix * 1000).toLocaleTimeString(undefined, {
            hour: '2-digit',
            minute: '2-digit',
          })}
        </span>
      </div>
      {open && <Whole session={session} />}
    </>
  )
}

function Whole({ session }: { session: Session }) {
  const { restoreSession, go, moving } = useStore()
  const [busy, setBusy] = useState(false)
  const { problems, projects, categories, entries } = session
  return (
    <div className={styles.open}>
      <dl className={styles.facts}>
        <dt>When</dt>
        <dd>
          {new Date(session.started_unix * 1000).toLocaleString()}
          {session.finished_unix - session.started_unix > 1 &&
            `, took ${count(session.finished_unix - session.started_unix, 'second')}`}
        </dd>
        <dt>Asked for by</dt>
        <dd>
          {
            {
              app: 'You, in the app',
              cli: 'You, at the command line',
              automatic: 'Scuttle: its time in quarantine had run out',
            }[session.source]
          }
        </dd>
        {projects.length > 0 && (
          <>
            <dt>{projects.length === 1 ? 'Project' : 'Projects'}</dt>
            <dd>{projects.join(', ')}</dd>
          </>
        )}
        {categories.length > 0 && (
          <>
            <dt>{categories.length === 1 ? 'Category' : 'Categories'}</dt>
            <dd>{categories.map((category) => CATEGORY[category].title).join(', ')}</dd>
          </>
        )}
      </dl>

      {problems.length > 0 && (
        <Notice tone="warn">
          {problems.map((problem, n) => (
            <p key={n}>
              {problem.name}: {problem.message}
            </p>
          ))}
        </Notice>
      )}

      {entries.length > 0 && (
        <ul className={`${styles.entries} selectable`} tabIndex={0} aria-label="Items">
          {entries.map((entry) => (
            <li key={entry.id}>
              <span title={entry.display_name}>{entry.display_name}</span>
              <span>{fate(entry)}</span>
              <span>{bytes(entry.size)}</span>
            </li>
          ))}
        </ul>
      )}

      <div className={styles.actions}>
        {session.restorable > 0 && (
          <>
            <Button
              icon="restore"
              disabled={busy || moving}
              onClick={() => {
                setBusy(true)
                void restoreSession(session.id).finally(() => setBusy(false))
              }}
            >
              {busy
                ? 'Restoring…'
                : session.restorable === session.items
                  ? 'Restore all of it'
                  : `Restore the ${session.restorable} still in quarantine`}
            </Button>
            <Button kind="plain" onClick={() => go({ name: 'quarantine' })}>
              Choose in quarantine
            </Button>
          </>
        )}
        {session.items > entries.length && entries.length > 0 && (
          <p>The first {entries.length} of {count(session.items, 'item')} are listed.</p>
        )}
      </div>
    </div>
  )
}
