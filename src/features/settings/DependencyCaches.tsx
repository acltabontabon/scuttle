import { useEffect, useRef, useState } from 'react'

import type { SettingsChange } from '@/app/store'
import { Button, IconButton, Link, Notice, Prose, Select } from '@/components/ui'
import { api } from '@/lib/ipc'
import { atLeast, count } from '@/lib/format'
import {
  isScuttleError,
  type DependencyCacheKind,
  type DependencyCacheReport,
  type Settings,
} from '@/lib/types'

import { Group, Row, Toggle } from './parts'

import styles from './Settings.module.css'

const KINDS: { value: DependencyCacheKind; label: string; hint: string }[] = [
  { value: 'maven', label: 'Maven', hint: 'Choose the local repository, usually .m2/repository.' },
  { value: 'gradle', label: 'Gradle', hint: 'Choose the Gradle user home, usually .gradle.' },
  { value: 'npm', label: 'npm', hint: 'Choose the _cacache folder inside the npm cache.' },
  { value: 'pnpm', label: 'pnpm', hint: 'Choose the store that contains the versioned stores.' },
  {
    value: 'yarn',
    label: 'Yarn',
    hint: 'Choose the Yarn cache. Caches inside projects are inspected only when added here.',
  },
]
const DECISION = {
  kept: 'Kept',
  eligible: 'Eligible for review',
  insufficient_evidence: 'Insufficient evidence',
} as const
const PAGE = 40

const when = (unix: number | null) =>
  unix === null ? 'unknown' : new Date(unix * 1000).toLocaleString()

/**
 * Every entry of the package managers' caches, and what is known about it.
 * This only ever reads: an old version may still be needed, and nothing in a
 * cache says when it was last used.
 */
export function DependencyCaches({
  settings,
  patch,
  commonProjects,
}: {
  settings: Settings
  patch: (changes: SettingsChange) => Promise<boolean>
  commonProjects: string[]
}) {
  const preferences = settings.dependency_caches
  const [kind, setKind] = useState<DependencyCacheKind>('maven')
  const [result, setResult] = useState<{ asked: string; report: DependencyCacheReport } | null>(
    null,
  )
  const [running, setRunning] = useState(false)
  const [error, setError] = useState<string | null>(null)

  // A report belongs to exactly the settings it was made with. An old one is
  // never shown under a new retention period or another set of projects.
  const asking = JSON.stringify([preferences, settings.developer_roots])
  const now = useRef(asking)
  const generation = useRef(0)
  useEffect(() => {
    now.current = asking
    generation.current += 1
  }, [asking])
  useEffect(
    () => () => {
      generation.current += 1
    },
    [],
  )
  const report = result?.asked === asking ? result.report : null

  const change = (next: Partial<Settings['dependency_caches']>) =>
    void patch((latest) => ({ dependency_caches: { ...latest.dependency_caches, ...next } }))
  const fail = (caught: unknown) =>
    setError(isScuttleError(caught) ? caught.message : String(caught))

  const run = async () => {
    const mine = ++generation.current
    setRunning(true)
    setError(null)
    setResult(null)
    try {
      const next = await api.dependencyCachePreview()
      if (mine === generation.current && asking === now.current) {
        setResult({ asked: asking, report: next })
      }
    } catch (caught) {
      if (mine === generation.current) fail(caught)
    } finally {
      setRunning(false)
    }
  }
  const addCache = async () => {
    setError(null)
    try {
      const path = await api.chooseFolder()
      if (!path) return
      await patch((latest) => {
        const others = latest.dependency_caches.locations.filter(
          (location) => location.path !== path || location.kind !== kind,
        )
        return {
          dependency_caches: { ...latest.dependency_caches, locations: [...others, { kind, path }] },
        }
      })
    } catch (caught) {
      fail(caught)
    }
  }
  const projects = settings.developer_roots.length || commonProjects.length

  return (
    <Group
      title="Dependency caches"
      about="Maven, Gradle, npm, pnpm and Yarn, entry by entry. This reads only: older versions may still be needed, so nothing here can be moved or removed."
    >
      <div className={styles.rows}>
        <Toggle
          label="Inspect dependency caches"
          hint="Adds the inspection below. It runs only when you start it."
          checked={preferences.enabled}
          disabled={running}
          onChange={(enabled) => change({ enabled })}
        />
        {preferences.enabled && (
          <>
            <Row
              label="Keep recent entries for"
              hint="A recent change protects an entry. An old one does not mean it is unused."
            >
              <Select
                id="dependency-retention"
                label="Keep recent entries for"
                disabled={running}
                value={preferences.retention_days}
                options={[90, 180, 365].map((days) => ({ value: days, label: `${days} days` }))}
                onPick={(days) => change({ retention_days: days as 90 | 180 | 365 })}
              />
            </Row>
            <Row
              label="Other cache locations"
              hint={`The default ones are included. ${KINDS.find((each) => each.value === kind)?.hint}`}
            >
              <span className={styles.actions} style={{ marginTop: 0 }}>
                <Select
                  label="Kind of cache"
                  disabled={running}
                  value={kind}
                  options={KINDS}
                  onPick={setKind}
                />
                <Button
                  disabled={running || preferences.locations.length >= 10}
                  onClick={() => void addCache()}
                >
                  Add…
                </Button>
              </span>
            </Row>
            {preferences.locations.map((location) => (
              <div key={`${location.kind}:${location.path}`} className={styles.folder}>
                <span className={styles.path} title={location.path}>
                  {location.kind}: {location.path}
                </span>
                <IconButton
                  icon="close"
                  label={`Remove cache ${location.path}`}
                  disabled={running}
                  onClick={() =>
                    change({
                      locations: preferences.locations.filter((each) => each !== location),
                    })
                  }
                />
              </div>
            ))}
          </>
        )}
      </div>
      {preferences.enabled && (
        <>
          <div className={styles.actions}>
            <Button disabled={running} onClick={() => void run()}>
              {running ? 'Inspecting…' : 'Inspect now'}
            </Button>
            {running && (
              <Button
                kind="plain"
                onClick={() => void api.cancelDependencyCachePreview().catch(fail)}
              >
                Stop
              </Button>
            )}
            <p>
              {projects
                ? 'Compared with what your project folders ask for.'
                : 'There are no project folders to compare with.'}
            </p>
          </div>
          {error && (
            <div className={styles.notice}>
              <Notice tone="warn" role="alert">
                {error}
              </Notice>
            </div>
          )}
          {report && <Report report={report} />}
        </>
      )}
    </Group>
  )
}

function Report({ report }: { report: DependencyCacheReport }) {
  const [filter, setFilter] = useState('all')
  const [page, setPage] = useState(0)
  const entries = report.entries.filter(
    (entry) => filter === 'all' || entry.kind === filter || entry.decision === filter,
  )
  const pages = Math.ceil(entries.length / PAGE)
  return (
    <div className={styles.report} tabIndex={0} role="region" aria-label="Dependency caches">
      <p aria-live="polite">
        {report.complete ? '' : 'Partial inventory: '}
        {atLeast(report.bytes, !report.complete)} in {count(report.entries.length, 'entry', 'entries')}
        . {report.kept} kept, {report.insufficient_evidence} with insufficient evidence,{' '}
        {report.eligible} eligible for review.
      </p>
      <p>
        Inspected {when(report.evaluated_unix)} with {report.retention_days} days, policy{' '}
        {report.policy_version}.
      </p>
      {report.notes.map((note) => (
        <p key={note}>{note}</p>
      ))}
      <details>
        <summary>Caches and projects</summary>
        {report.repositories.map((each) => (
          <p key={`${each.kind}:${each.path}`} className={styles.exact}>
            {each.kind}: {each.path},{' '}
            {each.present
              ? `${count(each.entries, 'entry', 'entries')}, ${atLeast(each.bytes, !each.complete)}`
              : 'not found or not inspected'}
          </p>
        ))}
        {report.projects.length === 0 && (
          <p>No projects were discovered, so it is unknown what they need.</p>
        )}
        {report.projects.map((project) => (
          <div key={`${project.ecosystem}:${project.path}`}>
            <p className={styles.exact}>
              {project.ecosystem}: {project.path}
            </p>
            {project.notes.map((note) => (
              <p key={note}>{note}</p>
            ))}
          </div>
        ))}
      </details>
      <div className={styles.actions}>
        <Select
          label="Show"
          value={filter}
          options={[
            { value: 'all', label: 'All entries' },
            ...KINDS.map(({ value, label }) => ({ value: value as string, label })),
            { value: 'kept', label: DECISION.kept },
            { value: 'insufficient_evidence', label: DECISION.insufficient_evidence },
          ]}
          onPick={(next) => {
            setFilter(next)
            setPage(0)
          }}
        />
        {pages > 1 && (
          <>
            <Link disabled={page === 0} onClick={() => setPage(page - 1)}>
              Previous
            </Link>
            <span>
              {page + 1} of {pages}
            </span>
            <Link disabled={page + 1 >= pages} onClick={() => setPage(page + 1)}>
              Next
            </Link>
          </>
        )}
      </div>
      {entries.slice(page * PAGE, (page + 1) * PAGE).map((entry) => (
        <div className={styles.entry} key={entry.id}>
          <p>
            <strong>
              {entry.artifact}
              {entry.version && ` @ ${entry.version}`}
            </strong>
            , {entry.kind}, {atLeast(entry.bytes, !entry.complete)}
          </p>
          <p>
            {DECISION[entry.decision]}. Origin: {entry.origin}. Last use:{' '}
            {when(entry.last_used_unix)}. Last change: {when(entry.newest_modified_unix)}.
          </p>
          <p className={styles.exact}>{entry.path}</p>
          {entry.explanations.map((reason) => (
            <p key={reason}>
              <Prose>{reason}</Prose>
            </p>
          ))}
          {entry.projects.map((path) => (
            <p className={styles.exact} key={path}>
              Referenced by {path}
            </p>
          ))}
        </div>
      ))}
      {entries.length === 0 && <p>No entries.</p>}
    </div>
  )
}
