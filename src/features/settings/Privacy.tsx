import { useCallback, useEffect, useState } from 'react'

import { useStore } from '@/app/store'
import { Button, Link, Notice } from '@/components/ui'
import { count, shortPath } from '@/lib/format'
import { api } from '@/lib/ipc'
import { isScuttleError, type IgnoredEntry } from '@/lib/types'

import { Group, Row, type SectionProps } from './parts'

import styles from './Settings.module.css'

const KIND: Record<IgnoredEntry['kind'], string> = {
  path: 'Excluded',
  app: 'Application, excluded',
  category: 'Category, excluded',
  kept: 'Kept until it changes',
}

const said = (error: unknown, otherwise: string) =>
  isScuttleError(error) ? error.message : otherwise

export function Privacy({ settings, say }: SectionProps) {
  const { refreshFindings, refreshDrives, refreshSessions, scanning, moving, findings, sessions } =
    useStore()
  const [folder, setFolder] = useState<string | null>(null)
  /** What would be forgotten, while somebody is asked whether to. */
  const [asked, setAsked] = useState<'scans' | 'history' | null>(null)

  useEffect(() => {
    void api
      .about()
      .then((about) => setFolder(about.quarantine_root))
      .catch(() => undefined)
  }, [])

  const forget = async (what: 'scans' | 'history') => {
    setAsked(null)
    try {
      if (what === 'scans') {
        await api.clearScans()
        await Promise.all([refreshFindings(), refreshDrives()])
        say('Scan results are cleared.')
      } else {
        await api.clearHistory()
        await refreshSessions()
        say('History is cleared.')
      }
    } catch (error) {
      say(said(error, 'That could not be cleared.'), { tone: 'warn' })
    }
  }

  const clear = (what: 'scans' | 'history', none: boolean) =>
    asked === what ? (
      <span className={styles.actions} style={{ marginTop: 0 }}>
        <Button kind="plain" onClick={() => setAsked(null)}>
          Cancel
        </Button>
        <Button kind="danger" autoFocus onClick={() => void forget(what)}>
          Clear
        </Button>
      </span>
    ) : (
      <Button disabled={none || scanning || moving} onClick={() => setAsked(what)}>
        Clear…
      </Button>
    )

  return (
    <>
      <Group
        title="Local data"
        about={`Everything Scuttle knows is on this computer. There is no account and no telemetry. The only request it makes is asking GitHub whether a newer version exists${
          settings.auto_check_updates ? '' : ', and that is turned off'
        }.`}
      >
        <div className={styles.rows}>
          <Row
            label="Quarantine folder"
            hint={
              folder ? (
                <span title={folder}>
                  {shortPath(folder)}. Other drives have a folder of their own.
                </span>
              ) : (
                'Each drive has a folder of its own.'
              )
            }
          >
            <Button
              onClick={() =>
                void api
                  .revealQuarantineRoot()
                  .catch(() => say('Could not open the quarantine folder.', { tone: 'warn' }))
              }
            >
              Open
            </Button>
          </Row>
          <Row
            label="Scan results"
            hint="The files and projects the last scans listed. Quarantine, history, settings and exclusions stay."
          >
            {clear('scans', findings?.has_rummaged !== true)}
          </Row>
          <Row
            label="History"
            hint="What was moved, restored and removed. Everything in quarantine can still be restored."
          >
            {clear('history', sessions?.length === 0)}
          </Row>
        </div>
      </Group>
      <Exclusions say={say} />
    </>
  )
}

/** Everything Scuttle was told to keep or not to list, each to be taken back. */
function Exclusions({ say }: Pick<SectionProps, 'say'>) {
  const { refreshFindings } = useStore()
  const [entries, setEntries] = useState<IgnoredEntry[] | null>(null)
  const [failed, setFailed] = useState(false)
  const [busy, setBusy] = useState(false)
  const load = useCallback(
    () =>
      api.ignored().then(
        (next) => {
          setEntries(next)
          setFailed(false)
        },
        () => setFailed(true),
      ),
    [],
  )
  useEffect(() => void load(), [load])

  const act = async (doing: () => Promise<void>, done?: string) => {
    if (busy) return
    setBusy(true)
    try {
      await doing()
      await Promise.all([load(), refreshFindings()])
      if (done) say(done)
    } catch (error) {
      say(said(error, 'That could not be taken back.'), { tone: 'warn' })
    } finally {
      setBusy(false)
    }
  }

  return (
    <Group
      title="Kept and excluded"
      about="What you kept or excluded, so that you can change your mind. Taking something back does not touch the file; it can be listed by the next scan again."
    >
      {failed ? (
        <div className={styles.notice}>
          <Notice tone="warn" role="alert">
            Could not load these. <Link onClick={() => void load()}>Try again</Link>
          </Notice>
        </div>
      ) : entries && entries.length === 0 ? (
        <div className={styles.actions}>
          <p>Nothing is kept or excluded.</p>
        </div>
      ) : (
        <>
          <ul className={styles.rows}>
            {(entries ?? []).map((entry) => (
              <li key={`${entry.kind}:${entry.value}`} className={styles.folder}>
                <span title={entry.value}>{entry.label}</span>
                <span className={styles.kind}>{KIND[entry.kind]}</span>
                <Button
                  kind="plain"
                  disabled={busy}
                  aria-label={`Take back ${entry.label}`}
                  onClick={() => void act(() => api.stopIgnoring(entry.kind, entry.value))}
                >
                  Take back
                </Button>
              </li>
            ))}
          </ul>
          {entries && entries.length > 1 && (
            <div className={styles.actions}>
              <Button
                disabled={busy}
                onClick={() =>
                  void act(
                    () => api.clearIgnores(),
                    `${count(entries.length, 'decision')} taken back.`,
                  )
                }
              >
                Reset all {entries.length}
              </Button>
            </div>
          )}
        </>
      )}
    </Group>
  )
}
