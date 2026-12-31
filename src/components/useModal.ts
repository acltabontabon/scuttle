import { useEffect, useRef } from 'react'

const FOCUSABLE =
  'button:not([disabled]), [href], input:not([disabled]), select, textarea, summary, [tabindex]:not([tabindex="-1"])'

/** Open dialogs, innermost last. Only that one listens to the keyboard. */
const stack: symbol[] = []

/**
 * What a dialog owes whoever opened it: focus goes in, stays in while it is
 * open, and returns to where it came from; Escape closes it. A dialog that
 * announces `aria-modal` and then lets Tab wander into the greyed-out page
 * behind it is worse than one that does not announce it.
 *
 * `key` names what the dialog is about, and is null while it is closed. A new
 * name is a new dialog. Focus starts on whatever carries `data-autofocus`.
 */
export function useModal<T extends HTMLElement>(key: string | null, close: () => void) {
  const sheet = useRef<T>(null)
  const leave = useRef(close)
  useEffect(() => {
    leave.current = close
  })

  useEffect(() => {
    if (key === null) return
    const me = Symbol(key)
    stack.push(me)
    const returnTo = document.activeElement as HTMLElement | null
    const inside = () => [...(sheet.current?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])]
    const start = sheet.current?.querySelector<HTMLElement>('[data-autofocus]') ?? inside()[0]
    start?.focus()

    const onKey = (event: KeyboardEvent) => {
      if (stack.at(-1) !== me) return
      if (event.key === 'Escape') {
        event.stopPropagation()
        leave.current()
        return
      }
      if (event.key !== 'Tab') return
      const all = inside()
      if (all.length === 0) return
      const at = all.indexOf(document.activeElement as HTMLElement)
      const next = event.shiftKey ? (at <= 0 ? all.length - 1 : null) : at === all.length - 1 || at < 0 ? 0 : null
      if (next !== null) {
        event.preventDefault()
        all[next]!.focus()
      }
    }
    window.addEventListener('keydown', onKey, true)
    return () => {
      window.removeEventListener('keydown', onKey, true)
      stack.splice(stack.indexOf(me), 1)
      returnTo?.focus?.()
    }
  }, [key])

  return sheet
}
