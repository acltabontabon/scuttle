import { useState } from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'

import type { Store, View } from '@/app/store'
import { EMPTY_FINDINGS, FINDINGS } from '@/dev/fixtures'
import { control, press, show } from '@/test/dom'

import { Findings } from './Findings'

const store = {
  findings: FINDINGS,
  drawer: null,
  scan: { status: 'idle', summary: null } as unknown as Store['scan'],
  move: { snapshot: null, pending: false, detailsOpen: false },
  moving: false,
  go: vi.fn(),
  rummage: vi.fn(async () => {}),
  refreshFindings: vi.fn(async () => true),
  cleanRecommended: vi.fn(async () => {}),
  quarantineMany: vi.fn(async (_ids: string[]) => {}),
  keep: vi.fn(async () => {}),
  ignore: vi.fn(async () => {}),
  reveal: vi.fn(async () => {}),
  openDetail: vi.fn(),
}

function Page({ start = { name: 'findings' } }: { start?: View }) {
  const [view, setView] = useState(start)
  store.go.mockImplementation((next: View) => setView(next))
  return view.name === 'findings' ? <Findings category={view.category} level={view.level} /> : null
}

const ticks = (page: HTMLElement) =>
  [...page.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')]
const row = (page: HTMLElement, name: string) =>
  [...page.querySelectorAll('li')].find((li) => li.textContent?.startsWith(name))!

beforeEach(() => vi.clearAllMocks())

describe('the first look', () => {
  it('says how much, how sure and what it is, with nothing ticked', async () => {
    const page = await show(<Page />, store)
    expect(page.textContent).toContain('could be freed')
    expect(control(/^Recommended/).textContent).toContain('12 things')
    expect(control(/^Review/).textContent).toContain('10 things')
    expect(control(/^Protected/).textContent).toContain('2 things')
    expect(ticks(page).some((tick) => tick.checked)).toBe(false)
    expect(page.textContent).not.toContain('selected')
  })

  it('does not pass an incomplete scan off as a complete one', async () => {
    const page = await show(<Page />, store)
    expect(page.textContent).toContain('Not a complete look.')
    expect(page.textContent).toContain('Archive is not there right now')
    await show(<Page />, { ...store, findings: { ...FINDINGS, incomplete: [] } })
    expect(page.textContent).not.toContain('Not a complete look.')
  })

  it('opens the first place and leaves the others closed', async () => {
    const page = await show(<Page />, store)
    expect(page.querySelectorAll('section[data-open]').length).toBe(1)
    expect(page.querySelector('section[data-open]')!.getAttribute('aria-label')).toBe('silakbo')
  })

  it('hands what is recommended to the review, and only that', async () => {
    await show(<Page />, store)
    await press(/^Clean up what’s recommended/)
    expect(store.cleanRecommended).toHaveBeenCalledOnce()
    await press(/^Clean up 3 recommended/)
    expect(store.quarantineMany).toHaveBeenCalledWith(['b2', 'b4', 'b3'])
  })
})

describe('ticking', () => {
  it('takes only what is recommended when a whole place is ticked', async () => {
    const page = await show(<Page />, store)
    await press(/^Select what is recommended in silakbo/)
    expect(page.textContent).toContain('3 things selected')
    await press('Put in the Drawer…')
    expect(store.quarantineMany).toHaveBeenCalledWith(['b2', 'b4', 'b3'])
    await press(/^Select what is recommended in silakbo/)
    expect(page.textContent).not.toContain('selected')
  })

  it('takes everything recommended at once, and nothing else', async () => {
    const page = await show(<Page />, store)
    await press('Select 12 recommended')
    expect(page.textContent).toContain('12 things selected')
    await press('Put in the Drawer…')
    const [asked] = store.quarantineMany.mock.calls[0]!
    const suggested = FINDINGS.groups
      .flatMap((group) => group.items)
      .filter((item) => item.assessment.eligibility === 'suggested')
      .map((item) => item.id)
    expect([...asked].sort()).toEqual(suggested.sort())
  })

  it('shows what goes along with something, and counts it once', async () => {
    const page = await show(<Page />, store)
    await press(/^Select Debug build/)
    const inside = row(page, 'Old incremental debug caches')
    expect(inside.textContent).toContain('Included above.')
    const tick = inside.querySelector('input')!
    expect(tick.checked && tick.disabled).toBe(true)
    expect(page.textContent).toContain('1 thing selected')
    await press('Put in the Drawer…')
    expect(store.quarantineMany).toHaveBeenCalledWith(['b1'])
  })

  it('takes a run with shift, through the rows that are open', async () => {
    const page = await show(<Page />, store)
    await press(/^Select Debug output from another/)
    await press(/^Select Finished release installers/, { shiftKey: true })
    expect(page.textContent).toContain('4 things selected')
  })

  it('offers no way to tick what is protected', async () => {
    const page = await show(<Page start={{ name: 'findings', level: 'protected' }} />, store)
    expect(page.textContent).toContain('There are saved games and mods in here.')
    await press(/^silakbo-fix-audio/)
    expect(page.textContent).toContain('never removes a worktree')
    expect(ticks(page).length).toBeGreaterThan(0)
    expect(ticks(page).every((tick) => tick.disabled)).toBe(true)
    expect(page.querySelector('[aria-label^="Select what is recommended"]')).toBeNull()
  })

  it('keeps a selection through narrowing, and still names all of it', async () => {
    const page = await show(<Page />, store)
    await press('Select 12 recommended')
    await press(/^Game development:/)
    expect(page.textContent).toContain('12 things selected')
    expect(page.textContent).toContain('1 place shown.')
    await press('Show everything')
    expect(page.textContent).not.toContain('shown.')
    expect(page.textContent).toContain('12 things selected')
  })
})

describe('deciding about a whole project', () => {
  it('keeps or ignores it, and shows where it is', async () => {
    await show(<Page />, store)
    const silakbo = FINDINGS.groups[0]!
    await press('Keep all 5')
    expect(store.keep).toHaveBeenCalledWith(silakbo.items)
    await press('Ignore this project')
    expect(store.ignore).toHaveBeenCalledWith(silakbo.items[0], 'origin')
    await press(/^Show in /)
    expect(store.reveal).toHaveBeenCalledWith(silakbo.items[0], true)
  })
})

it('holds everything still while something moves', async () => {
  const page = await show(<Page />, { ...store, moving: true })
  expect(ticks(page).every((tick) => tick.disabled)).toBe(true)
  expect((control(/^Clean up what’s recommended/) as HTMLButtonElement).disabled).toBe(true)
})

it('offers nothing to clean when there is nothing', async () => {
  const page = await show(<Page />, {
    ...store,
    findings: { ...EMPTY_FINDINGS, hiccups: { ...EMPTY_FINDINGS.hiccups, permission_denied: 0, vanished: 0 } },
  })
  expect(page.textContent).not.toContain('recommended')
})
