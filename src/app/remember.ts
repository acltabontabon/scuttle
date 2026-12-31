/**
 * Small things about the interface that are nice to find as they were left:
 * the page, how a list is sorted. Nothing here is worth an error, so where
 * there is no storage, or it holds nonsense, the ordinary value is used.
 */
const PREFIX = 'scuttle.'

export function recall<T extends string>(key: string, known: readonly T[], otherwise: T): T {
  try {
    const stored = localStorage.getItem(PREFIX + key)
    return known.find((value) => value === stored) ?? otherwise
  } catch {
    return otherwise
  }
}

export function remember(key: string, value: string): void {
  try {
    localStorage.setItem(PREFIX + key, value)
  } catch {
    // Then it is not remembered.
  }
}
