import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { api } from '@/lib/ipc'
import { Organization, OrganizationHistory } from './Organization'
import type { OrganizationBatch, OrganizationInventory, OrganizationPlan } from './types'

const go = vi.fn()
const refreshFindings = vi.fn(async () => true)
vi.mock('@/app/store', () => ({ useStore: () => ({ go, refreshFindings, findings: null }) }))
vi.mock('@/lib/ipc', () => ({ api: {
  organizationInventory: vi.fn(), organizationPreference: vi.fn(), chooseOrganizationDestination: vi.fn(),
  planOrganization: vi.fn(), startOrganization: vi.fn(), undoOrganization: vi.fn(), organizationStatus: vi.fn(),
  organizationHistory: vi.fn(), cancelOrganization: vi.fn(), organizationThumbnail: vi.fn(async () => 'data:image/png;base64,cHJldmlldw=='), revealOrganization: vi.fn(),
} }))
const inventory: OrganizationInventory = { partial: false, skipped_locations: 0, items: [
  { id: 'shot', kind: 'screenshots', root: '/Desktop', path: '/Desktop/Screenshot.png', identity: { size: 5 } },
  { id: 'installer', kind: 'installers', root: '/Downloads', path: '/Downloads/AppSetup.dmg', identity: { size: 600000 } },
] }
const preference = { destination: { id: 'dest', path: '/Pictures/Screenshots' }, grouping: 'month' as const }
const plan: OrganizationPlan = { id: 'plan', kind: 'screenshots', preference, items: [{ opportunity: inventory.items[0]!, destination: '/Pictures/Screenshots/2026-10/Screenshot.png', note: null, cross_volume: false }] }
const batch: OrganizationBatch = { id: 'batch', created_unix: 1, kind: 'screenshots', preference, running: false, undoing: false, revision: 1, error: null, items: [{ file: plan.items[0]!, status: 'moved', note: null }] }
let host: HTMLDivElement
let root: Root
beforeEach(() => {
  vi.clearAllMocks(); Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  host = document.createElement('div'); document.body.append(host); root = createRoot(host)
  vi.mocked(api.organizationInventory).mockResolvedValue(inventory)
  vi.mocked(api.organizationPreference).mockResolvedValue(preference)
  vi.mocked(api.planOrganization).mockResolvedValue(plan)
  vi.mocked(api.startOrganization).mockResolvedValue(batch)
  vi.mocked(api.organizationHistory).mockResolvedValue([batch])
  vi.mocked(api.undoOrganization).mockResolvedValue({ ...batch, undoing: true, revision: 2, items: [{ ...batch.items[0]!, status: 'undone' }] })
})
afterEach(async () => { await act(async () => root.unmount()); host.remove(); vi.useRealTimers() })
async function click(label: string) {
  const button = [...host.querySelectorAll('button')].find((b) => b.textContent?.trim() === label)
  expect(button, label).toBeDefined(); await act(async () => button!.click())
}
it('keeps past moves within reach, and moves nothing by being opened', async () => {
  await act(async () => root.render(<Organization />))
  expect(host.textContent).toContain('This frees no space')
  await click('Past moves')
  expect(go).toHaveBeenCalledWith({ name: 'organization_history' })
  expect(api.startOrganization).not.toHaveBeenCalled()
})
it('shows thumbnails and exact paths, and moves only after explicit review and confirmation', async () => {
  await act(async () => root.render(<Organization kind="screenshots" />))
  expect(host.querySelector('img')?.getAttribute('alt')).toBe('Preview of Screenshot.png')
  expect(api.planOrganization).not.toHaveBeenCalled(); expect(api.startOrganization).not.toHaveBeenCalled()
  await click('Review move…')
  expect(api.planOrganization).toHaveBeenCalledWith('screenshots', ['shot'], 'dest', 'month')
  expect(host.textContent).toContain('/Pictures/Screenshots/2026-10/Screenshot.png')
  expect(host.querySelector('[class*=lead]')).toBe(document.activeElement)
  expect(api.startOrganization).not.toHaveBeenCalled()
  await click('Move 1 screenshot'); expect(api.startOrganization).toHaveBeenCalledWith('plan')
  expect(host.textContent).toContain('1 screenshot moved'); expect(host.textContent).not.toContain('reclaimed')
})
it('changing folder invalidates the review and uses the registered destination id', async () => {
  vi.mocked(api.chooseOrganizationDestination).mockResolvedValue({ id: 'custom', path: '/Pictures/Collected' })
  await act(async () => root.render(<Organization kind="screenshots" />)); await click('Review move…'); await click('Change folder')
  expect(host.textContent).not.toContain('Move 1 screenshot'); expect(host.textContent).toContain('/Pictures/Collected')
  await click('Review move…'); expect(api.planOrganization).toHaveBeenLastCalledWith('screenshots', ['shot'], 'custom', 'month')
})
it('selection changes invalidate a plan and prevent an empty move', async () => {
  await act(async () => root.render(<Organization kind="screenshots" />)); await click('Review move…')
  const checkbox = host.querySelector('input[aria-label="Organize Screenshot.png"]') as HTMLInputElement
  await act(async () => checkbox.click())
  expect(host.textContent).not.toContain('Move 1 screenshot')
  expect([...host.querySelectorAll('button')].find((b) => b.textContent === 'Review move…')?.disabled).toBe(true)
})
it('history survives a new screen and provides undo and per-file outcomes', async () => {
  await act(async () => root.render(<OrganizationHistory />))
  expect(host.textContent).toContain('1 screenshot moved'); await click('Undo')
  expect(api.undoOrganization).toHaveBeenCalledWith('batch'); expect(host.textContent).toContain('1 file moved back')
  expect(host.textContent).toContain('/Desktop/Screenshot.png')
})
it('reports a failed plan without enabling execution', async () => {
  vi.mocked(api.planOrganization).mockRejectedValue({ message: 'Destination unavailable.' })
  await act(async () => root.render(<Organization kind="screenshots" />)); await click('Review move…')
  expect(host.querySelector('[role="alert"]')?.textContent).toBe('Destination unavailable.')
  expect(api.startOrganization).not.toHaveBeenCalled()
})
it('allows choosing a destination when the default is protected or unavailable', async () => {
  vi.mocked(api.organizationPreference).mockRejectedValue({ message: 'Choose another folder.' })
  vi.mocked(api.chooseOrganizationDestination).mockResolvedValue({ id: 'custom', path: '/Pictures/Collected' })
  await act(async () => root.render(<Organization kind="screenshots" />)); await click('Choose another folder')
  await click('Review move…'); expect(api.planOrganization).toHaveBeenCalledWith('screenshots', ['shot'], 'custom', 'month')
})
it('polls running jobs and presents partial results without claiming every file moved', async () => {
  vi.useFakeTimers()
  vi.mocked(api.organizationHistory).mockResolvedValue([{ ...batch, running: true, revision: 1 }])
  vi.mocked(api.organizationStatus).mockResolvedValue({ ...batch, revision: 3, items: [{ ...batch.items[0]!, status: 'failed', note: 'Another file now occupies the destination.' }] })
  await act(async () => root.render(<OrganizationHistory />))
  expect(host.textContent).toContain('Moving files…')
  await act(async () => { await vi.advanceTimersByTimeAsync(300) })
  expect(host.textContent).toContain('0 screenshots moved'); expect(host.textContent).toContain('1 left in place'); expect(host.textContent).toContain('Another file now occupies')
  expect(refreshFindings).toHaveBeenCalled()
})

it('does not offer a retry after every selected file moved', async () => {
  await act(async () => root.render(<OrganizationHistory />))
  expect(host.textContent).not.toContain('Review the remaining files')
})
it('lets a partial result return to selection without leaving the screen', async () => {
  vi.mocked(api.startOrganization).mockResolvedValue({ ...batch, items: [{ ...batch.items[0]!, status: 'failed', note: 'Permission denied.' }] })
  await act(async () => root.render(<Organization kind="screenshots" />)); await click('Review move…'); await click('Move 1 screenshot')
  await click('Review the remaining files')
  expect(host.textContent).toContain('Review move…')
  expect(api.organizationInventory).toHaveBeenCalledTimes(2)
})
