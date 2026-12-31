/** What the panel behind the tray icon says: facts the core reported, in a line. */

export interface BurrowStatus {
  now_unix: number
  has_looked: boolean
  last_look_unix: number | null
  found: number
  suggested: number
  suggested_bytes: number
  drawer_items: number
  drawer_bytes: number
  needs_attention: number
  busy: string | null
  reduced_motion: boolean | null
  appearance: 'system' | 'light' | 'dark' | string
}

/** The most important thing that is true right now. */
export function statusLine(status: BurrowStatus): string {
  if (status.needs_attention > 0) {
    return status.needs_attention === 1
      ? 'An interrupted move left something in quarantine to look at.'
      : `Interrupted moves left ${status.needs_attention} items in quarantine to look at.`
  }
  if (status.busy) return `Scuttle is ${status.busy}.`
  if (!status.has_looked) return 'Nothing has been scanned yet.'
  if (status.suggested > 0) return 'Recommended for cleanup'
  return status.found > 0 ? 'Nothing is recommended for cleanup.' : 'Nothing to clean up.'
}

/** Rough on purpose: a tray does not need the minute. */
export function lastScan(status: BurrowStatus): string {
  if (!status.has_looked || status.last_look_unix === null) return 'Not yet'
  const ago = status.now_unix - status.last_look_unix
  const hour = 3600
  const day = 24 * hour
  if (ago < 2 * hour) return 'Just now'
  if (ago < day) return 'Today'
  if (ago < 2 * day) return 'Yesterday'
  if (ago < 7 * day) return `${Math.floor(ago / day)} days ago`
  return 'More than a week ago'
}
