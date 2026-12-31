import { useState } from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'

import { StoreContext, type Store } from '@/app/store'
import { EMPTY_FINDINGS, FINDINGS, NO_FINDINGS } from '@/dev/fixtures'
import { control, press, show } from '@/test/dom'

import { Cleanup } from './Cleanup'

const store = {
  findings: FINDINGS,
  scoped: FINDINGS,
  profile: 'deep_review' as Store['profile'],
  setProfile: vi.fn(),
  detail: null,
  scanning: false,
  move: { snapshot: null, pending: false },
  moving: false,
  go: vi.fn(),
  startScan: vi.fn(async () => {}),
  cleanRecommended: vi.fn(async () => {}),
  quarantineMany: vi.fn(async (_ids: string[]) => {}),
  quarantine: vi.fn(async () => {}),
  keep: vi.fn(async () => {}),
  reveal: vi.fn(async () => {}),
  openDetail: vi.fn(),
}

type Asked = Parameters<typeof Cleanup>[0] & { over?: Partial<Store> }

/** The page, with a store that remembers what was ticked. */
function Page({ over, ...asked }: Asked) {
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set())
  return (
    <StoreContext.Provider value={{ ...store, picked, setPicked, ...over } as unknown as Store}>
      <Cleanup {...asked} />
    </StoreContext.Provider>
  )
}
const open = (asked: Asked = {}) => show(<Page {...asked} />, {})

const ticks = (page: HTMLElement) =>
  [...page.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')]
const tick = (name: string) => control(`Select ${name}`) as HTMLInputElement
const asked = () => store.quarantineMany.mock.calls.at(-1)![0]

beforeEach(() => {
  vi.clearAllMocks()
  localStorage.clear()
})

describe('the list', () => {
  it('says how much is recommended and how much needs a decision, with nothing ticked', async () => {
    const page = await open()
    expect(page.textContent).toMatch(/GB recommended · at least .* GB to review/)
    expect(ticks(page).some((each) => each.checked)).toBe(false)
    expect(page.querySelector('[aria-label="Selected"]')).toBeNull()
  })

  it('does not pass an incomplete scan off as a complete one', async () => {
    const page = await open()
    expect(page.textContent).toContain('The last scan was not complete.')
    expect(page.textContent).toContain('Archive is not there right now')
    await open({ over: { findings: { ...FINDINGS, incomplete: [] } } })
    expect(page.textContent).not.toContain('was not complete')
  })

  it('does not call a project recommended when only part of it is', async () => {
    const page = await open()
    const row = (name: string) =>
      [...page.querySelectorAll('[data-row]')].find((each) => each.textContent?.startsWith(name))!
    expect(row('silakbo').textContent).toContain('Mixed')
    expect(row('kwento-web').textContent).toContain('Recommended')
  })

  it('hides what is protected until asked, and says that it does', async () => {
    const page = await open()
    expect(page.textContent).toMatch(/protected items are not listed/)
    expect(page.textContent).not.toContain('saves and mods')
    await press('Show')
    await press('Open Cyberpunk 2077')
    expect(page.textContent).toContain('Saves and mods')
    expect(page.textContent).toContain('and cannot be moved')
  })

  it('hands what is recommended to the review, and only that', async () => {
    await open()
    await press('Review recommended…')
    expect(store.cleanRecommended).toHaveBeenCalledOnce()
    expect(store.quarantineMany).not.toHaveBeenCalled()
  })

  it('starts with what matches when somebody came for one category', async () => {
    const page = await open({ category: 'screenshots' })
    expect((control('Category') as HTMLSelectElement).value).toBe('screenshots')
    expect(page.textContent).not.toContain('silakbo')
    await press('Organize instead')
    expect(store.go).toHaveBeenCalledWith({ name: 'organize', kind: 'screenshots' })
  })
})

describe('ticking', () => {
  it('takes only what is recommended when a whole project is ticked, and shows it as part', async () => {
    const page = await open()
    await press('Select silakbo')
    expect(page.textContent).toContain('3 items selected')
    // Two things in it are not selected, so it is not all of it.
    expect(tick('silakbo').checked).toBe(false)
    expect(tick('silakbo').indeterminate).toBe(true)
    await press('Review and move…')
    expect([...asked()].sort()).toEqual(['b2', 'b3', 'b4'])
    await press('Select silakbo')
    expect(page.textContent).not.toMatch(/\d items? selected/)
  })

  it('takes everything recommended at once, and nothing else', async () => {
    await open()
    await press('Select recommended')
    await press('Review and move…')
    const suggested = FINDINGS.groups
      .flatMap((group) => group.items)
      .filter((item) => item.assessment.eligibility === 'suggested')
      .map((item) => item.id)
    expect([...asked()].sort()).toEqual(suggested.sort())
  })

  it('shows what goes along with something, and counts it once', async () => {
    const page = await open()
    await press('Open silakbo')
    await press('Select Debug build')
    const inside = tick('Old incremental debug caches')
    expect(inside.checked && inside.disabled).toBe(true)
    expect(page.textContent).toContain('1 item selected · 41.2 GB')
    await press('Review and move…')
    expect(asked()).toEqual(['b1'])
  })

  it('takes a run with shift, through the rows that are open', async () => {
    const page = await open()
    await press('Open silakbo')
    await press('Select Debug output from another Rust version')
    await press('Select Finished release installers', { shiftKey: true })
    expect(page.textContent).toContain('4 items selected')
  })

  it('offers no way to tick what is protected', async () => {
    const page = await open({ level: 'protected' })
    expect(ticks(page).length).toBeGreaterThan(0)
    expect(ticks(page).every((each) => each.disabled)).toBe(true)
  })
})

it('holds the button still while something moves, and offers to stop it', async () => {
  const page = await open({ over: { moving: true } })
  expect(page.textContent).not.toContain('Review recommended')
  expect(control('Stop')).toBeTruthy()
})

it('offers the first scan, and does not pretend there is a result before it', async () => {
  const page = await open({ over: { findings: NO_FINDINGS, scoped: NO_FINDINGS } })
  expect(page.textContent).toContain('Nothing scanned yet')
  await press('Scan')
  expect(store.startScan).toHaveBeenCalledOnce()
})

it('offers nothing to clean when there is nothing', async () => {
  const page = await open({ over: { findings: EMPTY_FINDINGS, scoped: EMPTY_FINDINGS } })
  expect(page.textContent).toContain('Nothing to clean up')
  expect(page.querySelector('[aria-label="Recommended"]')).toBeNull()
})

it('points to what is left when only the profile is empty', async () => {
  await open({ over: { scoped: EMPTY_FINDINGS, profile: 'recommended' } })
  await press('Open deep review')
  expect(store.setProfile).toHaveBeenCalledWith('deep_review')
})
