import { act, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach } from 'vitest'

import { ScanContext, StoreContext, type ScanState, type Store } from '@/app/store'

/** Rendering a screen against a hand-made store, and pressing things on it. */

let root: Root | null = null
let host: HTMLElement | null = null

afterEach(async () => {
  await act(async () => root?.unmount())
  host?.remove()
  root = host = null
})

export async function show(
  ui: ReactNode,
  store: Partial<Store>,
  scan?: ScanState,
): Promise<HTMLElement> {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  if (!root || !host) {
    host = document.createElement('div')
    document.body.append(host)
    root = createRoot(host)
  }
  const mounted = root
  const page = <StoreContext.Provider value={store as Store}>{ui}</StoreContext.Provider>
  await act(async () =>
    mounted.render(scan ? <ScanContext.Provider value={scan}>{page}</ScanContext.Provider> : page),
  )
  return host
}

/** The control a person would call by this name. */
export function control(name: string | RegExp): HTMLElement {
  const said = (element: Element) =>
    (element.getAttribute('aria-label') ?? element.textContent ?? '').replace(/\s+/g, ' ').trim()
  const all = [...host!.querySelectorAll<HTMLElement>('button, input, select, summary')]
  const found = all.find((element) =>
    typeof name === 'string' ? said(element) === name : name.test(said(element)),
  )
  if (!found) throw new Error(`Nothing here is called ${name}. There is: ${all.map(said).join(' | ')}`)
  return found
}

export async function press(name: string | RegExp, how: MouseEventInit = {}): Promise<void> {
  const it = control(name)
  await act(async () => {
    it.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ...how }))
  })
}

export async function key(name: string, how: KeyboardEventInit = {}): Promise<void> {
  await act(async () => {
    ;(document.activeElement ?? document.body).dispatchEvent(
      new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...how }),
    )
  })
}
