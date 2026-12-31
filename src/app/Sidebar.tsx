import { Track } from '@/components/ui'
import { chipText, MoveLine, MoveTrack } from '@/features/move/MoveStatus'
import { phaseLine } from '@/features/scan/phrasing'
import { UpdateChip } from '@/features/updates/UpdateChip'
import { platform } from '@/lib/platform'
import { Icon, type IconName } from '@/visuals/Icon'
import { Mark } from '@/visuals/Mark'

import { useScan, useStore, type View } from './store'

import styles from './App.module.css'

interface Place {
  view: View
  label: string
  icon: IconName
  /** Other views that belong under it. */
  also?: View['name'][]
}

const PLACES: Place[] = [
  { view: { name: 'overview' }, label: 'Overview', icon: 'overview' },
  { view: { name: 'developer' }, label: 'Developer', icon: 'developer' },
  { view: { name: 'cleanup' }, label: 'Cleanup', icon: 'cleanup' },
  { view: { name: 'quarantine' }, label: 'Quarantine', icon: 'quarantine' },
  { view: { name: 'history' }, label: 'History', icon: 'history' },
]

const MORE: Place[] = [
  { view: { name: 'storage' }, label: 'Storage', icon: 'storage' },
  {
    view: { name: 'organize' },
    label: 'Organize files',
    icon: 'organize',
    also: ['organization_history'],
  },
]

const SETTINGS: Place = { view: { name: 'settings' }, label: 'Settings', icon: 'settings' }

export function Sidebar() {
  const { held } = useStore()
  const os = platform()
  return (
    <div className={styles.sidebar} data-platform={os}>
      <div className={styles.top} data-tauri-drag-region />
      <div className={styles.brand} data-tauri-drag-region>
        <Mark size={18} />
        Scuttle
      </div>
      <nav className={styles.nav} aria-label="Pages">
        {PLACES.map((place) => (
          <Item
            key={place.label}
            place={place}
            count={place.view.name === 'quarantine' ? held?.items.length : undefined}
          />
        ))}
        <p className={styles.also}>Tools</p>
        {MORE.map((place) => (
          <Item key={place.label} place={place} />
        ))}
        <div className={styles.foot}>
          <Scanning />
          <Moving />
          <UpdateChip />
          <Item place={SETTINGS} />
        </div>
      </nav>
    </div>
  )
}

function Item({ place, count }: { place: Place; count?: number | undefined }) {
  const { view, go } = useStore()
  const here = view.name === place.view.name || place.also?.includes(view.name)
  return (
    <button type="button" aria-current={here ? 'page' : undefined} onClick={() => go(place.view)}>
      <Icon name={place.icon} />
      {place.label}
      {count !== undefined && count > 0 && (
        <span className={styles.count}>
          {count.toLocaleString('en-US')}
          <span className="visually-hidden"> items</span>
        </span>
      )}
    </button>
  )
}

/** The scan, on every page but the one that shows it in full. */
function Scanning() {
  const { view, go } = useStore()
  const scan = useScan()
  if (scan.status !== 'running' || view.name === 'overview') return null
  return (
    <button
      type="button"
      className={styles.status}
      aria-label="Scan in progress. Show it"
      onClick={() => go({ name: 'overview' })}
    >
      <span>
        <span>{phaseLine(scan.phase)}</span>
      </span>
      <Track fraction={null} label="Scanning" />
    </button>
  )
}

/** A move while it runs, and afterwards if it left something to look at. */
function Moving() {
  const { move, moving, view, moveDetailsOpen, setMoveDetailsOpen } = useStore()
  const { snapshot } = move
  const left = snapshot && !moving ? chipText(snapshot) : null
  // The bar at the foot of these two shows it already.
  const shown = moving && !['developer', 'cleanup'].includes(view.name)
  if (!shown && left === null) return null
  return (
    <button
      type="button"
      className={styles.status}
      aria-expanded={moveDetailsOpen}
      aria-haspopup="dialog"
      onClick={() => setMoveDetailsOpen(!moveDetailsOpen)}
    >
      <span>
        <span>{left !== null ? 'Last cleanup' : <MoveLine snapshot={snapshot} />}</span>
        {left !== null && <span>{left}</span>}
      </span>
      {left === null && <MoveTrack snapshot={snapshot} />}
    </button>
  )
}
