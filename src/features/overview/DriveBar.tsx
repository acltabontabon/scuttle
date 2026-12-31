import { bytes } from '@/lib/format'
import type { Drive } from '@/lib/types'

import styles from './Overview.module.css'

/**
 * One drive in a line: what is used, what of that could go, and what is free.
 * What is recommended and what is up for review are drawn apart, because only
 * one of them is Scuttle's to suggest.
 */
export function DriveBar({ drive }: { drive: Drive }) {
  const { recommended, review } = drive.totals
  const used = Math.max(0, drive.total - drive.free)
  // Findings are measured at the scan and the drive now, so they can disagree.
  const recommendedBytes = Math.min(recommended.bytes, used)
  const reviewBytes = Math.min(review.bytes, used - recommendedBytes)
  const rest = used - recommendedBytes - reviewBytes
  const parts = [
    { key: 'used', name: 'Used', bytes: rest },
    { key: 'review', name: 'To review', bytes: reviewBytes },
    { key: 'recommended', name: 'Recommended', bytes: recommendedBytes },
    { key: 'free', name: 'Available', bytes: drive.free },
  ]
  return (
    <li className={styles.drive}>
      <p className={styles.driveLine}>
        <span>{drive.name}</span>
        <span>
          <strong>{bytes(drive.free)}</strong> available of {bytes(drive.total)}
        </span>
      </p>
      <div
        className={styles.bar}
        role="img"
        aria-label={parts
          .filter((part) => part.bytes > 0)
          .map((part) => `${part.name} ${bytes(part.bytes)}`)
          .join(', ')}
      >
        {parts.map(
          (part) =>
            part.bytes > 0 && (
              <span
                key={part.key}
                data-part={part.key}
                style={{ flexGrow: part.bytes }}
                title={`${part.name}: ${bytes(part.bytes)}`}
              />
            ),
        )}
      </div>
      {drive.held > 0 && (
        <p className={styles.held}>{bytes(drive.held)} of what is used is in quarantine.</p>
      )}
    </li>
  )
}
