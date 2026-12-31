import { useEffect, useRef } from 'react'

import styles from './Tick.module.css'

/** A real checkbox, drawn by hand. */
export function Tick({
  checked,
  some = false,
  disabled,
  label,
  title,
  onClick,
}: {
  checked: boolean
  /** Some of what it stands for is ticked, and not all. */
  some?: boolean
  disabled: boolean
  label: string
  title?: string | undefined
  onClick: (event: React.MouseEvent<HTMLInputElement>) => void
}) {
  const box = useRef<HTMLInputElement>(null)
  useEffect(() => {
    if (box.current) box.current.indeterminate = some
  }, [some])
  return (
    <input
      ref={box}
      type="checkbox"
      className={styles.tick}
      checked={checked}
      disabled={disabled}
      aria-label={label}
      title={title}
      onChange={() => undefined}
      onClick={onClick}
    />
  )
}
