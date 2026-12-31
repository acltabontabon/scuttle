import { useId, type ReactNode } from 'react'

import { useModal } from './useModal'

import styles from './Sheet.module.css'

/**
 * Something that has to be answered before anything else goes on. There are
 * two: what a move will do, and what removing something permanently means.
 */
export function Sheet({
  about,
  title,
  summary,
  alert = false,
  onClose,
  children,
  footer,
}: {
  /** What it is about; another one is another sheet. */
  about: string
  title: string
  summary?: ReactNode
  alert?: boolean
  onClose: () => void
  children: ReactNode
  footer: ReactNode
}) {
  const sheet = useModal<HTMLElement>(about, onClose)
  const id = useId()
  return (
    <>
      <div className={styles.scrim} onClick={onClose} />
      <section
        ref={sheet}
        className={styles.sheet}
        role={alert ? 'alertdialog' : 'dialog'}
        aria-modal="true"
        aria-labelledby={`${id}-title`}
        aria-describedby={summary ? `${id}-summary` : undefined}
      >
        <header className={styles.head}>
          <h2 id={`${id}-title`}>{title}</h2>
          {summary && <p id={`${id}-summary`}>{summary}</p>}
        </header>
        <div className={styles.body}>{children}</div>
        <footer className={styles.foot}>{footer}</footer>
      </section>
    </>
  )
}
