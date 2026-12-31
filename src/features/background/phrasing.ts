/**
 * What Scuttle says about staying in the menu bar.
 *
 * The rule this module exists to keep: never describe something the
 * application cannot actually do. Background mode has three places where the
 * honest answer is "the system said no" — a tray that would not build, a login
 * item the platform refused, notifications that were denied — and each of them
 * gets a plain sentence rather than a toggle left looking switched on.
 */

import type { BackgroundStatus } from '@/lib/types'

/** macOS calls it the menu bar; Windows calls it the system tray. */
export function trayWord(platform: string): 'menu bar' | 'system tray' {
  return platform === 'windows' ? 'system tray' : 'menu bar'
}

export function keepInTrayLabel(platform: string): string {
  return platform === 'windows'
    ? 'Keep Scuttle in the system tray'
    : 'Keep Scuttle in the menu bar'
}

export function keepInTrayHint(platform: string): string {
  const quit = platform === 'windows' ? 'Alt+F4' : '⌘Q'
  return (
    `Closing the window leaves Scuttle running behind its ${trayWord(platform)} icon. ` +
    `Quitting from the icon or with ${quit} still quits, and logging out or shutting down is never held up.`
  )
}

export const CHECKS_HINT =
  'At most once a day, on mains power, and only when the computer is not busy. It goes by ' +
  'names, sizes and dates and never opens your files, so duplicates, near-identical ' +
  'screenshots and unpacked archives are only found by a scan you start. Nothing is moved.'

export const NOTIFY_HINT =
  'At most one summary a day, and only when something new was found. It says how much and ' +
  'of what kind, never a file name or a path.'

/**
 * Why a dependent setting cannot be turned on yet.
 *
 * Written out rather than assembled by lowercasing the parent's label — doing
 * that turned "Keep Scuttle in the menu bar" into "keep scuttle in the menu
 * bar", which mangles the app's own name.
 */
export function needsTray(platform: string): string {
  return (
    `Needs Scuttle to stay in the ${trayWord(platform)}: a check can only ` +
    'happen while it is running.'
  )
}

export const NEEDS_CHECKS =
  'Needs background checks.'

/**
 * When something expired in quarantine is actually removed.
 *
 * Retention itself does not depend on this setting — an item expires after
 * exactly the days it was given either way. What changes is when the deletion
 * happens, and saying "the next time Scuttle starts" to somebody whose Scuttle
 * never stops would be untrue.
 */
export function expiryHint(backgroundMode: boolean): string {
  return backgroundMode
    ? 'Expired items are removed shortly after that while Scuttle is running.'
    : 'Expired items are removed the next time Scuttle starts.'
}

export function launchAtLoginHint(platform: string): string {
  return platform === 'windows'
    ? 'Starts Scuttle in the background when you sign in, through the per-user startup list.'
    : 'Starts Scuttle in the background when you log in, as an ordinary login item.'
}

/** Shown when a setting is on but the system is not cooperating. */
export function trouble(status: BackgroundStatus, platform: string): string | null {
  if (status.mode && !status.tray_alive) {
    return (
      `Scuttle could not put an icon in the ${trayWord(platform)}, so closing the ` +
      'window still quits. Your files are not affected.'
    )
  }
  if (status.notify && status.notifications_permitted === false) {
    return (
      'Your system is not allowing Scuttle to send notifications. Background ' +
      'checks still run; the results are there the next time you open the window.'
    )
  }
  return null
}

export function launchAtLoginTrouble(status: BackgroundStatus): string | null {
  if (!status.launch_at_login_available) {
    return 'Scuttle cannot set this up on this system, so it stays off.'
  }
  return null
}

/** How the pause reads, and what the button offers. */
export function pauseState(
  pausedUntilUnix: number,
  nowUnix: number,
): { paused: boolean; label: string; says: string } {
  const paused = pausedUntilUnix > nowUnix
  return {
    paused,
    label: paused ? 'Resume' : 'Pause until tomorrow',
    says: paused ? 'Paused until tomorrow.' : '',
  }
}

/**
 * The line under the background-mode group: where things stand, in one
 * sentence, without ever claiming to know what the user is doing.
 */
export function standing(status: BackgroundStatus, nowUnix: number): string {
  if (!status.mode) return 'Off. Closing the window quits Scuttle.'
  if (!status.checks) return 'Scuttle keeps running, and scans only when you ask.'
  if (status.paused_until_unix > nowUnix) return 'Paused until tomorrow.'
  if (status.last_check_unix === 0) return `No background check yet. ${status.waiting_because}`
  return `Last background check ${whenish(nowUnix - status.last_check_unix)}. ${status.waiting_because}`
}

/** Rough on purpose: a status line does not need the minute. */
export function whenish(secondsAgo: number): string {
  const HOUR = 3600
  const DAY = 24 * HOUR
  if (secondsAgo < 2 * HOUR) return 'just now'
  if (secondsAgo < DAY) return 'today'
  if (secondsAgo < 2 * DAY) return 'yesterday'
  if (secondsAgo < 7 * DAY) return `${Math.floor(secondsAgo / DAY)} days ago`
  return 'a while ago'
}

/**
 * What is said when the last scan was a background check. Without it, no
 * duplicates would read as "there are none" when nobody looked.
 */
export const GLANCE_CAVEAT =
  'These results come from a background check, which never opens your files. Duplicates, ' +
  'near-identical screenshots and unpacked archives are only found by a scan you start.'

export const CANCELLED_CAVEAT =
  'The last scan was stopped before it was done. What it found is listed; the rest was not ' +
  'looked at.'
