/**
 * The words of the review a move gets before anything moves.
 *
 * Plain on purpose. This is the moment a person decides what happens to their
 * files, so nothing here is a joke, nothing claims more than the core said,
 * and nothing calls a download junk or an old file unused.
 */

import { count } from '@/lib/format'
import type { CautionKind, Impact, MovePlan, MoveRequest, PlannedItem } from '@/lib/types'

/** What the move takes, as a person would check it. */
export function shapeLine(item: PlannedItem): string {
  switch (item.shape) {
    case 'file':
      return 'One file.'
    case 'folder':
      if (item.contains === null) return 'A whole folder, with everything in it.'
      if (item.contains === 0) return 'A whole folder, which is empty.'
      return `A whole folder, with ${count(item.contains, 'entry', 'entries')} in it.`
    case 'files_inside':
      return 'The files Scuttle reviewed inside this folder. The folder itself stays.'
    case 'pieces':
      return item.contains === 1
        ? 'One piece of this folder. The folder itself stays.'
        : `${count(item.contains ?? item.pieces.length, 'piece')} of this folder. The folder itself stays.`
  }
}

/** What moving it could disrupt. Never "safe", never "junk". */
export const IMPACT_WORDS: Record<Impact, string> = {
  regenerable: 'Rebuilt by its owner when needed',
  redownloadable: 'Can be downloaded again',
  personal_file: 'Your file',
  application_data: "An application's data",
  application_install: 'Part of an application',
}

/** Every caution in the plan is acknowledged, and something can move. */
export function canConfirm(plan: MovePlan, acknowledged: ReadonlySet<CautionKind>): boolean {
  return plan.ready > 0 && plan.cautions.every((c) => acknowledged.has(c.kind))
}

/** What another look could change the answer for. */
export function worthAnotherLook(plan: MovePlan): string[] {
  return [...new Set(plan.items.filter((i) => i.look_again).map((i) => i.finding_id))]
}

/** The same request without what is not on the list any more. Null when that was all of it. */
export function without(request: MoveRequest, gone: string[]): MoveRequest | null {
  if (request.kind === 'confident') return request
  if (request.kind !== 'selection') return gone.includes(request.id) ? null : request
  const ids = request.ids.filter((id) => !gone.includes(id))
  return ids.length > 0 ? { ...request, ids } : null
}

/**
 * The confirming button's words. An application folder gets its own, so it
 * is never mistaken for tidying.
 */
export function confirmLabel(plan: MovePlan): string {
  const ready = plan.items.filter((i) => i.status === 'ready')
  if (ready.length === 1 && ready[0]!.impact === 'application_install') {
    return 'Move this application folder'
  }
  if (ready.length === 1) return 'Move to quarantine'
  return `Move ${ready.length} to quarantine`
}

/** How getting it back works, and whether it is ever removed without being asked for. */
export function restoreLines(plan: MovePlan): string[] {
  const ready = plan.items.filter((i) => i.status === 'ready')
  const lines = [
    'Nothing is deleted, so nothing is freed yet. It goes on taking up space until it is removed ' +
      'from quarantine permanently.',
    'Until then all of it can be restored to where it was. If something new is there by then, ' +
      'Scuttle restores beside it, named “(restored)”, and never overwrites.',
  ]
  const kept = ready.filter((i) => i.kept_until_removed).length
  const expiring = ready.length - kept
  if (kept > 0 && expiring === 0) {
    lines.push(
      kept === 1
        ? 'It stays in quarantine until you remove it. It never expires by itself.'
        : 'They stay in quarantine until you remove them. They never expire by themselves.',
    )
  } else if (kept === 0 && expiring > 0) {
    const [what, them] = expiring === 1 ? ['It', 'it'] : ['All of them', 'them']
    lines.push(
      `${what} can be rebuilt or fetched again, so Scuttle removes ${them} permanently after ` +
        `${plan.retention_days} days unless you restore ${them} first.`,
    )
  } else if (kept > 0) {
    const stay = kept === 1 ? 'One item stays' : `${count(kept, 'item')} stay`
    const go =
      expiring === 1
        ? 'The one that can be rebuilt or fetched again is removed permanently'
        : `The ${count(expiring, 'item')} that can be rebuilt or fetched again are removed permanently`
    lines.push(`${stay} until you remove ${kept === 1 ? 'it' : 'them'}. ${go} after ${plan.retention_days} days.`)
  }
  if (ready.some((i) => i.impact === 'application_install')) {
    lines.push(
      'Putting an application folder back usually makes the application work again, but ' +
        'Scuttle cannot promise it: the application may have changed or updated meanwhile.',
    )
  }
  return lines
}
