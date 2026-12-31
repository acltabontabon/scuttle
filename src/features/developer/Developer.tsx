import { useEffect, useMemo, useState } from 'react'

import { recall, remember } from '@/app/remember'
import { useStore } from '@/app/store'
import { Menu } from '@/components/Menu'
import table from '@/components/table.module.css'
import {
  Button,
  Empty,
  Notice,
  Page,
  PageBody,
  Search,
  Segmented,
  Select,
  Tick,
  Waiting,
} from '@/components/ui'
import { useRows } from '@/components/useRows'
import { nested, standingOf } from '@/features/cleanup/browse'
import { ItemRow } from '@/features/cleanup/ItemRow'
import { levelOf } from '@/features/cleanup/levels'
import { ScanNotice } from '@/features/cleanup/ScanNotice'
import { SelectionBar } from '@/features/cleanup/SelectionBar'
import { usePicking, type Picking } from '@/features/cleanup/usePicking'
import { atLeast, count } from '@/lib/format'
import type { Candidate, Findings, Group, Tally } from '@/lib/types'
import { DEVELOPER } from '@/visuals/categories'
import { Icon } from '@/visuals/Icon'

import { ProjectRow } from './ProjectRow'
import {
  agentView,
  arrange,
  FILTER_NAME,
  ORDER_NAME,
  PROJECT_ORDERS,
  sharedCaches,
  type ProjectFilter,
  type ProjectOrder,
} from './projects'

import styles from './Developer.module.css'
import cleanup from '@/features/cleanup/Cleanup.module.css'

type Part = 'projects' | 'agents' | 'caches'
const PARTS: readonly Part[] = ['projects', 'agents', 'caches']
const NONE: Tally = { count: 0, bytes: 0, at_least: false }

/** Projects, what coding agents left, and the caches all of them share. */
export function Developer({ project: asked }: { project?: string }) {
  const store = useStore()
  const { findings, settings, startScan, scanning, go } = store
  const picking = usePicking()
  const [part, setPart] = useState<Part>(() =>
    asked ? 'projects' : recall('developer.part', PARTS, 'projects'),
  )
  const agents = useMemo(() => (findings ? agentView(findings) : null), [findings])
  const caches = useMemo(() => (findings ? sharedCaches(findings) : []), [findings])
  const { menu, setMenu } = picking

  if (!findings) {
    return (
      <Page title="Developer">
        <Waiting what="Loading the last scan…" />
      </Page>
    )
  }
  if (!findings.has_rummaged || (settings && !settings.look_in_projects)) {
    const off = findings.has_rummaged
    return (
      <Page title="Developer">
        <Empty
          icon="developer"
          title={off ? 'Projects are not scanned' : 'Nothing scanned yet'}
          actions={
            off ? (
              <Button onClick={() => go({ name: 'settings', section: 'developer' })}>
                Developer settings
              </Button>
            ) : (
              <Button kind="primary" disabled={scanning} onClick={() => void startScan()}>
                {scanning ? 'Scanning…' : 'Scan'}
              </Button>
            )
          }
        >
          A scan finds your repositories and worktrees, and tells their build output, caches and
          installed packages apart from your work.
        </Empty>
      </Page>
    )
  }

  const developer = findings.categories.filter((each) => DEVELOPER.includes(each.category))
  const recommended = developer.reduce(
    (sum, { totals }) => ({
      count: sum.count + totals.recommended.count,
      bytes: sum.bytes + totals.recommended.bytes,
      at_least: sum.at_least || totals.recommended.at_least,
    }),
    NONE,
  )

  const suggested = findings.groups
    .flatMap((group) => group.items)
    .filter((item) => levelOf(item) === 'recommended' && DEVELOPER.includes(item.category))
    .map((item) => item.id)

  return (
    <Page
      title="Developer"
      aside={`${count(findings.projects.length, 'project')} · ${atLeast(recommended.bytes, recommended.at_least)} recommended`}
      actions={
        <Segmented
          label="Show"
          value={part}
          options={[
            { value: 'projects', label: 'Projects', count: findings.projects.length },
            { value: 'agents', label: 'AI agents', count: agents?.agents.length ?? 0 },
            { value: 'caches', label: 'Shared caches', count: caches.length },
          ]}
          onPick={(next) => {
            setPart(next)
            remember('developer.part', next)
          }}
        />
      }
    >
      {part === 'projects' && (
        <Projects
          findings={findings}
          picking={picking}
          suggested={suggested}
          {...(asked ? { asked } : {})}
        />
      )}
      {part === 'agents' && agents && (
        <Agents findings={findings} view={agents} picking={picking} />
      )}
      {part === 'caches' && <Caches groups={caches} picking={picking} />}

      <SelectionBar
        picking={picking}
        suggestion={recommended}
        onSuggested={() => void store.quarantineMany(suggested, 'developer')}
        through="developer"
      />
      {menu && <Menu at={menu} onClose={() => setMenu(null)} />}
    </Page>
  )
}

function useOpen(first?: string) {
  const [open, setOpen] = useState<ReadonlySet<string>>(() => new Set(first ? [first] : []))
  const toggle = (id: string) =>
    setOpen((now) => {
      const next = new Set(now)
      if (!next.delete(id)) next.add(id)
      return next
    })
  return [open, toggle] as const
}

function Projects({
  findings,
  picking,
  suggested,
  asked,
}: {
  findings: Findings
  picking: Picking
  suggested: readonly string[]
  asked?: string
}) {
  const { detail, go } = useStore()
  const [query, setQuery] = useState('')
  const [order, setOrder] = useState<ProjectOrder>(() =>
    recall('developer.order', PROJECT_ORDERS, 'reclaimable'),
  )
  const [reversed, setReversed] = useState(false)
  const [filter, setFilter] = useState<ProjectFilter>('all')
  const [drive, setDrive] = useState('all')
  const [open, toggle] = useOpen(asked)
  const walk = useRows()

  const groups = useMemo(() => new Map(findings.groups.map((g) => [g.id, g])), [findings])
  const drives = useMemo(
    () => [...new Set(findings.projects.map((p) => p.drive ?? 'home'))].sort(),
    [findings],
  )
  const shown = useMemo(
    () =>
      arrange(findings.projects, {
        query,
        order,
        reversed,
        filter,
        drive: drive === 'all' ? undefined : drive,
      }),
    [findings, query, order, reversed, filter, drive],
  )

  const { inOrder } = picking
  useEffect(() => {
    inOrder(shown.flatMap((p) => (p.group_id ? (groups.get(p.group_id)?.items ?? []) : [])))
  })

  const sortBy = (next: ProjectOrder) => {
    if (next === order) return setReversed(!reversed)
    setReversed(false)
    setOrder(next)
    remember('developer.order', next)
  }
  const column = (by: ProjectOrder, more = '') => (
    <button
      type="button"
      className={more}
      data-sorted={order === by ? (reversed ? 'up' : 'down') : undefined}
      aria-label={`Sort by ${ORDER_NAME[by].toLowerCase()}`}
      aria-pressed={order === by}
      onClick={() => sortBy(by)}
    >
      {ORDER_NAME[by]}
      {order === by && <Icon name="down" size={10} />}
    </button>
  )

  if (findings.projects.length === 0) {
    return (
      <PageBody>
        <Empty
          icon="folder"
          title="No projects found"
          actions={
            <Button onClick={() => go({ name: 'settings', section: 'developer' })}>
              Add a project folder
            </Button>
          }
        >
          Scuttle looks where projects usually are. If yours are somewhere else, add that folder.
        </Empty>
      </PageBody>
    )
  }

  return (
    <>
      <div className={table.toolbar}>
        <Search label="Search by name, path, stack or branch" value={query} onChange={setQuery} />
        <Select
          label="Projects"
          value={filter}
          options={(Object.keys(FILTER_NAME) as ProjectFilter[]).map((value) => ({
            value,
            label: FILTER_NAME[value],
          }))}
          onPick={setFilter}
        />
        {drives.length > 1 && (
          <Select
            label="Drive"
            value={drive}
            options={[
              { value: 'all', label: 'All drives' },
              ...drives.map((name) => ({
                value: name,
                label: name === 'home' ? 'This computer' : name,
              })),
            ]}
            onPick={setDrive}
          />
        )}
        <span className={table.gap} />
        <Select
          label="Sort by"
          value={order}
          options={PROJECT_ORDERS.map((value) => ({ value, label: `By ${ORDER_NAME[value].toLowerCase()}` }))}
          onPick={(next) => {
            if (next !== order) sortBy(next)
          }}
        />
      </div>
      <PageBody>
        <div className={cleanup.notices}>
          <ScanNotice hiccups={findings.hiccups} incomplete={findings.incomplete} />
        </div>
        {shown.length === 0 ? (
          <Empty
            title="No matches"
            actions={
              <Button
                onClick={() => {
                  setQuery('')
                  setFilter('all')
                  setDrive('all')
                }}
              >
                Clear filters
              </Button>
            }
          >
            No project matches this search and these filters.
          </Empty>
        ) : (
          <div role="group" aria-label="Projects" onKeyDown={walk}>
            <div className={`${table.head} ${styles.cols}`}>
              <Tick
                checked={suggested.length > 0 && suggested.every((id) => picking.picked.has(id))}
                some={suggested.some((id) => picking.picked.has(id))}
                disabled={suggested.length === 0}
                label="Select everything recommended"
                title={`Selects ${count(suggested.length, 'recommended item')} in all projects and tools`}
                onClick={() => picking.pickAll(suggested)}
                data-select-recommended
              />
              {column('name')}
              {column('activity', styles.optional)}
              {column('dependencies', `${styles.optional} ${styles.end}`)}
              {column('generated', styles.end)}
              {column('reclaimable', styles.end)}
              <span />
            </div>
            {shown.map((project) => (
              <ProjectRow
                key={project.id}
                project={project}
                group={project.group_id ? (groups.get(project.group_id) ?? null) : null}
                open={open.has(project.id)}
                onToggle={() => toggle(project.id)}
                picking={picking}
                detail={detail?.id ?? null}
              />
            ))}
            <p className={table.end}>
              Source, settings, history and anything Git tracks are never listed for cleanup.
            </p>
          </div>
        )}
      </PageBody>
    </>
  )
}

function Items({ items, picking }: { items: readonly Candidate[]; picking: Picking }) {
  const { detail } = useStore()
  return nested(items).map(({ item, depth }) => (
    <ItemRow
      key={item.id}
      item={item}
      depth={depth}
      picked={picking.picked.has(item.id)}
      covered={picking.isCovered(item)}
      open={detail?.id === item.id}
      layout="developer"
      deeds={picking.deeds}
    />
  ))
}

function Agents({
  findings,
  view,
  picking,
}: {
  findings: Findings
  view: ReturnType<typeof agentView>
  picking: Picking
}) {
  const { detail } = useStore()
  const [open, toggle] = useOpen()
  const walk = useRows()
  const groups = useMemo(() => new Map(findings.groups.map((g) => [g.id, g])), [findings])
  const { inOrder } = picking
  useEffect(() => {
    inOrder([
      ...view.agents.flatMap((agent) => agent.groups.flatMap((group) => group.items)),
      ...view.inProjects.flatMap((each) => each.items),
    ])
  })

  return (
    <PageBody>
      <div className={styles.promise}>
        <Notice icon="lock">
          Conversations, memories, prompts, skills, settings, credentials and checkpoints are never
          part of this, and neither are worktrees, branches or uncommitted work. Only output that
          can be made again is.
        </Notice>
      </div>
      {view.agents.length + view.inProjects.length === 0 ? (
        <Empty icon="agent" title="Nothing from coding agents">
          The last scan found no temporary files or worktrees of coding agents.
        </Empty>
      ) : (
        <div role="group" aria-label="AI agents" onKeyDown={walk}>
          <div className={`${table.head} ${styles.cols}`} aria-hidden="true">
            <span />
            <span>Name</span>
            <span className={styles.optional}>Last activity</span>
            <span className={`${styles.optional} ${styles.end}`}>Dependencies</span>
            <span className={styles.end}>Generated</span>
            <span className={styles.end}>Reclaimable</span>
            <span />
          </div>
          {view.agents.map((agent) => (
            <section key={agent.name}>
              <header className={styles.section}>
                <h2>{agent.name}</h2>
                <p>
                  {[
                    agent.worktrees.length > 0 && count(agent.worktrees.length, 'worktree'),
                    agent.groups.length > 0 && 'temporary files',
                  ]
                    .filter(Boolean)
                    .join(' and ')}
                </p>
              </header>
              {agent.worktrees.map((project) => (
                <ProjectRow
                  key={project.id}
                  project={project}
                  group={project.group_id ? (groups.get(project.group_id) ?? null) : null}
                  open={open.has(project.id)}
                  onToggle={() => toggle(project.id)}
                  picking={picking}
                  detail={detail?.id ?? null}
                />
              ))}
              {agent.groups.map((group) => (
                <Items key={group.id} items={group.items} picking={picking} />
              ))}
            </section>
          ))}
          {view.inProjects.map(({ title, items }) => (
            <section key={title}>
              <header className={styles.section}>
                <h2>In {title}</h2>
                <p>left by a coding agent; which one is not certain</p>
              </header>
              <Items items={items} picking={picking} />
            </section>
          ))}
        </div>
      )}
    </PageBody>
  )
}

function Caches({ groups, picking }: { groups: readonly Group[]; picking: Picking }) {
  const { go } = useStore()
  const walk = useRows()
  const { inOrder } = picking
  useEffect(() => {
    inOrder(groups.flatMap((group) => group.items))
  })
  return (
    <PageBody>
      {groups.length === 0 ? (
        <Empty icon="package" title="No shared caches found">
          The last scan found no caches of package managers or build tools worth mentioning.
        </Empty>
      ) : (
        <div role="group" aria-label="Shared caches" onKeyDown={walk}>
          {groups.map((group) => (
            <section key={group.id}>
              <header className={styles.section}>
                <h2>{group.title}</h2>
                <p>{[standingOf(group), group.note].filter(Boolean).join(' · ')}</p>
              </header>
              <Items items={group.items} picking={picking} />
            </section>
          ))}
        </div>
      )}
      <p className={table.end}>
        Every project uses these, so clearing one can make the next build of any of them slower.{' '}
        <Button
          kind="plain"
          onClick={() => go({ name: 'settings', section: 'developer' })}
        >
          Inspect package caches entry by entry
        </Button>
      </p>
    </PageBody>
  )
}
