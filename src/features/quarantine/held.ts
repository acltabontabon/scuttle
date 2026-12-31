import type { HeldItem } from '@/lib/types'

/** What is said about things in quarantine, and in which order they are. */

export function sum(items: readonly HeldItem[]): number {
  return items.reduce((total, item) => total + item.size, 0)
}

/**
 * How much time is left, in words.
 *
 * Vague about the moment on purpose: the sweep runs on the application's
 * schedule, so something can sit past its date for as long as Scuttle stays
 * closed. "Removed at next start" is what actually happens.
 */
export function expiryLabel(daysLeft: number): string {
  if (daysLeft === 0) return 'Removed at next start'
  if (daysLeft === 1) return 'In 1 day'
  return `In ${daysLeft} days`
}

/** Only the last couple of days get any emphasis. */
export function expiryState(daysLeft: number): 'expired' | 'soon' | 'fine' {
  if (daysLeft === 0) return 'expired'
  return daysLeft <= 2 ? 'soon' : 'fine'
}

export type HeldOrder = 'date' | 'space' | 'name' | 'expiry'

/** What does not expire comes after everything that does. */
const expires = (item: HeldItem) =>
  item.keep === false ? item.expires_unix : Number.MAX_SAFE_INTEGER

export const HELD_ORDER: Record<HeldOrder, (a: HeldItem, b: HeldItem) => number> = {
  date: (a, b) => b.quarantined_unix - a.quarantined_unix || b.size - a.size,
  space: (a, b) => b.size - a.size,
  name: (a, b) => a.display_name.localeCompare(b.display_name, undefined, { numeric: true }),
  expiry: (a, b) => expires(a) - expires(b) || b.size - a.size,
}

/** Whose it was: the project, application or game it was found in. */
export function ownerOf(item: HeldItem): string | null {
  return item.details?.origin?.name ?? null
}
