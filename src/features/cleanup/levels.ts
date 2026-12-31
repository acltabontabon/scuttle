import type { Candidate, Category, Totals } from '@/lib/types'

/**
 * The three answers there are to "can this go?".
 *
 * They are the core's: it decides which requests may move something, and this
 * only gives that decision its name on screen.
 */
export type Level = 'recommended' | 'review' | 'protected'

export const LEVELS: readonly Level[] = ['recommended', 'review', 'protected']

export function levelOf(candidate: Candidate): Level {
  if (candidate.risk === 'protected') return 'protected'
  switch (candidate.assessment.eligibility) {
    case 'suggested':
      return 'recommended'
    case 'blocked':
      return 'protected'
    default:
      return 'review'
  }
}

export const LEVEL_NAME: Record<Level, string> = {
  recommended: 'Recommended',
  review: 'Review',
  protected: 'Protected',
}

/** What each level promises, and what it does not. */
export const LEVEL_MEANING: Record<Level, string> = {
  recommended: 'Strong evidence that it is not needed, and little to lose if it is.',
  review: 'Possibly unnecessary. Look at it before you decide.',
  protected: 'Listed so that you know it is there. Scuttle will not move it.',
}

/**
 * May it be part of a hand-picked batch? Part of an application never is: that
 * is moved, if at all, one at a time from its own details.
 */
export function canPick(candidate: Candidate): boolean {
  return levelOf(candidate) !== 'protected' && candidate.assessment.eligibility !== 'explicit_only'
}

/**
 * Nothing speaks for it being unnecessary: it is large, old or unfamiliar, and
 * only its owner can tell. What the core recognised, and can say the price of,
 * is never that, and neither is something that is there more than once.
 */
export function onlyNoticed(candidate: Candidate): boolean {
  return (
    levelOf(candidate) === 'review' &&
    candidate.recommended_action === 'inspect_only' &&
    candidate.details.cleanup === null &&
    candidate.category !== 'copies'
  )
}

/** What could be freed: recommended and up for review, never counted twice. */
export function potential(totals: Totals): number {
  return totals.recommended.bytes + totals.review.bytes
}

/** Kinds that can also be sorted into folders instead of cleaned up. */
export function organizable(category: Category | undefined): category is 'screenshots' | 'installers' {
  return category === 'screenshots' || category === 'installers'
}
