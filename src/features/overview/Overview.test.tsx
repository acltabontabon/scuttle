import { beforeEach, expect, it, vi } from 'vitest'

import { type ScanState, type Store } from '@/app/store'
import { DRIVES, FINDINGS, NO_FINDINGS, SESSIONS } from '@/dev/fixtures'
import { control, press, show } from '@/test/dom'

import { Overview } from './Overview'

const store = {
  findings: FINDINGS, drives: DRIVES, sessions: SESSIONS, scanning: false, moving: false,
  go: vi.fn(), setProfile: vi.fn(), startScan: vi.fn(async () => {}), refreshSessions: vi.fn(async () => true),
}
const open = (over: Partial<Store> = {}, scan?: ScanState) =>
  show(<Overview />, { ...store, ...over } as Partial<Store>, scan)

beforeEach(() => vi.clearAllMocks())

it('keeps what is recommended apart from what needs a decision', async () => {
  const page = await open()
  expect(page.textContent).toContain('90.9 GBor more could be freed')
  expect(page.textContent).toMatch(/44\.7 GB/)
  expect(page.textContent).toMatch(/not counted here/)
})

it('offers what is recommended, and never the deep review, as the way on', async () => {
  await open()
  await press('Review recommendations')
  expect(store.setProfile).toHaveBeenLastCalledWith('recommended')
  expect(store.go).toHaveBeenLastCalledWith({ name: 'cleanup' })
})

it('opens a category with everything the row counted', async () => {
  await open()
  await press(/^Installers and archives/)
  expect(store.setProfile).toHaveBeenLastCalledWith('deep_review')
  expect(store.go).toHaveBeenLastCalledWith({ name: 'cleanup', category: 'installers' })
})

it('has one thing to do before the first scan, and no numbers', async () => {
  const page = await open({ findings: NO_FINDINGS, sessions: [] })
  await press('Scan')
  expect(store.startScan).toHaveBeenCalledOnce()
  expect(page.textContent).not.toContain('could be freed')
  expect(page.textContent).not.toContain('Recent cleanups')
})

it('says when a scan was stopped, and that nothing is complete about it', async () => {
  const page = await open({ findings: { ...FINDINGS, cancelled: true } })
  expect(page.textContent).toMatch(/stopped/i)
  expect((control('Scan again') as HTMLButtonElement).disabled).toBe(false)
})

it('calls space freed only where something was removed', async () => {
  const page = await open()
  const recent = page.querySelector('[aria-label="Recent cleanups"]')!
  const lines = [...recent.querySelectorAll('li')].map((each) => each.textContent)
  expect(lines[0]).not.toContain('freed')
  expect(lines[1]).toContain('3.10 GB freed')
})
