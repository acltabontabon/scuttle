import { describe, expect, it } from 'vitest'

import { lastScan, statusLine, type BurrowStatus } from './phrasing'

const NOW = 1_800_000_000

function status(partial: Partial<BurrowStatus> = {}): BurrowStatus {
  return {
    now_unix: NOW,
    has_looked: true,
    last_look_unix: NOW - 3 * 86400,
    found: 12,
    suggested: 3,
    suggested_bytes: 4096,
    drawer_items: 0,
    drawer_bytes: 0,
    needs_attention: 0,
    busy: null,
    reduced_motion: null,
    appearance: 'system',
    ...partial,
  }
}

describe('the line in the tray panel', () => {
  it('puts what needs attention before everything else', () => {
    const line = statusLine(status({ needs_attention: 1, busy: 'scanning' }))
    expect(line).toContain('interrupted')
    expect(statusLine(status({ needs_attention: 3 }))).toContain('3 items')
  })

  it('says what Scuttle is busy with', () => {
    expect(statusLine(status({ busy: 'moving files into quarantine' }))).toBe(
      'Scuttle is moving files into quarantine.',
    )
  })

  it('recommends nothing when the core does not', () => {
    expect(statusLine(status())).toBe('Recommended for cleanup')
    expect(statusLine(status({ suggested: 0 }))).toBe('Nothing is recommended for cleanup.')
    expect(statusLine(status({ suggested: 0, found: 0 }))).toBe('Nothing to clean up.')
    expect(statusLine(status({ has_looked: false }))).toBe('Nothing has been scanned yet.')
  })

  it('never mentions a path or a file name, and stays short', () => {
    for (const s of [status(), status({ found: 0 }), status({ needs_attention: 2 }), status({ has_looked: false })]) {
      expect(statusLine(s)).not.toMatch(/[\\/]|\.\w{2,4}\b/)
      expect(statusLine(s).length).toBeLessThan(70)
    }
  })

  it('reads the last scan roughly', () => {
    expect(lastScan(status())).toBe('3 days ago')
    expect(lastScan(status({ last_look_unix: NOW - 60 }))).toBe('Just now')
    expect(lastScan(status({ has_looked: false }))).toBe('Not yet')
  })
})
