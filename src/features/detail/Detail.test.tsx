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

describe('the page of one finding', () => {
  it('offers to keep it, to say nothing about it, and to leave its project alone', async () => {
    const page = await open(get('b1'))
    expect(choices(page)).toEqual([])
    await press('Keep')
    expect(choices(page)).toEqual([
      'Keep it, unless something about it changes',
      'Never mention this again',
      'Never mention anything in silakbo',
      'Never look for this kind of thing',
    ])
    await press('Keep it, unless something about it changes')
    expect(store.keep).toHaveBeenCalledWith([get('b1')])
    await press('Never mention anything in silakbo')
    expect(store.ignore).toHaveBeenCalledWith(get('b1'), 'origin')
    expect(store.quarantine).not.toHaveBeenCalled()
  })

  it('starts afresh for every opening, whichever way the last one ended', async () => {
    const page = await open(get('b1'))
    await press('Keep')
    await open(get('b2'))
    expect(choices(page)).toEqual([])
    await press('Keep')
    await open(null)
    await open(get('b2'))
    expect(choices(page)).toEqual([])
    expect(control('Keep').getAttribute('aria-expanded')).toBe('false')
  })

  it('leaves the choices first on Escape, then the page', async () => {
    const page = await open(get('b1'))
    await press('Keep')
    await key('Escape')
    expect(choices(page)).toEqual([])
    expect(store.openDetail).not.toHaveBeenCalled()
    await key('Escape')
    expect(store.openDetail).toHaveBeenCalledWith(null)
  })

  it('cannot put away what is protected', async () => {
    await open(get('t2'))
    expect((control('Put in the Drawer…') as HTMLButtonElement).disabled).toBe(true)
  })
})
