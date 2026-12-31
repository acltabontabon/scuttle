import { useEffect, useRef, type ButtonHTMLAttributes, type ReactNode, type Ref } from 'react'

import type { Level } from '@/features/cleanup/levels'
import { LEVEL_NAME } from '@/features/cleanup/levels'
import { Icon, type IconName } from '@/visuals/Icon'

import styles from './ui.module.css'

/**
 * The controls every screen is made of. They are the platform's own elements
 * with one coat of paint, so the keyboard, a screen reader and the system's
 * settings all find what they expect.
 */

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  kind?: 'primary' | 'danger' | 'plain'
  icon?: IconName
  ref?: Ref<HTMLButtonElement>
}

export function Button({ kind, icon, children, ...rest }: ButtonProps) {
  return (
    <button type="button" className={styles.button} data-kind={kind} {...rest}>
      {icon && <Icon name={icon} size={14} />}
      {children}
    </button>
  )
}

/** An action inside a sentence, or one that should not shout. */
export function Link({
  tone,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { tone?: 'danger' | 'quiet' }) {
  return <button type="button" className={styles.link} data-tone={tone} {...rest} />
}

export function IconButton({
  icon,
  label,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  icon: IconName
  label: string
  ref?: Ref<HTMLButtonElement>
}) {
  return (
    <button type="button" className={styles.iconButton} aria-label={label} title={label} {...rest}>
      <Icon name={icon} />
    </button>
  )
}

export interface Option<T> {
  value: T
  label: string
  count?: number | undefined
}

/** A few choices, all of them in sight. */
export function Segmented<T extends string | number>({
  label,
  options,
  value,
  onPick,
}: {
  label: string
  options: readonly Option<T>[]
  value: T
  onPick: (value: T) => void
}) {
  return (
    <div className={styles.segmented} role="group" aria-label={label}>
      {options.map((option) => (
        <button
          type="button"
          key={option.value}
          aria-pressed={option.value === value}
          onClick={() => onPick(option.value)}
        >
          {option.label}
          {option.count !== undefined && (
            <span className={styles.count}>{option.count.toLocaleString('en-US')}</span>
          )}
        </button>
      ))}
    </div>
  )
}

export function Select<T extends string | number>({
  label,
  options,
  value,
  onPick,
  disabled = false,
  id,
}: {
  label: string
  options: readonly Option<T>[]
  value: T
  onPick: (value: T) => void
  disabled?: boolean
  id?: string
}) {
  return (
    <span className={styles.select}>
      <select
        id={id}
        aria-label={label}
        value={value}
        disabled={disabled}
        onChange={(event) => {
          const picked = options.find((option) => String(option.value) === event.target.value)
          if (picked) onPick(picked.value)
        }}
      >
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
      <Icon name="down" size={12} />
    </span>
  )
}

/** The one place on a page to type. The shortcut for searching looks for it. */
export function Search({
  label,
  value,
  onChange,
}: {
  label: string
  value: string
  onChange: (value: string) => void
}) {
  const field = useRef<HTMLInputElement>(null)
  return (
    <div className={styles.search}>
      <Icon name="search" size={14} />
      <input
        ref={field}
        type="search"
        data-search
        aria-label={label}
        placeholder={label}
        value={value}
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== 'Escape' || value === '') return
          event.stopPropagation()
          onChange('')
        }}
      />
      {value !== '' && (
        <IconButton
          icon="close"
          label="Clear search"
          onClick={() => {
            onChange('')
            field.current?.focus()
          }}
        />
      )}
    </div>
  )
}

export function Switch({
  label,
  checked,
  disabled = false,
  onChange,
}: {
  label: string
  checked: boolean
  disabled?: boolean
  onChange: (value: boolean) => void
}) {
  return (
    <button
      type="button"
      role="switch"
      className={styles.switch}
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
    />
  )
}

/** A real checkbox. `some`: part of what it stands for is ticked. */
export function Tick({
  checked,
  some = false,
  disabled = false,
  label,
  title,
  onClick,
  ...rest
}: {
  checked: boolean
  some?: boolean
  disabled?: boolean
  label: string
  title?: string | undefined
  onClick: (event: React.MouseEvent<HTMLInputElement>) => void
  /** What ⇧⌘A presses. */
  'data-select-recommended'?: boolean
}) {
  const box = useRef<HTMLInputElement>(null)
  useEffect(() => {
    if (box.current) box.current.indeterminate = some && !checked
  }, [some, checked])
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
      {...rest}
    />
  )
}

export function LevelTag({ level }: { level: Level | 'mixed' }) {
  return (
    <span className={styles.level} data-level={level}>
      {level === 'mixed' ? 'Mixed' : LEVEL_NAME[level]}
    </span>
  )
}

export function Tag({ children }: { children: ReactNode }) {
  return <span className={styles.tag}>{children}</span>
}

/** A sentence from the core, with the commands and names in it set as code. */
export function Prose({ children }: { children: string }) {
  const parts = children.split('`')
  // A backtick without its partner is part of a name, not a mark.
  if (parts.length % 2 === 0) return children
  return parts.map((part, index) =>
    index % 2 === 0 ? (
      part
    ) : (
      <code key={index} className={styles.code}>
        {part}
      </code>
    ),
  )
}

export function Notice({
  tone,
  icon,
  role,
  children,
}: {
  tone?: 'warn' | 'danger'
  icon?: IconName
  role?: 'alert' | 'status'
  children: ReactNode
}) {
  return (
    <div className={styles.notice} data-tone={tone} role={role}>
      <Icon name={icon ?? (tone ? 'warning' : 'info')} size={14} />
      <div>{children}</div>
    </div>
  )
}

/** How far something has come; `null` when nobody can know, and it says so. */
export function Track({
  fraction,
  label,
  text,
  now,
  max,
}: {
  fraction: number | null
  label: string
  text?: string | undefined
  now?: number | undefined
  max?: number | undefined
}) {
  const known = fraction !== null
  return (
    <div
      className={styles.track}
      role="progressbar"
      aria-label={label}
      aria-valuemin={known ? 0 : undefined}
      aria-valuemax={known ? (max ?? 100) : undefined}
      aria-valuenow={known ? (now ?? Math.round(fraction * 100)) : undefined}
      aria-valuetext={text}
      data-unknown={known ? undefined : ''}
    >
      <span style={known ? { transform: `scaleX(${fraction})` } : undefined} />
    </div>
  )
}

/**
 * A page: its name, what can be done on it, and the rest. The head is also
 * what the window is moved by, on systems where Scuttle draws its own.
 */
export function Page({
  title,
  aside,
  actions,
  children,
}: {
  title: string
  aside?: ReactNode
  actions?: ReactNode
  children: ReactNode
}) {
  return (
    <div className={styles.page}>
      <header className={styles.pageHead} data-tauri-drag-region>
        <h1 className={styles.pageTitle} id="page-title">
          {title}
        </h1>
        {aside && <p className={styles.pageAside}>{aside}</p>}
        {actions && <div className={styles.pageActions}>{actions}</div>}
      </header>
      {children}
    </div>
  )
}

export function PageBody({ children, ref }: { children: ReactNode; ref?: Ref<HTMLDivElement> }) {
  return (
    <div className={styles.pageBody} ref={ref}>
      {children}
    </div>
  )
}

/** Nothing here, and what that means. */
export function Empty({
  icon,
  title,
  children,
  actions,
}: {
  icon?: IconName
  title: string
  children?: ReactNode
  actions?: ReactNode
}) {
  return (
    <div className={styles.empty}>
      {icon && <Icon name={icon} size={22} />}
      <h3>{title}</h3>
      {children && <p>{children}</p>}
      {actions && <div>{actions}</div>}
    </div>
  )
}

/** The data for a page did not arrive. Never a blank window. */
export function Unavailable({ what, onRetry }: { what: string; onRetry: () => void }) {
  return (
    <Empty
      icon="warning"
      title={`Could not load ${what}`}
      actions={<Button onClick={onRetry}>Try again</Button>}
    >
      This is Scuttle failing to read its own data. It says nothing about your files.
    </Empty>
  )
}

export function Waiting({ what }: { what: string }) {
  return (
    <div className={styles.empty} role="status">
      <p>{what}</p>
    </div>
  )
}

export function Keys({ children }: { children: ReactNode }) {
  return <kbd className={styles.keys}>{children}</kbd>
}
