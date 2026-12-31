import { useScan, useStore } from '@/app/store'
import { Button, Track } from '@/components/ui'
import { bytes, duration, findingBytes } from '@/lib/format'
import { CATEGORY } from '@/visuals/categories'
import { Icon } from '@/visuals/Icon'

import { phaseLine } from './phrasing'

import styles from './ScanProgress.module.css'

/**
 * A scan while it runs. Nobody can know how much there is to go through, so
 * there are counts and no percentage.
 */
export function ScanProgress() {
  const { cancelScan } = useStore()
  const scan = useScan()
  if (scan.status !== 'running') return null
  const { progress } = scan
  const phase = phaseLine(scan.phase)

  return (
    <section className={styles.panel} aria-label="Scan in progress">
      <div className={styles.head}>
        <div>
          <p className={styles.phase} role="status">
            {phase}
          </p>
          <p className={styles.area}>
            {progress.current_area && !phase.includes(progress.current_area)
              ? progress.current_area
              : 'You can keep using Scuttle while this runs.'}
          </p>
        </div>
        <Button onClick={() => void cancelScan()}>Stop scan</Button>
      </div>
      <Track fraction={null} label="Scanning" text={phase} />
      <dl className={styles.figures}>
        <Figure name="Files inspected" value={progress.files_seen.toLocaleString('en-US')} />
        <Figure name="Projects" value={progress.projects_found.toLocaleString('en-US')} />
        <Figure name="Findings" value={progress.candidates_found.toLocaleString('en-US')} />
        <Figure name="Could be freed so far" value={bytes(progress.reclaimable_bytes)} />
        <Figure name="Elapsed" value={duration(progress.elapsed_ms)} />
      </dl>
      {scan.latest.length > 0 && (
        <ul className={styles.latest} aria-label="Latest findings">
          {scan.latest.map((item) => (
            <li key={item.id}>
              <Icon name={CATEGORY[item.category].icon} size={14} />
              <span>{item.display_name}</span>
              <span>{findingBytes(item)}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

function Figure({ name, value }: { name: string; value: string }) {
  return (
    <div>
      <dt>{name}</dt>
      <dd>{value}</dd>
    </div>
  )
}
