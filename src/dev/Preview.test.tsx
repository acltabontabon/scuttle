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
  const button = [...host.querySelectorAll('button')].find((element) =>
    element.textContent?.trim() === label || element.getAttribute('aria-label')?.startsWith(label),
  )
  expect(button).toBeDefined()
  await act(async () => button!.click())
}

it('goes from a rummage to a reviewed cleanup without opening a single folder', async () => {
  await act(async () => root.render(<Preview />))
  await click('Rummage')
  const main = host.querySelector('main')!
  expect(main.textContent).toContain('could be freed')
  expect(host.querySelector('nav [aria-current="page"]')?.textContent).toBe('Findings')
  await click('Select 12 recommended')
  expect(main.textContent).toContain('12 things selected')
  await click('Put in the Drawer…')
  const review = host.querySelector('[role="dialog"]')!
  expect(review.textContent).toContain('Before anything moves')
  expect(review.textContent).toContain('Move 12 to the Drawer')
})

it('shows one kind at a time and comes back to all of them', async () => {
  await act(async () => root.render(<Preview />))
  await click('Rummage')
  await click('Screenshots:')
  const main = host.querySelector('main')!
  expect(main.textContent).toContain('1 place shown.')
  await click('Show everything')
  expect(main.textContent).not.toContain('1 place shown.')
})

it('lets the scan help open sample folders and change which ones are included', async () => {
  await act(async () => root.render(<Preview />))
  await click('Rummage')
  await click('What can I do?')
  await click('Review scan folders →')
  expect(host.textContent).not.toContain('Could not load scan folders')
  const downloads = [...host.querySelectorAll('[role="checkbox"]')].find((element) => element.textContent?.includes('Downloads'))!
  expect(downloads.getAttribute('aria-checked')).toBe('true')
  await act(async () => (downloads as HTMLButtonElement).click())
  expect(downloads.getAttribute('aria-checked')).toBe('false')
})
