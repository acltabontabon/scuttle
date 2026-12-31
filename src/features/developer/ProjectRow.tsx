import { useEffect, useState } from 'react'

import { useStore } from '@/app/store'
import table from '@/components/table.module.css'
import { Button, IconButton, Notice, Tick } from '@/components/ui'
import { nested } from '@/features/cleanup/browse'
import { ItemRow } from '@/features/cleanup/ItemRow'
import { levelOf } from '@/features/cleanup/levels'
import { revealLabel } from '@/features/cleanup/menus'
import { isWhole, standsFor, type Picking } from '@/features/cleanup/usePicking'
import { atLeast, bytes, count, shortPath } from '@/lib/format'
import { api } from '@/lib/ipc'
import type { Group, Project, ProjectNow } from '@/lib/types'
import { Icon } from '@/visuals/Icon'

import { activityOf, noticeOf, ownBytes, reclaimable } from './projects'

import styles from './Developer.module.css'

/** One project, and once it is opened everything there is to say about it. */
export function ProjectRow({
  project,
  group,
  open,
  onToggle,
  picking,
  detail,
}: {
  project: Project
  group: Group | null
  open: boolean
  onToggle: () => void
  picking: Picking
  detail: string | null
}) {
  const { excludeProject, say } = useStore()
  const items = (group?.items ?? []).filter((item) => levelOf(item) !== 'protected')
  const ids = standsFor(items)
  const whole = isWhole(items, picking)
  const all = ids.length > 0 && ids.every((id) => picking.picked.has(id))
  const free = reclaimable(project)
  const floor = project.complete ? '' : '≥ '
  const reveal = () =>
    void api
      .revealProject(project.id)
      .catch(() => say(`Could not show ${project.name}.`, { tone: 'warn' }))
  const menu = (x: number, y: number) =>
    picking.setMenu({
      x,
      y,
      items: [
        { label: revealLabel(), icon: 'external', run: reveal },
        {
          label: all ? 'Clear selection' : 'Select recommended',
          icon: 'check',
          disabled: project.totals.recommended.count === 0,
          run: () => picking.pickAll(ids),
        },
        'line',
        {
          label: 'Exclude project',
          icon: 'close',
          run: () => void excludeProject(project),
        },
      ],
    })

  return (
    <>
      <div
        className={`${table.row} ${styles.cols}`}
        data-row
        data-picked={whole || undefined}
        onContextMenu={(event) => {
          event.preventDefault()
          menu(event.clientX, event.clientY)
        }}
      >
        <Tick
          checked={whole}
          some={items.some((item) => picking.picked.has(item.id))}
          disabled={ids.length === 0}
          label={`Select ${project.name}`}
          title={
            project.totals.recommended.count > 0
              ? `Selects ${count(project.totals.recommended.count, 'recommended item')}`
              : ids.length > 0
                ? 'Nothing here is recommended. This selects what can be reviewed.'
                : 'Nothing here can be moved'
          }
          onClick={() => picking.pickAll(ids)}
        />
        <span className={table.lead}>
          <button
            type="button"
            className={table.twist}
            data-twist
            aria-expanded={open}
            aria-label={`${open ? 'Close' : 'Open'} ${project.name}`}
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
            onClick={onToggle}
          >
            <span className={table.name}>{project.name}</span>
            <span className={table.sub}>
              {[
                project.stack.join(', '),
                project.worktree_of ? `worktree${project.branch ? ` on ${project.branch}` : ''}` : null,
                shortPath(project.path),
                project.drive ? `on ${project.drive}` : null,
              ]
                .filter(Boolean)
                .join(' · ')}
            </span>
          </button>
        </span>
        <span className={`${table.cell} ${styles.optional}`}>
          <span className={project.active ? styles.active : undefined}>{activityOf(project)}</span>
        </span>
        <span className={`${table.number} ${styles.optional}`} data-none={project.dependencies === 0 || undefined}>
          {project.dependencies === 0 ? '–' : floor + bytes(project.dependencies)}
        </span>
        <span className={table.number} data-none={project.generated === 0 || undefined}>
          {project.generated === 0 ? '–' : floor + bytes(project.generated)}
        </span>
        <span className={table.number} data-strong={free > 0 || undefined} data-none={free === 0 || undefined}>
          {free === 0 ? '–' : bytes(free)}
        </span>
        <IconButton
          icon="more"
          label={`More about ${project.name}`}
          aria-haspopup="menu"
          onClick={(event) => {
            const box = event.currentTarget.getBoundingClientRect()
            menu(box.right - 190, box.bottom + 2)
          }}
        />
      </div>
      {open && (
        <>
          <About project={project} onReveal={reveal} />
          {nested(items).map(({ item, depth }) => (
            <ItemRow
              key={item.id}
              item={item}
              inside
              depth={depth}
              picked={picking.picked.has(item.id)}
              covered={picking.isCovered(item)}
              open={detail === item.id}
              layout="developer"
              deeds={picking.deeds}
            />
          ))}
        </>
      )}
    </>
  )
}

function About({ project, onReveal }: { project: Project; onReveal: () => void }) {
  const { excludeProject } = useStore()
  const [live, setLive] = useState<ProjectNow | null>(null)
  useEffect(() => {
    let here = true
    void api.projectNow(project.id).then(
      (now) => {
        if (here) setLive(now)
      },
      () => undefined,
    )
    return () => {
      here = false
    }
  }, [project.id])

  const notice = noticeOf(project, live)
  const { recommended, review } = project.totals
  const parts = [
    { name: 'Source, history and assets', bytes: ownBytes(project), look: styles.own },
    { name: 'Dependencies', bytes: project.dependencies, look: styles.dependencies },
    { name: 'Generated', bytes: project.generated, look: styles.generated },
  ].filter((part) => part.bytes > 0)

  return (
    <div className={styles.open}>
      <div className={styles.about}>
        <span className={`${styles.path} selectable`}>{project.path}</span>
        {project.branch && (
          <span>
            <Icon name="branch" size={12} />
            {project.branch}
          </span>
        )}
        {project.worktree_of && <span>Worktree of {shortPath(project.worktree_of)}</span>}
        {project.agent && (
          <span>
            <Icon name="agent" size={12} />
            Made by {project.agent}
          </span>
        )}
        {project.modules > 1 && <span>{count(project.modules, 'module')} with builds of their own</span>}
        {!project.repository && <span>Not a Git repository</span>}
      </div>

      <div>
        <div className={styles.parts} aria-hidden="true">
          {parts.map((part) => (
            <span key={part.name} className={part.look} style={{ flexGrow: part.bytes }} />
          ))}
        </div>
        <ul className={styles.legend}>
          {parts.map((part) => (
            <li key={part.name}>
              <i className={part.look} aria-hidden="true" />
              {part.name} {atLeast(part.bytes, !project.complete)}
            </li>
          ))}
        </ul>
      </div>

      {notice && (
        <Notice {...(notice.tone === 'warn' ? { tone: 'warn' as const } : {})}>{notice.text}</Notice>
      )}

      <div className={styles.actions}>
        <Button icon="external" onClick={onReveal}>
          {revealLabel()}
        </Button>
        <Button onClick={() => void excludeProject(project)}>Exclude project</Button>
        <p className={styles.quiet}>
          {recommended.count + review.count === 0
            ? 'Nothing here looks unnecessary.'
            : [
                recommended.count > 0 && `${atLeast(recommended.bytes, recommended.at_least)} recommended`,
                review.count > 0 && `${atLeast(review.bytes, review.at_least)} to review`,
                project.note,
              ]
                .filter(Boolean)
                .join(' · ')}
        </p>
      </div>
    </div>
  )
}
