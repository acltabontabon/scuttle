import { describe, expect, it } from 'vitest'

import { FINDINGS, PROJECTS } from '@/dev/fixtures'
import type { ProjectNow } from '@/lib/types'

import { agentView, arrange, noticeOf, ownBytes, reclaimable, sharedCaches } from './projects'

const by = { query: '', order: 'reclaimable', filter: 'all' } as const
const names = (of: { name: string }[]) => of.map((project) => project.name)
const get = (name: string) => PROJECTS.find((project) => project.name === name)!
const live = (over: Partial<ProjectNow>): ProjectNow => ({
  present: true, known: true, workers: [], ...over,
})

describe('the order of projects', () => {
  it('starts with the ones that could give back the most', () => {
    const order = arrange(PROJECTS, by)
    expect(order[0]!.name).toBe('silakbo')
    const sizes = order.map(reclaimable)
    expect(sizes).toEqual([...sizes].sort((a, b) => b - a))
    expect(names(arrange(PROJECTS, { ...by, reversed: true })).at(-1)).toBe('silakbo')
  })

  it('leaves the list it was given as it was', () => {
    const before = names(PROJECTS)
    arrange(PROJECTS, { ...by, order: 'name' })
    expect(names(PROJECTS)).toEqual(before)
  })

  it('puts other drives before this one', () => {
    expect(arrange(PROJECTS, { ...by, order: 'drive' })[0]!.drive).toBe('Studio')
  })
})

describe('narrowing', () => {
  it('finds a project by name, place, branch, stack or the agent that made it', () => {
    const find = (query: string) => names(arrange(PROJECTS, { ...by, query, order: 'name' }))
    expect(find('turbo')).toEqual(['tindahan'])
    expect(find('checkout-V2')).toEqual(['tindahan'])
    expect(find('codex')).toEqual(['kwento-web-7c1e'])
    expect(find('nothing like it')).toEqual([])
  })

  it('does not call a project inactive when nobody knows', () => {
    const unknown = { ...get('hanapin'), active: null }
    expect(arrange([unknown], { ...by, filter: 'inactive' })).toEqual([])
    expect(names(arrange(PROJECTS, { ...by, filter: 'worktrees', order: 'name' }))).toEqual([
      'kwento-web-7c1e', 'silakbo-fix-audio',
    ])
  })
})

it('never shows less than nothing for the source itself', () => {
  expect(ownBytes({ ...get('silakbo'), size: 1, generated: 2, dependencies: 3 })).toBe(0)
})

describe('what is said before a project is cleaned up', () => {
  it('names a compiler that is at work, before anything else', () => {
    const notice = noticeOf(
      get('silakbo'),
      live({ workers: [{ name: 'cargo', kind: 'build' }, { name: 'rustc', kind: 'build' }] }),
    )
    expect(notice).toMatchObject({ tone: 'warn' })
    expect(notice!.text).toContain('cargo and rustc are working in this project now')
  })

  it('does not claim that nothing runs when the system would not say', () => {
    expect(noticeOf(get('kwento-web'), live({ known: false }))!.text).toContain('does not say')
    expect(noticeOf(get('kwento-web'), live({}))).toBeNull()
  })

  it('says when the folder has gone since the scan', () => {
    expect(noticeOf(get('silakbo'), live({ present: false }))!.text).toContain('Scan again')
  })
})

describe('what coding agents left', () => {
  const view = agentView(FINDINGS)

  it('names a tool only for its own folders and the checkouts it made', () => {
    expect(names(view.agents)).toEqual(['Claude Code', 'Codex'])
    const claude = view.agents[0]!
    expect(names(claude.worktrees)).toEqual(['silakbo-fix-audio'])
    expect(claude.groups).toHaveLength(1)
  })

  it('lists nothing twice, and nothing that is protected', () => {
    const listed = view.inProjects.flatMap((each) => each.items)
    expect(listed.every((item) => item.assessment.eligibility !== 'blocked')).toBe(true)
    const own = new Set(view.agents.flatMap((agent) => agent.groups).flatMap((g) => g.items).map((i) => i.id))
    expect(listed.some((item) => own.has(item.id))).toBe(false)
  })
})

it('keeps shared caches apart from every project', () => {
  const caches = sharedCaches(FINDINGS)
  expect(caches.length).toBeGreaterThan(0)
  const projects = new Set(PROJECTS.map((project) => project.group_id))
  expect(caches.some((group) => projects.has(group.id))).toBe(false)
})
