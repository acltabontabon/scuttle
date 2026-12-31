import { useId, type ReactNode } from 'react'

import type { SettingsChange, Store } from '@/app/store'
import { Button, IconButton, Segmented, Select, Switch, type Option } from '@/components/ui'
import { api } from '@/lib/ipc'
import type { Settings } from '@/lib/types'

import styles from './Settings.module.css'

/** What every section of the settings is given. */
export interface SectionProps {
  settings: Settings
  /** Written straight through; false when it did not land. */
  patch: (changes: SettingsChange) => Promise<boolean>
  say: Store['say']
}

export function Group({
  title,
  about,
  children,
}: {
  title: string
  about?: ReactNode
  children?: ReactNode
}) {
  const id = useId()
  return (
    <section className={styles.group} aria-labelledby={id}>
      <h2 id={id}>{title}</h2>
      {about && <p>{about}</p>}
      {children}
    </section>
  )
}

export function Row({
  label,
  hint,
  off = false,
  children,
}: {
  label: string
  hint?: ReactNode
  off?: boolean
  children?: ReactNode
}) {
  return (
    <div className={styles.row} data-off={off || undefined}>
      <div className={styles.text}>
        <p className={styles.label}>{label}</p>
        {hint && <p className={styles.hint}>{hint}</p>}
      </div>
      {children}
    </div>
  )
}

export function Toggle({
  label,
  hint,
  checked,
  onChange,
  disabled = false,
  disabledHint,
}: {
  label: string
  hint: ReactNode
  checked: boolean
  onChange: (value: boolean) => void
  disabled?: boolean
  /** What it is waiting for. The row stays, so one can see what there is. */
  disabledHint?: string
}) {
  return (
    <Row label={label} hint={disabled && disabledHint ? disabledHint : hint} off={disabled}>
      <Switch label={label} checked={checked} disabled={disabled} onChange={onChange} />
    </Row>
  )
}

/** One of a few. More than three are in a list that opens. */
export function Choice<T extends string | number>({
  label,
  hint,
  options,
  current,
  onPick,
}: {
  label: string
  hint?: ReactNode
  options: readonly Option<T>[]
  current: T
  onPick: (value: T) => void
}) {
  const Picker = options.length > 3 ? Select : Segmented
  return (
    <Row label={label} hint={hint}>
      <Picker label={label} options={options} value={current} onPick={onPick} />
    </Row>
  )
}

/** Folders somebody chose, each with a way to take it off the list. */
export function Folders({
  paths,
  onRemove,
}: {
  paths: readonly string[]
  onRemove: (path: string) => void
}) {
  return paths.map((path) => (
    <li key={path} className={styles.folder}>
      <span className={styles.path} title={path}>
        {path}
      </span>
      <IconButton icon="close" label={`Remove ${path}`} onClick={() => onRemove(path)} />
    </li>
  ))
}

export function AddFolder({
  children,
  onChosen,
  say,
}: {
  children: string
  onChosen: (path: string) => void
  say: Store['say']
}) {
  return (
    <Button
      onClick={() =>
        void api
          .chooseFolder()
          .then((path) => {
            if (path) onChosen(path)
          })
          .catch(() => say('Could not open the folder picker.', { tone: 'warn' }))
      }
    >
      {children}
    </Button>
  )
}
