import { describe, expect, it } from 'vitest'

import type { ScanSummary, Tally, Totals } from '@/lib/types'

import { outcomeLine, phaseLine, standingLine } from './phrasing'

const summary = (candidates_found: number) => ({ candidates_found }) as ScanSummary
const none: Tally = { count: 0, bytes: 0, at_least: false }
const some = (gb: number, at_least = false): Tally => ({ count: 2, bytes: gb * 1024 ** 3, at_least })
const totals = (over: Partial<Totals>): Totals => ({
  recommended: none,
  review: none,
  noticed: none,
  protected: none,
  ...over,
})

describe('phaseLine', () => {
  it('describes the work the core actually reported', () => {
    expect(phaseLine({ phase: 'rummaging', area: 'Downloads' })).toBe('Scanning Downloads')
    expect(phaseLine({ phase: 'examining', note: 'Looking for copies' })).toBe('Looking for copies')
    expect(phaseLine({ phase: 'finished' })).toBe('Finishing')
  })
})

describe('what is said about a scan', () => {
  it('says nothing was found without inventing a problem', () => {
    expect(outcomeLine(summary(0), false)).toBe(
      'Scan finished. Nothing worth cleaning up was found.',
    )
    expect(standingLine(totals({ noticed: some(4) }))).toBe('Nothing to clean up.')
  })

  it('never shouts, never counts problems, never uses fear', () => {
    const everything = [
      outcomeLine(summary(0), false),
      outcomeLine(summary(1), false),
      outcomeLine(summary(40), true),
      outcomeLine(null, false),
      phaseLine({ phase: 'preparing' }),
      phaseLine({ phase: 'rummaging', area: 'Downloads' }),
      standingLine(totals({ recommended: some(1), review: some(2) })),
    ].join(' ')
    expect(everything).not.toMatch(/!/)
    expect(everything).not.toMatch(
      /\b(problem|problems|critical|warning|urgent|boost|optimi[sz])/i,
    )
    expect(everything).not.toMatch(/[A-Z]{4,}/)
  })

  it('is honest when it was stopped', () => {
    expect(outcomeLine(summary(5), true)).toMatch(/^Scan stopped/)
    expect(outcomeLine(summary(5), true)).toContain('not looked at')
  })

  it('keeps what is recommended apart from what somebody has to decide', () => {
    const line = standingLine(totals({ recommended: some(3), review: some(5, true) }))
    expect(line).toContain('3.00 GB is recommended')
    expect(line).toContain('5.00 GB or more needs your decision')
    expect(standingLine(totals({ review: some(5) }))).toMatch(/^Nothing is recommended/)
  })
})
