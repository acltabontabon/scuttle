import { useEffect } from 'react'

import { Button, IconButton } from '@/components/ui'
import { Cleanup } from '@/features/cleanup/Cleanup'
import { Detail } from '@/features/detail/Detail'
import { Developer } from '@/features/developer/Developer'
import { History } from '@/features/history/History'
import { MoveSummary } from '@/features/move/MoveSummary'
import { Review } from '@/features/move/Review'
import { Organization, OrganizationHistory } from '@/features/organization/Organization'
import { Overview } from '@/features/overview/Overview'
import { Quarantine } from '@/features/quarantine/Quarantine'
import { Removal } from '@/features/quarantine/Removal'
import { Settings } from '@/features/settings/Settings'
import { Storage } from '@/features/storage/Storage'
import { UpdatePanel } from '@/features/updates/UpdateChip'
import { useUpdates } from '@/features/updates/UpdateProvider'
import { Icon } from '@/visuals/Icon'

import { useShortcuts } from './shortcuts'
import { Sidebar } from './Sidebar'
import { useStore, type View } from './store'

import styles from './App.module.css'

export function App() {
  const store = useStore()
  const { settings, view, detail, note, dismissNote } = store
  const { panelOpen } = useUpdates()
  useShortcuts(store)
  useLook(settings?.appearance, settings?.reduced_motion === true)

  return (
    <div className={styles.shell}>
      <Sidebar />
      <div className={styles.stage} data-aside={detail ? '' : undefined}>
        <main>
          <Shown view={view} />
        </main>
        <Detail />
      </div>

      {store.moveDetailsOpen && <MoveSummary />}
      {panelOpen && <UpdatePanel />}
      <Review />
      <Removal />

      {store.quitting ? (
        <div className={styles.note} role="status">
          <p>
            Finishing before Scuttle quits. It stops at the next file and records what has moved;
            all of that can be restored next time.
          </p>
        </div>
      ) : (
        note && (
          <div className={styles.note} role="status" key={note.id}>
            {note.tone === 'warn' && <Icon name="warning" />}
            <p>{note.text}</p>
            {note.actions?.map((action) => (
              <Button
                key={action.label}
                onClick={() => {
                  dismissNote()
                  action.run()
                }}
              >
                {action.label}
              </Button>
            ))}
            <IconButton icon="close" label="Dismiss" onClick={dismissNote} />
          </div>
        )
      )}
    </div>
  )
}

function Shown({ view }: { view: View }) {
  switch (view.name) {
    case 'overview':
      return <Overview />
    case 'developer':
      return <Developer key={view.project} {...(view.project ? { project: view.project } : {})} />
    case 'cleanup':
      return (
        <Cleanup
          key={`${view.category ?? ''}:${view.level ?? ''}`}
          {...(view.category ? { category: view.category } : {})}
          {...(view.level ? { level: view.level } : {})}
        />
      )
    case 'quarantine':
      return <Quarantine />
    case 'history':
      return <History />
    case 'storage':
      return <Storage />
    case 'organize':
      return <Organization key={view.kind} {...(view.kind ? { kind: view.kind } : {})} />
    case 'organization_history':
      return <OrganizationHistory />
    case 'settings':
      return <Settings key={view.section} {...(view.section ? { section: view.section } : {})} />
  }
}

/**
 * Theme and motion are put on the document, so that styles do the rest and no
 * component has to know about them. Nothing moves in a window nobody sees:
 * with background mode on, closing it only hides it.
 */
function useLook(appearance: string | undefined, still: boolean) {
  useEffect(() => {
    const root = document.documentElement
    if (appearance === 'light' || appearance === 'dark') root.setAttribute('data-theme', appearance)
    else root.removeAttribute('data-theme')
    if (still) root.setAttribute('data-motion', 'still')
    else root.removeAttribute('data-motion')
    // Everything changes colour at once here, so nothing fades into its own.
    root.setAttribute('data-switching', '')
    void root.offsetWidth
    const done = window.setTimeout(() => root.removeAttribute('data-switching'), 50)
    return () => window.clearTimeout(done)
  }, [appearance, still])

  useEffect(() => {
    const root = document.documentElement
    const apply = () => {
      if (document.visibilityState === 'hidden') root.setAttribute('data-window', 'hidden')
      else root.removeAttribute('data-window')
    }
    apply()
    document.addEventListener('visibilitychange', apply)
    return () => {
      document.removeEventListener('visibilitychange', apply)
      root.removeAttribute('data-window')
    }
  }, [])
}
