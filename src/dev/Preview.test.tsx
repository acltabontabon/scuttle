import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { Preview } from './Preview'
import { installPreviewApi } from './preview-api'

let host: HTMLDivElement
let root: Root
let restoreApi: () => unknown
beforeEach(() => {
  restoreApi = installPreviewApi()
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
})
afterEach(async () => { await act(async () => root.unmount()); host.remove(); restoreApi() })

async function click(label: string) {
  const button = [...host.querySelectorAll<HTMLElement>('button, input')].find((element) =>
    element.textContent?.trim() === label || element.getAttribute('aria-label') === label,
  )
  expect(button).toBeDefined()
  await act(async () => button!.click())
}

const page = () => host.querySelector('main')!
async function start() {
  await act(async () => root.render(<Preview />))
}

it('goes from what was found to a reviewed cleanup without opening a single row', async () => {
  await start()
  expect(page().textContent).toContain('could be freed')
  await click('Review recommendations')
  expect(host.querySelector('nav [aria-current="page"]')?.textContent).toContain('Cleanup')
  await click('Select recommended')
  expect(page().textContent).toContain('15 items selected')
  await click('Review and move…')
  const review = host.querySelector('[role="dialog"]')!
  expect(review.textContent).toContain('Move 15 to quarantine')
  expect(review.textContent).toContain('Nothing is deleted')
})

it('keeps one selection across the developer page and cleanup', async () => {
  await start()
  await click('Developer')
  await click('Select silakbo')
  expect(page().textContent).toContain('3 items selected')
  await click('Cleanup')
  expect(page().textContent).toContain('3 items selected')
})

it('opens what an agent left without choosing any of it', async () => {
  await start()
  await click('Developer')
  await click('AI agents2')
  expect(page().textContent).toContain('Codex')
  expect(page().querySelector('[aria-label="Selected"]')).toBeNull()
})

it('lets the scan notice open the folders and change which ones are included', async () => {
  await start()
  await click('What can I do?')
  await click('Scan settings')
  const downloads = [...host.querySelectorAll('label')].find((each) => each.textContent?.includes('Downloads'))!.querySelector('input')!
  expect(downloads.checked).toBe(true)
  await act(async () => downloads.click())
  expect(downloads.checked).toBe(false)
})
