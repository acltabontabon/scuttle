import { describe, expect, it } from 'vitest'

import { SESSIONS } from '@/dev/fixtures'

import { about, byDay, fate, freed, headline, moved, origin } from './sessions'

const [quarantine, removal, restore, automatic] = SESSIONS as [
  (typeof SESSIONS)[number], (typeof SESSIONS)[number], (typeof SESSIONS)[number], (typeof SESSIONS)[number],
]

describe('what a session says about space', () => {
  it('calls space freed only when something was removed', () => {
    expect(freed(quarantine)).toBeNull()
    expect(moved(quarantine)).toBe(quarantine.bytes)
    expect(freed(restore)).toBeNull()
    expect(freed(removal)).toBe(removal.bytes)
    expect(moved(removal)).toBeNull()
  })

  it('says so when nothing came of it', () => {
    expect(headline({ ...quarantine, items: 0 })).toBe('Nothing could be moved')
    expect(headline({ ...restore, items: 0 })).toBe('Nothing could be restored')
  })

  it('tells what expired from what somebody removed', () => {
    expect(headline(removal)).toBe('Permanently removed 1 item')
    expect(headline(automatic)).toContain('had run out')
  })
})

it('says who asked for it', () => {
  expect(SESSIONS.map(origin)).toEqual(['Recommended', 'App', 'Command line', 'Automatic'])
})

it('names a few projects, counts many, and never hides what went wrong', () => {
  expect(about(quarantine)).toBe('silakbo, silakbo-fix-audio · 1 item skipped')
  expect(about({ ...quarantine, projects: ['a', 'b', 'c', 'd', 'e'], skipped: 0, failed: 2 })).toBe(
    'a, b and 3 more projects · 2 items failed',
  )
})

it('says where a thing is now, not only what was done to it', () => {
  const [entry] = quarantine.entries
  expect(fate(entry!)).toBe('in quarantine')
  expect(fate({ ...entry!, held: false })).toBe('no longer in quarantine')
  expect(fate({ ...entry!, action: 'remove', outcome: 'partly removed' })).toBe('partly removed')
})

it('puts sessions under the day they were on', () => {
  const now = new Date(2026, 5, 10, 0, 30).getTime()
  const at = (date: Date) => ({ ...restore, started_unix: date.getTime() / 1000 })
  const days = byDay(
    [at(new Date(2026, 5, 10, 0, 5)), at(new Date(2026, 5, 9, 23, 55)), at(new Date(2026, 5, 9, 8))],
    now,
  )
  expect(days.map(({ day, sessions }) => [day, sessions.length])).toEqual([['Today', 1], ['Yesterday', 2]])
})
