import { act, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { SETTINGS, BACKGROUND_STATUS } from '@/dev/fixtures'
import { StoreContext, type Store, type SettingsChange } from '@/app/store'
import { api } from '@/lib/ipc'
import { Settings } from './Settings'

vi.mock('@/lib/ipc', () => ({ api: {
  suggestedRoots: vi.fn(async () => [{ label: 'Downloads', path: '/home/test/Downloads' }, { label: 'Desktop', path: '/home/test/Desktop' }]),
  developerRoots: vi.fn(async () => ['/home/test/Code', '/home/test/Projects']),
  chooseFolder: vi.fn(async () => '/home/test/Other'), ignored: vi.fn(async () => []),
  about: vi.fn(async () => ({ version: 'test', platform: 'test', quarantine_root: '/drawer' })),
} }))
vi.mock('@/features/updates/UpdateProvider', () => ({ useUpdates: () => ({ snapshot: null }) }))
const saved = vi.fn()
function Fixture({ enabled = true, chosen = {} }: { enabled?: boolean; chosen?: Partial<typeof SETTINGS> }) {
  const [settings, setSettings] = useState({ ...SETTINGS, look_in_projects: enabled, ...chosen })
  const updateSettings = async (change: SettingsChange) => {
    const changes = typeof change === 'function' ? change(settings) : change
    saved(changes); setSettings({ ...settings, ...changes }); return true
  }
  return <StoreContext.Provider value={{ settings, updateSettings, say: vi.fn(), background: BACKGROUND_STATUS } as unknown as Store}>
    <Settings />
  </StoreContext.Provider>
}
let host: HTMLDivElement
let root: Root
beforeEach(() => { Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true }); host = document.createElement('div'); document.body.append(host); root = createRoot(host); saved.mockClear() })
afterEach(async () => { await act(async () => root.unmount()); host.remove() })
async function click(text: string) {
  const button = [...host.querySelectorAll('button')].find((b) => b.textContent?.trim() === text || b.getAttribute('aria-label') === text)
  expect(button).toBeDefined(); await act(async () => button!.click())
}
it('keeps project controls hidden until Scuttle looks in projects', async () => {
  await act(async () => root.render(<Fixture enabled={false} />))
  expect(host.textContent).not.toContain('Project folders')
  await click('Look in my projects')
  expect(saved).toHaveBeenLastCalledWith({ look_in_projects: true })
  expect(host.textContent).toContain('Project folders')
})
it('persists the inactivity choice and adds/removes selected folders', async () => {
  await act(async () => root.render(<Fixture />))
  const group = host.querySelector('[aria-labelledby="Recommend a build once it is unused for-label"]')!
  const thirty = [...group.querySelectorAll('button')].find((b) => b.textContent === '30 days')!
  await act(async () => thirty.click())
  expect(saved).toHaveBeenLastCalledWith({ developer_stale_days: 30 })
  await click('Add project folder')
  expect(api.chooseFolder).toHaveBeenCalled()
  expect(saved).toHaveBeenLastCalledWith({ developer_roots: ['/home/test/Code', '/home/test/Projects', '/home/test/Other'] })
  await act(async () => (host.querySelector('[aria-label="Remove /home/test/Other"]') as HTMLButtonElement).click())
  expect(saved).toHaveBeenLastCalledWith({ developer_roots: ['/home/test/Code', '/home/test/Projects'] })
  await click('Use common folders')
  expect(saved).toHaveBeenLastCalledWith({ developer_roots: [] })
})
it('looks in folders of your own besides the usual ones', async () => {
  await act(async () => root.render(<Fixture />))
  await click('Add another folder')
  // The usual ones stay as they are: an empty list still means all of them.
  expect(saved).toHaveBeenLastCalledWith({ added_roots: ['/home/test/Other'] })
  await click('Remove /home/test/Other')
  expect(saved).toHaveBeenLastCalledWith({ scan_roots: [], added_roots: [] })
})
it('ticks a usual folder instead of listing it twice', async () => {
  await act(async () => root.render(<Fixture chosen={{ scan_roots: ['/home/test/Desktop'] }} />))
  vi.mocked(api.chooseFolder).mockResolvedValueOnce('/home/test/Downloads')
  await click('Add another folder')
  expect(saved).toHaveBeenLastCalledWith({ scan_roots: [] })
  saved.mockClear()
  vi.mocked(api.chooseFolder).mockResolvedValueOnce('/home/test/Downloads')
  await click('Add another folder')
  expect(saved).not.toHaveBeenCalled()
})
it('shows a folder that is no longer a usual one, and lets it go', async () => {
  await act(async () => root.render(<Fixture chosen={{ scan_roots: ['/home/test/Desktop', '/home/test/Steam/steamapps'] }} />))
  await click('Remove /home/test/Steam/steamapps')
  expect(saved).toHaveBeenLastCalledWith({ scan_roots: ['/home/test/Desktop'], added_roots: [] })
})
it('never ends up with nowhere to look', async () => {
  await act(async () => root.render(<Fixture chosen={{ scan_roots: ['/home/test/Steam/steamapps'] }} />))
  await click('Remove /home/test/Steam/steamapps')
  expect(saved).toHaveBeenLastCalledWith({})
})
