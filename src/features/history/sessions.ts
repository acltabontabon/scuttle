import { bytes, count } from '@/lib/format'
import type { HistoryEntry, Profile, Session } from '@/lib/types'

/** What a session is called: what was done, and to how much. */
export function headline(session: Session): string {
  const what = count(session.items, 'item')
  if (session.items === 0) {
    return {
      quarantine: 'Nothing could be moved',
      restore: 'Nothing could be restored',
      remove: 'Nothing could be removed',
    }[session.action]
  }
  switch (session.action) {
    case 'quarantine':
      return `Moved ${what} to quarantine`
    case 'restore':
      return `Restored ${what}`
    case 'remove':
      return session.source === 'automatic'
        ? `Removed ${what} whose time in quarantine had run out`
        : `Permanently removed ${what}`
  }
}

/** Only removing something gives space back; the other two only move it. */
export function freed(session: Session): number | null {
  return session.action === 'remove' ? session.bytes : null
}
export function moved(session: Session): number | null {
  return session.action === 'remove' ? null : session.bytes
}

const PROFILE: Record<Profile, string> = {
  recommended: 'Recommended',
  developer: 'Developer',
  deep_review: 'Deep review',
  custom: 'Custom',
}

/** Who asked for it, and through what. */
export function origin(session: Session): string {
  if (session.source === 'automatic') return 'Automatic'
  if (session.source === 'cli') return 'Command line'
  return session.profile ? PROFILE[session.profile] : 'App'
}

/** Which projects it was about, or how many. */
export function about(session: Session): string {
  const { projects } = session
  const trouble = [
    session.failed > 0 && `${count(session.failed, 'item')} failed`,
    session.skipped > 0 && `${count(session.skipped, 'item')} skipped`,
  ].filter(Boolean)
  const where =
    projects.length === 0
      ? null
      : projects.length <= 3
        ? projects.join(', ')
        : `${projects.slice(0, 2).join(', ')} and ${projects.length - 2} more projects`
  return [where, ...trouble].filter(Boolean).join(' · ')
}

/** What became of one thing, as things stand now. */
export function fate(entry: HistoryEntry): string {
  if (entry.action === 'quarantine') return entry.held ? 'in quarantine' : 'no longer in quarantine'
  if (entry.action === 'restore') return 'restored'
  if (entry.outcome === 'expired') return 'expired'
  return entry.outcome === 'partly removed' ? 'partly removed' : 'removed permanently'
}

/** Sessions under the day they were on, latest first. */
export function byDay(sessions: readonly Session[], now = Date.now()): { day: string; sessions: Session[] }[] {
  const days: { day: string; sessions: Session[] }[] = []
  const midnight = new Date(now).setHours(0, 0, 0, 0)
  for (const session of sessions) {
    const at = session.started_unix * 1000
    const day =
      at >= midnight
        ? 'Today'
        : at >= midnight - 86_400_000
          ? 'Yesterday'
          : new Date(at).toLocaleDateString(undefined, {
              weekday: 'long',
              day: 'numeric',
              month: 'long',
              year: 'numeric',
            })
    const last = days.at(-1)
    if (last?.day === day) last.sessions.push(session)
    else days.push({ day, sessions: [session] })
  }
  return days
}

/** The line a screen reader gets for a whole row. */
export function spoken(session: Session): string {
  return `${headline(session)}, ${bytes(session.bytes)}`
}
