import { act } from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'

import { REVIEW_SCENES } from '@/dev/fixtures'
import { show } from '@/test/dom'

import { useShortcuts } from './shortcuts'
import type { Store } from './store'

const system = vi.hoisted(() => ({ name: 'macos' }))
vi.mock('@/lib/platform', () => ({ platform: () => system.name }))

const store = {
  go: vi.fn(), startScan: vi.fn(async () => {}), cancelScan: vi.fn(async () => {}), reveal: vi.fn(async () => {}),
  scanning: false, moving: false, detail: null, review: null, removal: null,
}
const select = vi.fn()

function Page({ over = {}, blocked = false }: { over?: Partial<Store>; blocked?: boolean }) {
  useShortcuts({ ...store, ...over } as unknown as Store)
  return (
    <>
      <input data-search aria-label="Search" />
      <button type="button" data-select-recommended disabled={blocked} onClick={select} />
    </>
  )
}

/** Whether Scuttle took the key for itself. */
async function hit(key: string, how: KeyboardEventInit = {}): Promise<boolean> {
  const event = new KeyboardEvent('keydown', {
    key, code: `Key${key.toUpperCase()}`, metaKey: system.name === 'macos',
    ctrlKey: system.name !== 'macos', bubbles: true, cancelable: true, ...how,
  })
  await act(async () => { document.body.dispatchEvent(event) })
  return event.defaultPrevented
}

beforeEach(() => {
  vi.clearAllMocks()
  system.name = 'macos'
})

describe.each(['macos', 'windows'])('the keyboard on %s', (name) => {
  beforeEach(() => { system.name = name })

  it('goes to the pages in the order they are listed', async () => {
    await show(<Page />, {})
    for (const n of ['1', '2', '3', '4', '5']) expect(await hit(n)).toBe(true)
    expect(store.go.mock.calls.map(([view]) => (view as { name: string }).name)).toEqual([
      'overview', 'developer', 'cleanup', 'quarantine', 'history',
    ])
    expect(await hit('6')).toBe(false)
  })

  it('scans, stops, searches and selects', async () => {
    await show(<Page />, {})
    await hit('r')
    expect(store.startScan).toHaveBeenCalledOnce()
    await hit('f')
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Search')
    await hit('a', { shiftKey: true })
    expect(select).toHaveBeenCalledOnce()
    // Nothing to stop: the key stays with whoever else wants it.
    expect(await hit('.')).toBe(false)
    await show(<Page over={{ scanning: true }} />, {})
    await hit('.')
    expect(store.cancelScan).toHaveBeenCalledOnce()
  })
})

it('leaves ordinary typing and text editing alone', async () => {
  await show(<Page />, {})
  expect(await hit('r', { metaKey: false })).toBe(false)
  for (const key of ['a', 'c', 'v', 'x', 'z']) expect(await hit(key)).toBe(false)
  expect(store.startScan).not.toHaveBeenCalled()
})

it('never starts a second scan, but still keeps the page from being reloaded', async () => {
  await show(<Page over={{ scanning: true }} />, {})
  expect(await hit('r')).toBe(true)
  await show(<Page over={{ moving: true }} />, {})
  expect(await hit('r')).toBe(true)
  expect(store.startScan).not.toHaveBeenCalled()
})

it('presses nothing that could not be pressed, and nothing behind a question', async () => {
  await show(<Page blocked />, {})
  await hit('a', { shiftKey: true })
  await show(<Page over={{ review: { request: { kind: 'selection', ids: [] }, plan: REVIEW_SCENES[0]!.plan } }} />, {})
  await hit('a', { shiftKey: true })
  await hit('3')
  expect(select).not.toHaveBeenCalled()
  expect(store.go).not.toHaveBeenCalled()
})
