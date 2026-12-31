import { describe, expect, it } from 'vitest'

import { expiryLabel, expiryState, HELD_ORDER, sum } from './held'
import type { HeldItem } from '@/lib/types'

/**
 * What is said about expiry has to match what the core does: the sweep runs
 * when the application starts, so nothing is deleted at a
 * particular hour, and an item can sit past its date indefinitely while
 * Scuttle is closed.
 */
describe('expiryLabel', () => {
  it('never promises deletion at a moment', () => {
    for (const days of [0, 1, 2, 7, 14]) {
      expect(expiryLabel(days)).not.toMatch(/today|tonight|now|midnight/)
    }
  })

  it('says what happens to something already past its date', () => {
    expect(expiryLabel(0)).toBe('Removed at next start')
  })

  it('counts the remaining days, singular and plural', () => {
    expect(expiryLabel(1)).toBe('In 1 day')
    expect(expiryLabel(9)).toBe('In 9 days')
    expect(expiryLabel(1)).not.toMatch(/1 days/)
  })
})

describe('expiryState', () => {
  it('reserves emphasis for the last couple of days', () => {
    // Every row shouting is every row ignored.
    expect(expiryState(14)).toBe('fine')
    expect(expiryState(3)).toBe('fine')
    expect(expiryState(2)).toBe('soon')
    expect(expiryState(1)).toBe('soon')
    expect(expiryState(0)).toBe('expired')
  })
})

describe('the order things in quarantine are in', () => {
  const held = (id: string, size: number, expires_unix: number, keep = false) =>
    ({ id, display_name: id, size, expires_unix, keep, quarantined_unix: 0 }) as HeldItem

  it('puts what never expires after everything that does', () => {
    const items = [held('kept', 9, 10, true), held('later', 1, 30), held('next', 2, 20)]
    expect([...items].sort(HELD_ORDER.expiry).map((item) => item.id)).toEqual(['next', 'later', 'kept'])
    expect(sum(items)).toBe(12)
  })
})
