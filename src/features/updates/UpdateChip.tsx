import { useEffect, useRef } from 'react'

import app from '@/app/App.module.css'
import { Button, Notice, Track } from '@/components/ui'
import type { UpdateSnapshot } from '@/lib/types'

import { installedLine, LATER } from './phrasing'
import { ReleaseNotes } from './ReleaseNotes'
import { useUpdates } from './UpdateProvider'
import { chipFor, describe } from './view'

import styles from './Updates.module.css'

/**
 * A line in the sidebar when there is something about updating worth knowing,
 * and nothing when there is not. It never covers anything and never asks twice
 * about a version that was put off. Settings has all of it as well.
 */
export function UpdateChip() {
  const { snapshot, panelOpen, setPanelOpen } = useUpdates()
  const chip = useRef<HTMLButtonElement>(null)
  const view = chipFor(snapshot)

  // Whoever uses the keyboard gets back to where they were.
  const wasOpen = useRef(false)
  useEffect(() => {
    if (wasOpen.current && !panelOpen) chip.current?.focus({ preventScroll: true })
    wasOpen.current = panelOpen
  }, [panelOpen])

  // If the line goes away while its panel is open, so does the panel.
  useEffect(() => {
    if (!view && panelOpen) setPanelOpen(false)
  }, [view, panelOpen, setPanelOpen])

  if (!view) return null
  return (
    <button
      ref={chip}
      type="button"
      className={app.status}
      onClick={() => setPanelOpen(!panelOpen)}
      aria-expanded={panelOpen}
      aria-haspopup="dialog"
      aria-label={`${view.text}. Show details`}
    >
      <span>
        <span>{view.text}</span>
      </span>
      {view.mode !== 'done' && (
        <Track label={view.text} fraction={view.mode === 'determinate' ? view.fraction : null} />
      )}
    </button>
  )
}

export function UpdatePanel() {
  const { snapshot, setPanelOpen } = useUpdates()
  const panel = useRef<HTMLDivElement>(null)

  useEffect(() => {
    panel.current?.focus({ preventScroll: true })
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setPanelOpen(false)
    }
    const onPointer = (event: MouseEvent) => {
      const target = event.target as Element
      if (panel.current?.contains(target)) return
      // The line in the sidebar opens and closes it by itself.
      if (target.closest?.('[aria-haspopup="dialog"]')) return
      setPanelOpen(false)
    }
    document.addEventListener('keydown', onKey)
    document.addEventListener('mousedown', onPointer)
    return () => {
      document.removeEventListener('keydown', onKey)
      document.removeEventListener('mousedown', onPointer)
    }
  }, [setPanelOpen])

  if (!snapshot) return null
  return (
    <div ref={panel} className={styles.panel} role="dialog" aria-label="Update Scuttle" tabIndex={-1}>
      <p className={styles.headline}>{describe(snapshot).headline}</p>
      <p className={styles.sub}>
        {installedLine(snapshot.current_version, snapshot.channel)} is installed.
      </p>
      <UpdateDetails snapshot={snapshot} />
    </div>
  )
}

/** Everything there is to say and do about it, here and in Settings. */
export function UpdateDetails({ snapshot }: { snapshot: UpdateSnapshot }) {
  const { act, dismiss } = useUpdates()
  const d = describe(snapshot)
  const waiting = d.stage === 'available' || d.stage === 'ready'
  return (
    <>
      {d.track && (
        <Track
          label={d.headline}
          fraction={d.track.mode === 'determinate' ? d.track.fraction : null}
        />
      )}
      {d.detail && <p className={styles.detail}>{d.detail}</p>}
      {d.info && d.stage !== 'installing' && <ReleaseNotes info={d.info} />}
      {d.notice && <p className={styles.detail}>{d.notice}</p>}
      {d.blocked && <Notice role="status">{d.blocked}</Notice>}
      {d.failure && (
        <Notice tone="warn" role="alert">
          {d.failure}
        </Notice>
      )}
      {(d.action || waiting) && (
        <div className={styles.actions}>
          {d.action && (
            <Button
              {...(waiting ? { kind: 'primary' as const } : {})}
              disabled={d.working}
              onClick={() => void act(d.action!.kind)}
            >
              {d.action.label}
            </Button>
          )}
          {waiting && !snapshot.dismissed && (
            <Button kind="plain" onClick={() => void dismiss()}>
              {LATER}
            </Button>
          )}
        </div>
      )}
    </>
  )
}
