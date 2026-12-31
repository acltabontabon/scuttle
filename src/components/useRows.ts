import { useCallback, type KeyboardEvent } from 'react'

/**
 * Walking a list with the arrow keys.
 *
 * Every control in a row stays an ordinary one that Tab reaches. This adds
 * what a long list needs on top: up and down between rows, right and left to
 * open and close them, and Space to tick the row the focus is on.
 *
 * A row is `[data-row]`, and the button that stands for it is `[data-main]`.
 */
export function useRows() {
  return useCallback((event: KeyboardEvent<HTMLElement>) => {
    if (event.metaKey || event.ctrlKey || event.altKey) return
    const at = event.target as HTMLElement
    if (!at.matches('[data-main]')) return
    const rows = [...event.currentTarget.querySelectorAll<HTMLElement>('[data-row] [data-main]')]
    const now = rows.indexOf(at)
    const row = at.closest<HTMLElement>('[data-row]')
    const twist = row?.querySelector<HTMLElement>('[data-twist]')
    const open = twist?.getAttribute('aria-expanded') === 'true'

    const go = (to: number) => {
      const next = rows[Math.max(0, Math.min(rows.length - 1, to))]
      next?.focus({ preventScroll: true })
      next?.closest('[data-row]')?.scrollIntoView?.({ block: 'nearest' })
    }
    switch (event.key) {
      case 'ArrowDown':
        go(now + 1)
        break
      case 'ArrowUp':
        go(now - 1)
        break
      case 'Home':
        go(0)
        break
      case 'End':
        go(rows.length - 1)
        break
      case 'ArrowRight':
        if (!twist || open) return
        twist.click()
        break
      case 'ArrowLeft':
        if (twist && open) twist.click()
        else if (row?.hasAttribute('data-inside')) {
          let up = now
          while (up > 0 && rows[up]!.closest('[data-row]')!.hasAttribute('data-inside')) up -= 1
          go(up)
        } else return
        break
      case ' ': {
        const tick = row?.querySelector<HTMLInputElement>('input[type=checkbox]:not(:disabled)')
        if (!tick) return
        tick.click()
        break
      }
      default:
        return
    }
    event.preventDefault()
  }, [])
}
