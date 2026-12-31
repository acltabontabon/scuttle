import { potential } from '@/features/cleanup/levels'
import { whenish } from '@/lib/format'
import type { Candidate, Findings, Group, Project, ProjectNow } from '@/lib/types'

/**
 * Finding your way around the projects. Nothing here decides what may go;
 * it orders, narrows and words what the core sent.
 */

export type ProjectOrder =
  | 'reclaimable'
  | 'generated'
  | 'dependencies'
  | 'size'
  | 'name'
  | 'activity'
  | 'stack'
  | 'drive'

export const PROJECT_ORDERS: readonly ProjectOrder[] = [
  'reclaimable',
  'generated',
  'dependencies',
  'size',
  'name',
  'activity',
  'stack',
  'drive',
]

export const ORDER_NAME: Record<ProjectOrder, string> = {
  reclaimable: 'Reclaimable',
  generated: 'Generated',
  dependencies: 'Dependencies',
  size: 'Project size',
  name: 'Name',
  activity: 'Last activity',
  stack: 'Stack',
  drive: 'Drive',
}

export type ProjectFilter = 'all' | 'reclaimable' | 'inactive' | 'worktrees'

export const FILTER_NAME: Record<ProjectFilter, string> = {
  all: 'All projects',
  reclaimable: 'Reclaimable',
  inactive: 'Inactive',
  worktrees: 'Worktrees',
}

export const reclaimable = (project: Project) => potential(project.totals)

const byName = (a: Project, b: Project) =>
  a.name.localeCompare(b.name, undefined, { numeric: true }) || a.path.localeCompare(b.path)

const ORDER: Record<ProjectOrder, (a: Project, b: Project) => number> = {
  reclaimable: (a, b) => reclaimable(b) - reclaimable(a) || b.generated - a.generated || byName(a, b),
  generated: (a, b) => b.generated - a.generated || byName(a, b),
  dependencies: (a, b) => b.dependencies - a.dependencies || byName(a, b),
  size: (a, b) => b.size - a.size || byName(a, b),
  name: byName,
  activity: (a, b) => (b.last_active_unix ?? 0) - (a.last_active_unix ?? 0) || byName(a, b),
  stack: (a, b) => a.stack.join().localeCompare(b.stack.join()) || byName(a, b),
  // Other drives first: whoever sorts by drive is looking for those.
  drive: (a, b) =>
    Number(a.drive === null) - Number(b.drive === null) ||
    (a.drive ?? '').localeCompare(b.drive ?? '') ||
    byName(a, b),
}

export function arrange(
  projects: readonly Project[],
  by: { query: string; order: ProjectOrder; reversed?: boolean; filter: ProjectFilter; drive?: string | undefined },
): Project[] {
  const needle = by.query.trim().toLocaleLowerCase()
  const kept = projects.filter((project) => {
    if (by.filter === 'reclaimable' && reclaimable(project) === 0) return false
    if (by.filter === 'inactive' && project.active !== false) return false
    if (by.filter === 'worktrees' && project.worktree_of === null) return false
    if (by.drive !== undefined && (project.drive ?? 'home') !== by.drive) return false
    return (
      needle === '' ||
      [project.name, project.path, project.branch ?? '', project.agent ?? '', ...project.stack].some(
        (text) => text.toLocaleLowerCase().includes(needle),
      )
    )
  })
  const order = ORDER[by.order]
  return kept.sort(by.reversed ? (a, b) => order(b, a) : order)
}

/** What is neither built nor installed: source, history, assets. */
export function ownBytes(project: Project): number {
  return Math.max(0, project.size - project.generated - project.dependencies)
}

export function activityOf(project: Project, now = Date.now()): string {
  if (project.last_active_unix === null) return 'unknown'
  return whenish(project.last_active_unix, now)
}

/**
 * What is worth saying about a project before anybody cleans it up: first
 * what goes on in it at this moment, then what the scan saw. `live` is null
 * until the system has been asked.
 */
export function noticeOf(
  project: Project,
  live: ProjectNow | null,
): { tone: 'warn' | 'plain'; text: string } | null {
  if (live && !live.present) {
    return { tone: 'warn', text: 'This folder is not where it was any more. Scan again to update.' }
  }
  if (live && live.workers.length > 0) {
    const names = [...new Set(live.workers.map((worker) => worker.name))]
    const who = names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names.at(-1)}` : names[0]!
    const building = live.workers.some((worker) => worker.kind !== 'editor')
    return {
      tone: 'warn',
      text: building
        ? `${who} ${names.length > 1 ? 'are' : 'is'} working in this project now. What is in use stays; Scuttle checks again before anything moves.`
        : `This project is open in ${who}.`,
    }
  }
  if (project.active) {
    return { tone: 'plain', text: 'This project is active. Its current build output is kept unless you choose it.' }
  }
  if (live && !live.known) {
    return { tone: 'plain', text: 'The system does not say what is running, so Scuttle treats recent output as in use.' }
  }
  return null
}

/** What one coding agent left, and the checkouts it made. */
export interface AgentShare {
  name: string
  worktrees: Project[]
  /** Its own temporary files, outside of any project. */
  groups: Group[]
}

export interface AgentView {
  agents: AgentShare[]
  /** Agent output inside projects, where no tool can be named with certainty. */
  inProjects: { project: Project | null; title: string; items: Candidate[] }[]
}

/**
 * Agent leftovers by who left them. A tool is only named where the core named
 * it: by its own folder, or by where it is known to put its checkouts.
 */
export function agentView(findings: Findings): AgentView {
  const agents = new Map<string, AgentShare>()
  const of = (name: string) => {
    const known = agents.get(name) ?? { name, worktrees: [], groups: [] }
    agents.set(name, known)
    return known
  }
  for (const project of findings.projects) {
    if (project.agent) of(project.agent).worktrees.push(project)
  }
  const byGroup = new Map(findings.projects.map((project) => [project.group_id, project]))
  const inProjects: AgentView['inProjects'] = []
  for (const group of findings.groups) {
    const project = byGroup.get(group.id) ?? null
    if (project === null && group.category === 'agent_leftovers' && group.origin?.kind === 'tool') {
      of(group.title).groups.push(group)
      continue
    }
    // A checkout an agent made is listed as a whole already.
    if (project?.agent) continue
    const items = group.items.filter(
      (item) => item.category === 'agent_leftovers' && item.assessment.eligibility !== 'blocked',
    )
    if (items.length > 0) inProjects.push({ project, title: group.title, items })
  }
  return {
    agents: [...agents.values()].sort((a, b) => a.name.localeCompare(b.name)),
    inProjects,
  }
}

/** Caches every project shares: they belong to a tool, not to any of them. */
export function sharedCaches(findings: Findings): Group[] {
  const own = new Set(findings.projects.map((project) => project.group_id))
  return findings.groups.filter((group) => group.category === 'dev_caches' && !own.has(group.id))
}
