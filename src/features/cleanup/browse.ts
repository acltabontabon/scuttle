import type { Candidate, Category, Confidence, Group, Tally, Totals } from '@/lib/types'
import { hasPartialSize, whenish } from '@/lib/format'

import { canPick, levelOf, onlyNoticed, potential, type Level } from './levels'

/**
 * Finding your way around the results, and adding them up.
 *
 * None of this decides anything about a file. It orders, narrows and counts
 * what the core sent, with one rule that matters: something that lies inside
 * something else is never counted a second time.
 */

export type SortOrder = 'space' | 'name' | 'kind' | 'activity' | 'confidence' | 'drive'

export const SORTS: readonly SortOrder[] = [
  'space',
  'name',
  'kind',
  'activity',
  'confidence',
  'drive',
]

export const SORT_NAMES: Record<SortOrder, string> = {
  space: 'Size',
  name: 'Name',
  kind: 'Category',
  activity: 'Last activity',
  confidence: 'Recommendation',
  drive: 'Drive',
}

export interface Narrowing {
  query: string
  sort: SortOrder
  /** The other way round from what is usual for that order. */
  reversed?: boolean | undefined
  category?: Category | undefined
  level?: Level | undefined
  /** Protected things are left out unless somebody asks for them. */
  guarded?: boolean | undefined
}

/** A group as it is shown: only the matching things, and what they come to. */
export interface Shown {
  group: Group
  items: Candidate[]
  totals: Totals
  /** Everything in the group is here, rather than a part of it. */
  whole: boolean
}

const SURE: Record<Confidence, number> = { high: 2, medium: 1, low: 0 }

export type Index = ReadonlyMap<string, Candidate>

export function indexOf(groups: readonly Group[]): Index {
  return new Map(groups.flatMap((group) => group.items.map((item) => [item.id, item] as const)))
}

/** Is something around it, directly or further out, in this set as well? */
export function coveredBy(item: Candidate, has: (id: string) => boolean, index: Index): boolean {
  const seen = new Set<string>()
  for (let at = item.within; at !== null && !seen.has(at); at = index.get(at)?.within ?? null) {
    if (has(at)) return true
    seen.add(at)
  }
  return false
}

/** What these come to, counting nothing twice. */
export function bytesOf(items: readonly Candidate[], index: Index): number {
  const ids = new Set(items.map((item) => item.id))
  return items
    .filter((item) => !coveredBy(item, (id) => ids.has(id), index))
    .reduce((total, item) => total + item.size, 0)
}

/** What the core works out for a group, for a part of one. */
export function totalsOf(items: readonly Candidate[], index: Index): Totals {
  const recommended = items.filter((item) => levelOf(item) === 'recommended')
  const review = items.filter((item) => levelOf(item) === 'review' && !onlyNoticed(item))
  const noticed = items.filter(onlyNoticed)
  const guarded = items.filter((item) => levelOf(item) === 'protected')
  const first = bytesOf(recommended, index)
  const second = bytesOf([...recommended, ...review], index)
  const third = bytesOf([...recommended, ...review, ...noticed], index)
  const tally = (of: readonly Candidate[], bytes: number): Tally => ({
    count: of.length,
    bytes: Math.max(0, bytes),
    at_least: of.some(hasPartialSize),
  })
  return {
    recommended: tally(recommended, first),
    review: tally(review, second - first),
    noticed: tally(noticed, third - second),
    protected: tally(guarded, bytesOf(guarded, index)),
  }
}

/** The one figure worth showing for something. */
export function figure(totals: Totals): { bytes: number; at_least: boolean } {
  if (totals.recommended.count + totals.review.count > 0) {
    return {
      bytes: potential(totals),
      at_least: totals.recommended.at_least || totals.review.at_least,
    }
  }
  return totals.noticed.count > 0 ? totals.noticed : totals.protected
}

export function countOf(totals: Totals): number {
  return (
    totals.recommended.count + totals.review.count + totals.noticed.count + totals.protected.count
  )
}

function matches(group: Group, item: Candidate, needle: string): boolean {
  return [
    group.title,
    item.display_name,
    item.path,
    item.remark ?? '',
    item.associated_app ?? '',
  ].some((text) => text.toLocaleLowerCase().includes(needle))
}

export function browse(groups: readonly Group[], by: Narrowing, index: Index): Shown[] {
  const needle = by.query.trim().toLocaleLowerCase()
  const guarded = by.guarded === true || by.level === 'protected'
  const shown = groups.flatMap((group): Shown[] => {
    const open = group.items.filter((item) => guarded || levelOf(item) !== 'protected')
    const items = open.filter(
      (item) =>
        (by.category === undefined || item.category === by.category) &&
        (by.level === undefined || levelOf(item) === by.level) &&
        (needle === '' || matches(group, item, needle)),
    )
    if (items.length === 0) return []
    // The core's own figures include what was too much to send, so they are
    // used whenever nothing somebody could act on was left out here.
    const whole = items.length === open.length
    const totals = whole
      ? { ...group.totals, protected: guarded ? group.totals.protected : NONE }
      : totalsOf(items, index)
    return [{ group, items, totals, whole }]
  })
  const order = ORDER[by.sort]
  return shown.sort(by.reversed ? (a, b) => order(b, a) : order)
}

const NONE: Tally = { count: 0, bytes: 0, at_least: false }

const byName = (a: Shown, b: Shown) =>
  a.group.title.localeCompare(b.group.title, undefined, { numeric: true })

/** What could be freed comes before what is merely worth knowing about. */
const bySpace = (a: Shown, b: Shown) =>
  potential(b.totals) - potential(a.totals) ||
  b.totals.noticed.bytes - a.totals.noticed.bytes ||
  b.totals.protected.bytes - a.totals.protected.bytes ||
  byName(a, b)

const surest = (shown: Shown) => Math.max(...shown.items.map((item) => SURE[item.confidence]))
const LAST = Number.MAX_SAFE_INTEGER

const ORDER: Record<SortOrder, (a: Shown, b: Shown) => number> = {
  space: bySpace,
  confidence: (a, b) =>
    Number(b.totals.recommended.count > 0) - Number(a.totals.recommended.count > 0) ||
    surest(b) - surest(a) ||
    bySpace(a, b),
  activity: (a, b) =>
    (a.group.last_active_unix ?? LAST) - (b.group.last_active_unix ?? LAST) || bySpace(a, b),
  name: byName,
  kind: (a, b) => a.group.category.localeCompare(b.group.category) || bySpace(a, b),
  // Other drives first: whoever sorts by drive is looking for those.
  drive: (a, b) =>
    Number(a.group.drive === null) - Number(b.group.drive === null) ||
    (a.group.drive ?? '').localeCompare(b.group.drive ?? '') ||
    bySpace(a, b),
}

/** In reading order, with what lies inside something directly below it. */
export function nested(items: readonly Candidate[]): { item: Candidate; depth: number }[] {
  const here = new Set(items.map((item) => item.id))
  const inside = new Map<string, Candidate[]>()
  const top: Candidate[] = []
  for (const item of items) {
    if (item.within !== null && here.has(item.within)) {
      inside.set(item.within, [...(inside.get(item.within) ?? []), item])
    } else {
      top.push(item)
    }
  }
  const out: { item: Candidate; depth: number }[] = []
  const put = (item: Candidate, depth: number) => {
    out.push({ item, depth })
    inside.get(item.id)?.forEach((child) => put(child, depth + 1))
  }
  top.forEach((item) => put(item, 0))
  return out
}

/**
 * What a set of ticks really asks for: only what may be picked, and nothing
 * that is going anyway because it lies inside something else that was picked.
 */
export function chosen(picked: ReadonlySet<string>, index: Index): Candidate[] {
  return [...picked].flatMap((id) => {
    const item = index.get(id)
    if (!item || !canPick(item)) return []
    return coveredBy(item, (other) => picked.has(other), index) ? [] : [item]
  })
}

/**
 * The one observation that decided it, out of everything Scuttle wrote down.
 * The rest is in the details.
 */
const DECIDING: readonly string[] = [
  'ORIGIN_GONE',
  'SUPERSEDED',
  'INTERRUPTED',
  'GAME_NOT_IN_LIBRARY',
  'APPLICATION_NOT_INSTALLED',
  'INSTALLED_APP_SUPERSEDES',
  'NEWER_INSTALLER_PRESENT',
  'EXACT_DUPLICATE',
  'NEAR_DUPLICATE_IMAGE',
  'NOT_WRITTEN_FOR',
  'UNTOUCHED_FOR',
  'LARGE_SIZE',
]

/** Why it is here, in one sentence. For anything not recommended, why not. */
export function because(item: Candidate): string | null {
  const level = levelOf(item)
  if (level === 'protected' && item.assessment.blocked) return item.assessment.blocked
  if (item.remark) return item.remark.split('\n\n')[0] ?? item.remark
  const against = item.evidence.find((e) => e.negative)
  if (level !== 'recommended' && against) return against.summary
  for (const kind of DECIDING) {
    const found = item.evidence.find((e) => e.kind.kind === kind)
    if (found) return found.summary
  }
  return item.evidence[0]?.summary ?? null
}

/** The one word a whole row gets. What is not all alike is not said to be. */
export function levelIn(totals: Totals): Level | 'mixed' {
  const open = totals.review.count + totals.noticed.count
  if (totals.recommended.count > 0) return open > 0 ? 'mixed' : 'recommended'
  return open > 0 ? 'review' : 'protected'
}

/** What it is called inside its group. */
export function nameOf(item: Candidate): string {
  return item.details.label ?? item.display_name
}

/** What the group belongs to and whether anyone is still using it. */
export function standingOf(group: Group, now = Date.now()): string {
  const { origin } = group
  const when = group.last_active_unix === null ? null : whenish(group.last_active_unix, now)
  const project = origin?.kind === 'project' || origin?.kind === 'worktree'
  const activity =
    when === null
      ? null
      : project && origin.active
        ? `active, last changed ${when}`
        : `last changed ${when}`
  const parts = [origin?.detail ?? null, activity, group.drive ? `on ${group.drive}` : null]
  const line = parts.filter((part): part is string => part !== null).join(' · ')
  return line.charAt(0).toLocaleUpperCase() + line.slice(1)
}
