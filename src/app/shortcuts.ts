import { useEffect, useRef } from 'react'

import { platform } from '@/lib/platform'

import type { Store, View } from './store'

/**
 * The keyboard. None of these is taken from the system or from ordinary text
 * editing. Settings lists them from here, so the list cannot be wrong.
 */
const mac = () => platform() === 'macos'

const PAGE_KEYS: readonly View[] = [
  { name: 'overview' },
  { name: 'developer' },
  { name: 'cleanup' },
  { name: 'quarantine' },
  { name: 'history' },
]

export interface Shortcut {
  keys: string
  does: string
}

export function shortcuts(): Shortcut[] {
  const cmd = mac() ? '⌘' : 'Ctrl+'
  const shift = mac() ? '⇧' : 'Shift+'
  return [
    { keys: `${cmd}R`, does: 'Start a scan' },
    { keys: `${cmd}.`, does: 'Stop the scan' },
    { keys: `${cmd}F`, does: 'Search the page' },
    { keys: `${cmd}${shift}A`, does: 'Select everything recommended' },
    { keys: mac() ? '⌘↩' : 'Ctrl+Enter', does: 'Review the selection' },
    {
      keys: mac() ? '⌥⌘R' : 'Shift+Alt+R',
      does: mac() ? 'Show the opened item in Finder' : 'Show the opened item in File Explorer',
    },
    { keys: `${cmd}1 – ${cmd}5`, does: 'Go to a page' },
    { keys: `${cmd},`, does: 'Open settings' },
    { keys: '↑ ↓', does: 'Move through a list' },
    { keys: 'Space', does: 'Select the row' },
    { keys: '← →', does: 'Close or open the row' },
    { keys: 'Esc', does: 'Close what is open' },
  ]
}

/** Press what is on the page, as long as it could be pressed with the mouse. */
function pressed(selector: string): boolean {
  const button = document.querySelector<HTMLButtonElement>(`${selector}:not(:disabled)`)
  button?.click()
  return button !== null
}

export function useShortcuts(store: Store) {
  const now = useRef(store)
  useEffect(() => {
    now.current = store
  })
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const { go, startScan, cancelScan, scanning, moving, detail, reveal, review, removal } =
        now.current
      const main = mac() ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey
      const name = event.key.toLowerCase()

      const show = mac()
        ? main && event.altKey && event.code === 'KeyR'
        : event.shiftKey && event.altKey && !main && event.code === 'KeyR'
      if (!main && !show) return

      // The webview would load the page anew and lose whatever is going on.
      if (name === 'r' || event.code === 'KeyR') event.preventDefault()
      // A question on screen is answered before anything else happens.
      if (review || removal) return

      if (show) {
        if (detail) void reveal(detail)
        return
      }
      if (event.altKey) return
      const done = (() => {
        if (event.shiftKey) return name === 'a' && pressed('[data-select-recommended]')
        const page = PAGE_KEYS[Number(event.key) - 1]
        if (page) {
          go(page)
          return true
        }
        switch (name) {
          case 'r':
            if (!scanning && !moving) {
              go({ name: 'overview' })
              void startScan()
            }
            return true
          case '.':
            if (scanning) void cancelScan()
            return scanning
          case 'f': {
            const field = document.querySelector<HTMLInputElement>('[data-search]')
            field?.focus()
            field?.select()
            return true
          }
          case 'enter':
            return pressed('[data-review-selected]')
          case ',':
            go({ name: 'settings' })
            return true
          default:
            return false
        }
      })()
      if (done) event.preventDefault()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])
}

