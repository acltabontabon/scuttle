import { atLeast, bytes, count } from '@/lib/format'
import type { Phase, ScanSummary, Totals } from '@/lib/types'

/**
 * What is said about a scan.
 *
 * Every line stands for a phase the core reported, so it is always true. When
 * the core stops saying where it is, the line stops changing.
 */
export function phaseLine(phase: Phase): string {
  switch (phase.phase) {
    case 'preparing':
      return 'Checking what is installed'
    case 'rummaging':
      return `Scanning ${phase.area}`
    case 'examining':
    case 'considering':
      return phase.note
    case 'finished':
      return 'Finishing'
  }
}

/** How a scan ended: what it came to, and never more than it saw. */
export function outcomeLine(summary: ScanSummary | null, cancelled: boolean): string {
  if (cancelled) return 'Scan stopped. What it had found by then is listed; the rest was not looked at.'
  const found = summary?.candidates_found ?? 0
  if (found === 0) return 'Scan finished. Nothing worth cleaning up was found.'
  return `Scan finished with ${count(found, 'finding')}.`
}

/** What there is to do about the last results. */
export function standingLine(totals: Totals): string {
  const { recommended, review } = totals
  if (recommended.count === 0 && review.count === 0) return 'Nothing to clean up.'
  if (recommended.count === 0) return 'Nothing is recommended. Some things are worth a look.'
  if (review.count === 0) return 'All of it is recommended for cleanup.'
  return `${atLeast(recommended.bytes, recommended.at_least)} is recommended: it can be made again or nothing uses it any more. ${bytes(review.bytes)}${review.at_least ? ' or more' : ''} needs your decision.`
}
