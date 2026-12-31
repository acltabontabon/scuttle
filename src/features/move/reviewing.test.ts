import { describe, expect, it } from 'vitest'

import type { MovePlan, PlannedItem } from '@/lib/types'

import {
  canConfirm,
  confirmLabel,
  restoreLines,
  shapeLine,
  without,
  worthAnotherLook,
} from './reviewing'

function item(partial: Partial<PlannedItem>): PlannedItem {
  return {
    finding_id: 'f',
    display_name: 'thing',
    path: '/Users/r/Downloads/thing',
    shape: 'file',
    size: 10,
    contains: null,
    pieces: [],
    cost: null,
    confidence: 'high',
    reasons: [],
    remark: null,
    impact: 'personal_file',
    eligibility: 'by_choice',
    cautions: [],
    status: 'ready',
    note: null,
    look_again: false,
    kept_until_removed: true,
    ...partial,
  }
}

function plan(items: PlannedItem[], cautions: MovePlan['cautions'] = []): MovePlan {
  return {
    items,
    cautions,
    ready: items.filter((i) => i.status === 'ready').length,
    ready_bytes: 0,
    drawers: ['/drawer'],
    retention_days: 14,
  }
}

describe('the review of a move', () => {
  it('says plainly whether a whole folder moves', () => {
    expect(shapeLine(item({ shape: 'file' }))).toBe('One file.')
    expect(shapeLine(item({ shape: 'folder', contains: 1204 }))).toContain('1,204 entries')
    expect(shapeLine(item({ shape: 'files_inside' }))).toContain('folder itself stays')
    const pieces = shapeLine(item({ shape: 'pieces', contains: 214, pieces: ['a', 'b'] }))
    expect(pieces).toContain('214 pieces')
    expect(pieces).toContain('folder itself stays')
  })

  it('offers another look only where that can change the answer', () => {
    const refused = (id: string, look_again: boolean) =>
      item({ finding_id: id, status: 'refused', look_again })
    expect(worthAnotherLook(plan([item({}), refused('protected', false)]))).toEqual([])
    const copies = [refused('copies', true), refused('copies', true), refused('cache', true)]
    expect(worthAnotherLook(plan(copies))).toEqual(['copies', 'cache'])
  })

  it('goes on with whatever is still on the list', () => {
    const several = { kind: 'selection', ids: ['a', 'b'] } as const
    expect(without({ ...several, ids: ['a', 'b'] }, ['b'])).toEqual({ kind: 'selection', ids: ['a'] })
    expect(without({ ...several, ids: ['a', 'b'] }, ['a', 'b'])).toBeNull()
    expect(without({ kind: 'single', id: 'a' }, ['a'])).toBeNull()
    expect(without({ kind: 'single', id: 'a' }, [])).toEqual({ kind: 'single', id: 'a' })
    // A sweep takes whatever is recommended by then.
    expect(without({ kind: 'confident' }, ['a'])).toEqual({ kind: 'confident' })
  })

  it('needs every caution acknowledged, once, before it can go ahead', () => {
    const p = plan([item({})], [
      { kind: 'recently_changed', headline: '', count: 3 },
      { kind: 'uncertain', headline: '', count: 1 },
    ])
    expect(canConfirm(p, new Set())).toBe(false)
    expect(canConfirm(p, new Set(['recently_changed']))).toBe(false)
    expect(canConfirm(p, new Set(['recently_changed', 'uncertain']))).toBe(true)
  })

  it('never offers to confirm a move where nothing can move', () => {
    expect(canConfirm(plan([item({ status: 'refused' })]), new Set())).toBe(false)
  })

  it('names an application folder for what it is', () => {
    expect(confirmLabel(plan([item({ impact: 'application_install' })]))).toBe(
      'Move this application folder',
    )
    expect(confirmLabel(plan([item({}), item({ finding_id: 'g' })]))).toBe('Move 2 to quarantine')
  })

  it('tells the truth about whether anything ever expires', () => {
    expect(restoreLines(plan([item({ kept_until_removed: true })])).join(' ')).toContain(
      'never expires',
    )
    expect(
      restoreLines(plan([item({ kept_until_removed: false, impact: 'regenerable' })])).join(' '),
    ).toContain('after 14 days')
    const several = restoreLines(
      plan([item({ kept_until_removed: false }), item({ finding_id: 'g', kept_until_removed: false })]),
    ).join(' ')
    expect(several).toContain('removes them permanently after 14 days')
    const lines = restoreLines(plan([item({ impact: 'application_install' })])).join(' ')
    expect(lines).toContain('cannot promise')
  })

  it('never lets moving pass for freeing', () => {
    const lines = restoreLines(plan([item({ kept_until_removed: false })])).join(' ')
    expect(lines.toLowerCase()).toContain('space')
    expect(lines).toMatch(/removed from quarantine permanently/)
  })

  it('never jokes and never calls anything junk', () => {
    const text = restoreLines(plan([item({})])).join(' ') + shapeLine(item({}))
    expect(text.toLowerCase()).not.toMatch(/junk|unused|lol|!/)
  })
})
