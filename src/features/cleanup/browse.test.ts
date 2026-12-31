import { describe, expect, it } from 'vitest'

import { CANDIDATES, FINDINGS } from '@/dev/fixtures'
import type { Candidate, Group } from '@/lib/types'

import {
  because,
  browse,
  bytesOf,
  chosen,
  coveredBy,
  figure,
  indexOf,
  nested,
  standingOf,
  totalsOf,
  type SortOrder,
} from './browse'
import { canPick, levelOf, onlyNoticed } from './levels'

const GB = 1024 ** 3
const { groups } = FINDINGS
const index = indexOf(groups)
const get = (id: string) => index.get(id)!
const all = { query: '', sort: 'space' as SortOrder }
const titles = (sort: SortOrder) => browse(groups, { query: '', sort }, index).map((s) => s.group.title)

describe('finding something', () => {
  it('looks in names, paths and what a thing belongs to, whatever the case', () => {
    const ids = (query: string) =>
      browse(groups, { ...all, query }, index).flatMap((s) => s.items.map((item) => item.id))
    expect(ids('  SHADER CACHE ')).toEqual(['g1'])
    expect(ids('/target/debug/incremental')).toEqual(['b3'])
    // Everything of a project is found by the project's name.
    expect(ids('Larawan').sort()).toEqual(['u1', 'u2'])
    expect(ids('no-match-at-all-123456')).toEqual([])
  })

  it('narrows to one kind and one level, and counts only what is left', () => {
    const [silakbo] = browse(groups, { ...all, category: 'developer_debris', level: 'recommended' }, index)
    expect(silakbo!.items.map((item) => item.id).sort()).toEqual(['b2', 'b3', 'b4'])
    expect(silakbo!.whole).toBe(false)
    expect(silakbo!.totals.recommended.bytes).toBeCloseTo(22.3 * GB, -6)
    expect(silakbo!.totals.review.count).toBe(0)
  })

  it('uses the core’s own figures for a group it shows all of', () => {
    const shown = browse(groups, all, index)
    for (const { whole, totals, group } of shown) {
      expect(whole).toBe(true)
      const { recommended, review, noticed } = group.totals
      expect(totals).toMatchObject({ recommended, review, noticed })
    }
  })
})

describe('the order', () => {
  it('puts what could be freed before what is merely large', () => {
    const order = titles('space')
    expect(order[0]).toBe('silakbo')
    // 18.7 GB that nothing speaks for comes after 84 MB of real copies.
    expect(order.indexOf('Large files')).toBeGreaterThan(order.indexOf('Duplicates'))
  })

  it('sorts by certainty, by last use, by name and by drive', () => {
    const recommended = (title: string) =>
      groups.find((g) => g.title === title)!.totals.recommended.count > 0
    const sure = titles('confidence').map(recommended)
    expect(sure.lastIndexOf(true)).toBeLessThan(sure.indexOf(false))
    const active = browse(groups, { ...all, sort: 'activity' }, index)
      .map((s) => s.group.last_active_unix ?? Number.MAX_SAFE_INTEGER)
    expect(active).toEqual([...active].sort((a, b) => a - b))
    expect(titles('drive').slice(0, 2)).toEqual(['Cyberpunk 2077', 'Larawan'])
    const names = titles('name')
    expect(names).toEqual([...names].sort((a, b) => a.localeCompare(b)))
  })

  it('reads numbers in names as numbers', () => {
    const named = (title: string): Group => ({ ...groups[0]!, id: title, title })
    const some = [named('capture 10'), named('capture 2')]
    expect(browse(some, { ...all, sort: 'name' }, index).map((s) => s.group.title)).toEqual([
      'capture 2',
      'capture 10',
    ])
  })

  it('leaves what the core sent as it was', () => {
    const before = groups.map((g) => g.id)
    titles('name')
    expect(groups.map((g) => g.id)).toEqual(before)
  })
})

describe('adding up', () => {
  it('counts nothing twice when one thing lies inside another', () => {
    const [build, old, caches] = [get('b1'), get('b2'), get('b3')]
    expect(bytesOf([build, old, caches], index)).toBe(build.size)
    expect(bytesOf([old, caches], index)).toBe(old.size + caches.size)
    const totals = totalsOf([build, old, caches], index)
    expect(totals.recommended.bytes + totals.review.bytes).toBe(build.size)
    expect(totals.recommended.bytes).toBe(old.size + caches.size)
  })

  it('knows what surrounds something several levels up, and survives a loop', () => {
    const inner = { ...get('b2'), id: 'inner', within: 'b2' }
    const more = new Map([...index, ['inner', inner]])
    expect(coveredBy(inner, (id) => id === 'b1', more)).toBe(true)
    const a = { ...inner, id: 'a', within: 'b' }
    const b = { ...inner, id: 'b', within: 'a' }
    const loop = new Map([['a', a], ['b', b]])
    expect(coveredBy(a, (id) => id === 'nothing', loop)).toBe(false)
  })

  it('never counts what is only large or protected as space to be had', () => {
    const { totals } = FINDINGS
    const sum = totals.recommended.bytes + totals.review.bytes
    expect(figure(totals).bytes).toBe(sum)
    const large = groups.find((g) => g.title === 'Large files')!
    expect(large.totals.review.bytes + large.totals.recommended.bytes).toBe(0)
    expect(large.totals.noticed.bytes).toBe(18.7 * GB)
    const game = groups.find((g) => g.title === 'Cyberpunk 2077')!
    expect(figure(game.totals).bytes).toBe(get('g1').size)
  })

  it('says a figure is only a floor when part of it is', () => {
    expect(figure(FINDINGS.totals).at_least).toBe(true)
    expect(groups.find((g) => g.title === 'silakbo')!.totals.review.at_least).toBe(false)
  })
})

describe('what a set of ticks asks for', () => {
  it('sends only the outermost, and never what may not be picked', () => {
    const everything = new Set(CANDIDATES.map((item) => item.id))
    const asked = chosen(everything, index)
    const ids = asked.map((item) => item.id)
    expect(ids).toContain('b1')
    expect(ids).not.toContain('b2')
    expect(asked.every(canPick)).toBe(true)
    // The worktree itself and the folder with saved games are protected.
    expect(ids).not.toContain('t2')
    expect(ids).not.toContain('g3')
    expect(new Set(asked.map((item) => item.path)).size).toBe(asked.length)
  })

  it('forgets ticks on things that are no longer there', () => {
    expect(chosen(new Set(['gone']), index)).toEqual([])
  })

  it('refuses part of an application in a batch', () => {
    const app: Candidate = {
      ...get('c9'),
      assessment: { ...get('c9').assessment, eligibility: 'explicit_only' },
    }
    expect(canPick(app)).toBe(false)
    expect(chosen(new Set(['c9']), new Map([['c9', app]]))).toEqual([])
  })
})

describe('levels', () => {
  it('follow the core’s decision, and protection wins over everything', () => {
    expect(levelOf(get('b2'))).toBe('recommended')
    expect(levelOf(get('b1'))).toBe('review')
    expect(levelOf(get('t2'))).toBe('protected')
    expect(levelOf({ ...get('b2'), risk: 'protected' })).toBe('protected')
  })

  it('keep "only large" apart from "possibly unnecessary"', () => {
    expect(onlyNoticed(get('h1'))).toBe(true)
    expect(onlyNoticed(get('b1'))).toBe(false)
    // However little the core would vouch for it: it knows what this is.
    const unsure = { recommended_action: 'inspect_only', confidence: 'medium' } as const
    expect(onlyNoticed({ ...get('b1'), ...unsure })).toBe(false)
    expect(onlyNoticed({ ...get('h1'), ...unsure, category: 'copies' })).toBe(false)
  })
})

describe('saying it', () => {
  it('shows what lies inside something right below it', () => {
    const rows = nested(groups.find((g) => g.title === 'silakbo')!.items)
    expect(rows.map(({ item, depth }) => `${depth}${item.id}`)).toEqual(['0b1', '1b2', '1b3', '0b4', '0b5'])
  })

  it('gives the reason that decided it, or for anything else what speaks against it', () => {
    expect(because(get('b2'))).toContain('another Rust version')
    expect(because(get('b1'))).toContain('Part of current work')
    expect(because(get('t2'))).toContain('never removes a worktree')
  })

  it('says whether anyone still works on a project', () => {
    const say = (title: string) => standingOf(groups.find((g) => g.title === title)!)
    expect(say('silakbo')).toBe('Rust and Bevy project · active, last changed today')
    expect(say('kwento-web')).toBe('Next.js project · last changed 4 months ago')
    expect(say('Larawan')).toContain('on Studio')
  })
})
