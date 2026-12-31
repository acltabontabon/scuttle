import { act, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { BACKGROUND_STATUS, DRIVES, FINDINGS, SETTINGS } from '@/dev/fixtures'
import { StoreContext, type Store, type SettingsChange, type SettingsSection } from '@/app/store'
import { api } from '@/lib/ipc'
import { Settings } from './Settings'

vi.mock('@/lib/ipc', () => ({ api: {
  suggestedRoots: vi.fn(async () => [{ label: 'Downloads', path: '/home/test/Downloads' }, { label: 'Desktop', path: '/home/test/Desktop' }]),
  developerRoots: vi.fn(async () => ['/home/test/Code', '/home/test/Projects']),
  chooseFolder: vi.fn(async () => '/home/test/Other'), ignored: vi.fn(async () => []), stopIgnoring: vi.fn(async () => {}), clearIgnores: vi.fn(async () => {}),
  clearScans: vi.fn(async () => {}), clearHistory: vi.fn(async () => {}), openPage: vi.fn(async () => {}),
  about: vi.fn(async () => ({ version: 'test', platform: 'test', quarantine_root: '/drawer' })),
} }))
vi.mock('@/features/updates/UpdateProvider', () => ({ useUpdates: () => ({ snapshot: null }) }))
const saved = vi.fn()
const refreshFindings = vi.fn(async () => true)
interface Shown { enabled?: boolean; chosen?: Partial<typeof SETTINGS>; section?: SettingsSection }
function Fixture({ enabled = true, chosen = {}, section = 'scanning' }: Shown) {
  const [settings, setSettings] = useState({ ...SETTINGS, look_in_projects: enabled, ...chosen })
  const updateSettings = async (change: SettingsChange) => {
    const changes = typeof change === 'function' ? change(settings) : change
    saved(changes); setSettings({ ...settings, ...changes }); return true
  }
  return <StoreContext.Provider value={{ settings, updateSettings, say: vi.fn(), background: BACKGROUND_STATUS, findings: FINDINGS, drives: DRIVES, sessions: [], scanning: false, moving: false, refreshFindings, refreshDrives: vi.fn(async () => true), refreshSessions: vi.fn(async () => true) } as unknown as Store}>
    <Settings section={section} />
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
  await act(async () => root.render(<Fixture enabled={false} section="developer" />))
  expect(host.textContent).not.toContain('Project folders')
  await click('Scan projects')
  expect(saved).toHaveBeenLastCalledWith({ look_in_projects: true })
  expect(host.textContent).toContain('Project folders')
})
it('persists the inactivity choice and adds/removes selected folders', async () => {
  await act(async () => root.render(<Fixture section="developer" />))
  const group = host.querySelector('[aria-label="Recommend a build once unused for"]')!
  const thirty = [...group.querySelectorAll('button')].find((b) => b.textContent === '30 days')!
  await act(async () => thirty.click())
  expect(saved).toHaveBeenLastCalledWith({ developer_stale_days: 30 })
  await click('Add project folder…')
  expect(api.chooseFolder).toHaveBeenCalled()
  expect(saved).toHaveBeenLastCalledWith({ developer_roots: ['/home/test/Code', '/home/test/Projects', '/home/test/Other'] })
  await act(async () => (host.querySelector('[aria-label="Remove /home/test/Other"]') as HTMLButtonElement).click())
  expect(saved).toHaveBeenLastCalledWith({ developer_roots: ['/home/test/Code', '/home/test/Projects'] })
  await click('Use common folders')
  expect(saved).toHaveBeenLastCalledWith({ developer_roots: [] })
})
it('looks in folders of your own besides the usual ones', async () => {
  await act(async () => root.render(<Fixture />))
  await click('Add folder…')
  // The usual ones stay as they are: an empty list still means all of them.
  expect(saved).toHaveBeenLastCalledWith({ added_roots: ['/home/test/Other'] })
  await click('Remove /home/test/Other')
  expect(saved).toHaveBeenLastCalledWith({ scan_roots: [], added_roots: [] })
})
it('ticks a usual folder instead of listing it twice', async () => {
  await act(async () => root.render(<Fixture chosen={{ scan_roots: ['/home/test/Desktop'] }} />))
  vi.mocked(api.chooseFolder).mockResolvedValueOnce('/home/test/Downloads')
  await click('Add folder…')
  expect(saved).toHaveBeenLastCalledWith({ scan_roots: [] })
  saved.mockClear()
  vi.mocked(api.chooseFolder).mockResolvedValueOnce('/home/test/Downloads')
  await click('Add folder…')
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
it('opens one section at a time, and any of them', async () => {
  await act(async () => root.render(<Fixture section="general" />))
  expect(host.textContent).toContain('Startup and background')
  for (const [label, shows] of [
    ['Scanning', 'Locations'], ['Developer', 'Dependency caches'], ['Cleanup', 'Custom profile'],
    ['Privacy', 'Local data'], ['About', 'Apache License 2.0'],
  ] as const) {
    await click(label)
    expect(host.textContent).toContain(shows)
  }
  expect(host.textContent).not.toContain('Startup and background')
})
it('narrows the custom profile, and never to nothing', async () => {
  await act(async () => root.render(<Fixture section="cleanup" />))
  const box = (name: string) => [...host.querySelectorAll('label')].find((each) => each.textContent === name)!.querySelector('input')!
  const scope = () => (saved.mock.calls.at(-1)![0] as { custom_profile: typeof SETTINGS.custom_profile }).custom_profile
  await act(async () => box('Games').click())
  expect(scope().drives).toEqual(['home', 'Studio'])
  await act(async () => box('Studio').click())
  expect(scope().drives).toEqual(['home'])
  // An empty list means every drive, so the last one cannot be taken away.
  expect(box('Macintosh HD').disabled).toBe(true)
  await act(async () => box('silakbo').click())
  expect(scope().without_projects).toEqual(['/Users/sam/Code/silakbo'])
  await click('Include everything')
  expect(scope()).toEqual({ categories: [], drives: [], projects: [], without_projects: [] })
})
it('takes back what was excluded', async () => {
  vi.mocked(api.ignored).mockResolvedValueOnce([{ kind: 'path', value: '/x', label: '/x' }])
  await act(async () => root.render(<Fixture section="privacy" />))
  await click('Take back /x')
  expect(api.stopIgnoring).toHaveBeenCalledWith('path', '/x')
  expect(host.textContent).toContain('Nothing is kept or excluded.')
})
it('asks before it forgets the last scan', async () => {
  await act(async () => root.render(<Fixture section="privacy" />))
  await click('Clear…')
  expect(api.clearScans).not.toHaveBeenCalled()
  await click('Clear')
  expect(api.clearScans).toHaveBeenCalledOnce()
  expect(api.clearHistory).not.toHaveBeenCalled()
})
it('names a page to open and never an address', async () => {
  await act(async () => root.render(<Fixture section="about" />))
  await click('Open website in the browser')
  expect(api.openPage).toHaveBeenCalledWith('website')
})
