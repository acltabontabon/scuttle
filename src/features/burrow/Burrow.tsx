import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useCallback, useEffect, useRef, useState, type Ref } from 'react'

import { Button } from '@/components/ui'
import { bytes, count } from '@/lib/format'
import { Mark } from '@/visuals/Mark'

import { lastScan, statusLine, type BurrowStatus } from './phrasing'

import styles from './Burrow.module.css'

export type Action = 'open' | 'drawer' | 'rummage' | 'settings' | 'quit' | 'close'

/** Hand a choice to the core. Nothing here moves a file. */
function act(action: Action) {
  void invoke('burrow_act', { action }).catch(() => undefined)
}

/**
 * The panel behind the tray icon: where things stand, and the ways onward.
 * Opening it starts nothing. Every button hands over to the window or quits.
 */
export function Burrow() {
  const [status, setStatus] = useState<BurrowStatus | null>(null)
  const [failed, setFailed] = useState(false)
  const firstButton = useRef<HTMLButtonElement>(null)

  const refresh = useCallback(async () => {
    try {
      const next = await invoke<BurrowStatus>('burrow_status')
      setStatus(next)
      setFailed(false)
      applyLook(next)
    } catch {
      setStatus(null)
      setFailed(true)
    }
    firstButton.current?.focus()
  }, [])

  useEffect(() => {
    let off: (() => void) | undefined
    let stopped = false
    // It is shown and hidden, not made anew, so opening it is what asks.
    void listen('scuttle://burrow-opened', () => void refresh()).then((unlisten) => {
      if (stopped) unlisten()
      else off = unlisten
    })
    const first = window.setTimeout(() => void refresh(), 0)
    return () => {
      stopped = true
      off?.()
      window.clearTimeout(first)
    }
  }, [refresh])

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') act('close')
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  return <BurrowView status={status} failed={failed} onAct={act} firstButton={firstButton} />
}

/** What it shows, given the facts; the workbench shows every state of it. */
export function BurrowView({
  status,
  failed = false,
  onAct,
  firstButton,
}: {
  status: BurrowStatus | null
  failed?: boolean
  onAct: (action: Action) => void
  firstButton?: Ref<HTMLButtonElement>
}) {
  const busy = status?.busy ?? null
  const figure = status && status.suggested > 0 && !busy && status.needs_attention === 0

  return (
    <main className={styles.panel} aria-label="Scuttle">
      <div className={styles.head}>
        <Mark size={16} />
        Scuttle
      </div>
      <div>
        {figure && <p className={styles.figure}>{bytes(status.suggested_bytes)}</p>}
        <p className={styles.line} role="status">
          {status
            ? statusLine(status)
            : failed
              ? 'Scuttle could not read its own data. Open it for details.'
              : 'Loading…'}
        </p>
      </div>

      {status && (
        <dl className={styles.facts}>
          <dt>Last scan</dt>
          <dd>{lastScan(status)}</dd>
          {status.has_looked && (
            <>
              <dt>Findings</dt>
              <dd>
                {status.found.toLocaleString('en-US')}
                {status.suggested > 0 && `, ${status.suggested.toLocaleString('en-US')} recommended`}
              </dd>
            </>
          )}
          <dt>In quarantine</dt>
          <dd>
            {status.drawer_items > 0
              ? `${count(status.drawer_items, 'item')}, ${bytes(status.drawer_bytes)}`
              : 'Nothing'}
          </dd>
        </dl>
      )}

      <div className={styles.actions}>
        <Button ref={firstButton ?? null} kind="primary" onClick={() => onAct('open')}>
          Open Scuttle
        </Button>
        <div>
          <Button
            disabled={busy !== null}
            title={busy ? `Scuttle is ${busy}.` : 'Opens Scuttle and starts a scan'}
            onClick={() => onAct('rummage')}
          >
            Scan
          </Button>
          <Button onClick={() => onAct('drawer')}>Quarantine</Button>
        </div>
        <div>
          <Button kind="plain" onClick={() => onAct('settings')}>
            Settings
          </Button>
          <Button kind="plain" onClick={() => onAct('quit')}>
            Quit
          </Button>
        </div>
      </div>
    </main>
  )
}

/** The same theme and motion as the window. */
function applyLook(status: BurrowStatus) {
  const root = document.documentElement
  if (status.appearance === 'light' || status.appearance === 'dark') {
    root.setAttribute('data-theme', status.appearance)
  } else {
    root.removeAttribute('data-theme')
  }
  if (status.reduced_motion === true) root.setAttribute('data-motion', 'still')
  else root.removeAttribute('data-motion')
}
