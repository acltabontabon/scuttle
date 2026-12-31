import { useState } from 'react'

import { useStore } from '@/app/store'
import { Button, Link, Notice } from '@/components/ui'
import { count } from '@/lib/format'
import { platform } from '@/lib/platform'
import type { HiccupSummary } from '@/lib/types'

import styles from './ScanNotice.module.css'

/** What was not looked at, and what could be done about it. */
export function ScanNotice({
  hiccups,
  incomplete = [],
}: {
  hiccups: HiccupSummary
  incomplete?: readonly string[]
}) {
  const { go, startScan, scanning, moving } = useStore()
  const [open, setOpen] = useState(false)
  const { permission_denied: denied, vanished, unreadable } = hiccups
  const skipped = denied + unreadable + vanished
  if (skipped === 0 && incomplete.length === 0) return null

  return (
    <Notice tone={incomplete.length > 0 ? 'warn' : undefined}>
      <p>
        {incomplete.length > 0 && <strong>The last scan was not complete. </strong>}
        {incomplete.map((what) => `${what}. `).join('')}
        {skipped > 0 && `${count(skipped, 'location')} could not be read. `}
        <Link aria-expanded={open} aria-controls="scan-help" onClick={() => setOpen(!open)}>
          {open ? 'Close' : 'What can I do?'}
        </Link>
      </p>
      {open && (
        <div className={styles.help} id="scan-help">
          <ul>
            {denied > 0 && (
              <li>
                <strong>{count(denied, 'location')} without access.</strong>{' '}
                {platform() === 'macos'
                  ? 'Allow the folders you want scanned in System Settings, under Privacy & Security, Files & Folders, then scan again. Some system folders stay closed to every app.'
                  : 'Check that you can open the folders that are scanned. Some belong to the system or another account; leave those out in Settings.'}
              </li>
            )}
            {vanished > 0 && (
              <li>
                <strong>{count(vanished, 'location')} disappeared during the scan.</strong> Files
                moved or removed while Scuttle was looking. Scan again once things settle.
              </li>
            )}
            {unreadable > 0 && (
              <li>
                <strong>{count(unreadable, 'location')} could not be read.</strong> Check that
                external drives are connected, then scan again.
              </li>
            )}
          </ul>
          {skipped > 0 && <p>Scuttle keeps the number of these, not their paths.</p>}
          <div>
            <Button onClick={() => go({ name: 'settings', section: 'scanning' })}>
              Scan settings
            </Button>
            <Button disabled={scanning || moving} onClick={() => void startScan()}>
              Scan again
            </Button>
          </div>
        </div>
      )}
    </Notice>
  )
}
