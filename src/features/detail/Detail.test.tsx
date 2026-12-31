import { beforeEach, describe, expect, it, vi } from 'vitest'

import { CANDIDATES } from '@/dev/fixtures'
import type { Candidate } from '@/lib/types'
import { control, key, press, show } from '@/test/dom'

import { Detail } from './Detail'

const store = {
  openDetail: vi.fn(),
  quarantine: vi.fn(async () => {}),
  keep: vi.fn(async () => {}),
  ignore: vi.fn(async () => {}),
  reveal: vi.fn(async () => {}),
  moving: false,
}
const get = (id: string) => CANDIDATES.find((item) => item.id === id)!
const open = (detail: Candidate | null) => show(<Detail />, { ...store, detail })
const choices = (page: HTMLElement) =>
  [...page.querySelectorAll('[role="menuitem"]')].map((item) => item.textContent)

beforeEach(() => vi.clearAllMocks())

describe('the details of one finding', () => {
  it('says why it is listed, what speaks against it, and exactly where it is', async () => {
    const page = await open(get('b1'))
    expect(page.textContent).toContain('Can be made again: Cargo.toml is still there')
    expect(page.textContent).toContain('Reasons to leave it')
    expect(page.textContent).toContain('/Code/silakbo/target/debug')
    expect(page.textContent).toContain('The next debug build compiles everything again')
  })

  it('sets commands as code instead of showing the marks around them', async () => {
    const page = await open(get('k2'))
    expect([...page.querySelectorAll('code')].map((code) => code.textContent)).toEqual([
      'next build',
      'next dev',
    ])
    expect(page.textContent).toContain('The next next build or next dev starts without a cache.')
    expect(page.textContent).not.toContain('`')
  })

  it('leaves a name with a single backtick in it as it is', async () => {
    const item = get('k2')
    const page = await open({ ...item, details: { ...item.details, cost: 'odd`name goes.' } })
    expect(page.textContent).toContain('odd`name goes.')
  })

  it('offers to keep it, to exclude it, and to leave its project alone', async () => {
    const page = await open(get('b1'))
    expect(choices(page)).toEqual([])
    await press('Keep')
    expect(store.keep).toHaveBeenCalledWith([get('b1')])
    await press('Exclude…')
    expect(choices(page)).toEqual([
      'Exclude this from scans',
      'Exclude everything in silakbo',
      'Exclude all of “Developer artifacts”',
    ])
    await press('Exclude everything in silakbo')
    expect(store.ignore).toHaveBeenCalledWith(get('b1'), 'origin')
    expect(choices(page)).toEqual([])
    expect(store.quarantine).not.toHaveBeenCalled()
  })

  it('leaves the choices first on Escape, then the details', async () => {
    const page = await open(get('b1'))
    await press('Exclude…')
    await key('Escape')
    expect(choices(page)).toEqual([])
    expect(store.openDetail).not.toHaveBeenCalled()
    await key('Escape')
    expect(store.openDetail).toHaveBeenCalledWith(null)
  })

  it('does not carry the choices of one finding over to the next', async () => {
    const page = await open(get('b1'))
    await press('Exclude…')
    await open(get('b2'))
    expect(choices(page)).toEqual([])
  })

  it('cannot move what is protected, and says why', async () => {
    const page = await open(get('g3'))
    expect((control('Move to quarantine…') as HTMLButtonElement).disabled).toBe(true)
    expect(page.textContent).toContain('There are saved games and mods in here.')
  })
})
