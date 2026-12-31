import type { Details } from './types'

/**
 * Presentation helpers.
 *
 * `bytes` deliberately mirrors `human_bytes` in `src-tauri/src/model.rs`:
 * the same number must read the same way wherever it appears, and a round
 * trip through IPC just to format a size would be absurd.
 */

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB'] as const

export function bytes(value: number): string {
  let size = value
  let unit = 0
  while (size >= 1024 && unit < UNITS.length - 1) {
    size /= 1024
    unit += 1
  }
  if (unit === 0) return `${value} B`
  if (size >= 100) return `${size.toFixed(0)} ${UNITS[unit]}`
  if (size >= 10) return `${size.toFixed(1)} ${UNITS[unit]}`
  return `${size.toFixed(2)} ${UNITS[unit]}`
}

/** The number and its unit apart, for where they are set in different sizes. */
export function bytesParts(value: number): { value: string; unit: string } {
  const whole = bytes(value)
  const space = whole.lastIndexOf(' ')
  return { value: whole.slice(0, space), unit: whole.slice(space + 1) }
}

function daysAgo(unix: number | null, now = Date.now()): number | null {
  if (unix === null) return null
  return Math.max(0, Math.floor((now / 1000 - unix) / 86400))
}

/** "today", "yesterday", "8 days ago", "2 years ago". */
export function whenish(unix: number | null, now = Date.now()): string {
  const days = daysAgo(unix, now)
  if (days === null) return 'at some point'
  if (days === 0) return 'today'
  if (days === 1) return 'yesterday'
  if (days < 45) return `${days} days ago`
  if (days < 365) return `${Math.round(days / 30)} months ago`
  const years = days / 365
  if (years < 1.5) return 'a year ago'
  return `${Math.round(years)} years ago`
}

/** Days until a date, floored at zero. */
export function daysUntil(unix: number, now = Date.now()): number {
  return Math.max(0, Math.ceil((unix - now / 1000) / 86400))
}

/**
 * Shorten a path for display without hiding which file it is: the last two
 * components always survive, and the home directory becomes `~`.
 */
export function shortPath(path: string, home?: string): string {
  let display = path
  if (home && display.startsWith(home)) {
    display = `~${display.slice(home.length)}`
  }
  const separator = display.includes('\\') ? '\\' : '/'
  // Keep whatever the path started with — a leading slash or a drive letter is
  // the difference between "this file" and "a file with the same name".
  const rooted = display.startsWith(separator)
  const parts = display.split(separator).filter(Boolean)
  if (parts.length <= 3) return display
  const shortened = [parts[0], '…', ...parts.slice(-2)].join(separator)
  return rooted ? separator + shortened : shortened
}

/** Some of it could not be read, so there is at least this much. */
export function hasPartialSize(item: { details?: Details }): boolean {
  return item.details?.disk?.partial === true
}

export function findingBytes(item: { size: number; details?: Details }): string {
  return atLeast(item.size, hasPartialSize(item))
}

/** A figure that says so when it is only a floor. */
export function atLeast(value: number, floor: boolean): string {
  return `${floor ? 'at least ' : ''}${bytes(value)}`
}

/** The same words at the start of a sentence. */
export function capital(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1)
}

/** "all 3", and "both" when that is all there is. */
export function allOf(n: number): string {
  return n === 2 ? 'both' : `all ${n.toLocaleString('en-US')}`
}

/** "1 thing", "1,204 things". */
export function count(n: number, one: string, many = `${one}s`): string {
  return `${n.toLocaleString('en-US')} ${n === 1 ? one : many}`
}

/** "4 s", "1 min 12 s". */
export function duration(ms: number): string {
  const seconds = Math.round(ms / 1000)
  if (seconds < 60) return `${seconds} s`
  return `${Math.floor(seconds / 60)} min ${seconds % 60} s`
}

/** "today, 14:05", "yesterday, 09:12", "12 Mar, 14:05". */
export function moment(unix: number, now = Date.now()): string {
  const at = new Date(unix * 1000)
  const time = at.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' })
  const midnight = new Date(now).setHours(0, 0, 0, 0)
  if (at.getTime() >= midnight) return `today, ${time}`
  if (at.getTime() >= midnight - 86_400_000) return `yesterday, ${time}`
  const year = at.getFullYear() === new Date(now).getFullYear() ? undefined : 'numeric'
  return `${at.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year })}, ${time}`
}
