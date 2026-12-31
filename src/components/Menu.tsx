import { useEffect, useLayoutEffect, useRef, useState } from 'react'

import { Icon, type IconName } from '@/visuals/Icon'

import styles from './ui.module.css'

export interface MenuItem {
  label: string
  icon?: IconName
  tone?: 'danger'
  disabled?: boolean
  run: () => void
}

export interface MenuAt {
  x: number
  y: number
  /** `'line'` draws a separator. */
  items: (MenuItem | 'line')[]
}

/**
 * One menu, for the button that says "more" and for the right mouse button.
 * Arrow keys walk through it, Escape closes it, and whatever had the focus
 * gets it back.
 */
export function Menu({ at, onClose }: { at: MenuAt; onClose: () => void }) {
  const menu = useRef<HTMLDivElement>(null)
  const [place, setPlace] = useState({ left: at.x, top: at.y })
  const close = useRef(onClose)
  useEffect(() => {
    close.current = onClose
  })

  // Never over the edge of the window.
  useLayoutEffect(() => {
    const box = menu.current?.getBoundingClientRect()
    if (!box) return
    setPlace({
      left: Math.max(8, Math.min(at.x, window.innerWidth - box.width - 8)),
      top: at.y + box.height > window.innerHeight - 8 ? Math.max(8, at.y - box.height) : at.y,
    })
  }, [at.x, at.y])

  useEffect(() => {
    const before = document.activeElement as HTMLElement | null
    const buttons = () => [
      ...(menu.current?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? []),
    ]
    buttons()[0]?.focus({ preventScroll: true })
    const onKey = (event: KeyboardEvent) => {
      const all = buttons()
      const now = all.indexOf(document.activeElement as HTMLButtonElement)
      const to = {
        ArrowDown: (now + 1) % all.length,
        ArrowUp: (now - 1 + all.length) % all.length,
        Home: 0,
        End: all.length - 1,
      }[event.key]
      if (to !== undefined) all[to]?.focus()
      else if (event.key === 'Escape' || event.key === 'Tab') close.current()
      else return
      event.preventDefault()
      event.stopPropagation()
    }
    const away = (event: Event) => {
      if (!menu.current?.contains(event.target as Node)) close.current()
    }
    const gone = () => close.current()
    window.addEventListener('keydown', onKey, true)
    window.addEventListener('mousedown', away, true)
    window.addEventListener('scroll', away, true)
    window.addEventListener('blur', gone)
    return () => {
      window.removeEventListener('keydown', onKey, true)
      window.removeEventListener('mousedown', away, true)
      window.removeEventListener('scroll', away, true)
      window.removeEventListener('blur', gone)
      before?.focus?.({ preventScroll: true })
    }
  }, [])

  return (
    <div ref={menu} className={styles.menu} role="menu" style={place}>
      {at.items.map((item, index) =>
        item === 'line' ? (
          <hr key={index} />
        ) : (
          <button
            type="button"
            key={item.label}
            role="menuitem"
            disabled={item.disabled}
            data-tone={item.tone}
            onClick={() => {
              onClose()
              item.run()
            }}
          >
            {item.icon && <Icon name={item.icon} size={14} />}
            {item.label}
          </button>
        ),
      )}
    </div>
  )
}
