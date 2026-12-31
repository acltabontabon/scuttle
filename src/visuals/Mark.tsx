import { memo } from 'react'

/**
 * The mark: two claws that are also brackets, drawn on a 64 grid. The paths
 * are the ones in `scripts/brand.mjs`, which draws every icon from them; below
 * 48 pixels the lines are heavier, so that they stay lines.
 */
const LARGE =
  'M27 7L27 15L17.3 15L13 19.3L13 27.2L20.6 32.7L25 29L39 29L43.4 32.7L51 27.2L51 19.3L46.7 15L37 15L37 7L50 7L59 16L59 31.2L49 38.5L49 42L41 50L23 50L15 42L15 38.5L5 31.2L5 16L14 7ZM12.4 43.2L17.6 48.4L13 52.2L13 59L5 59L5 48.6ZM51.6 43.2L46.4 48.4L51 52.2L51 59L59 59L59 48.6Z'
const SMALL = 'M28 8L28 16L18 16L13 21L13 28L21 34L25 30L39 30L43 34L51 28L51 21L46 16L36 16L36 8L49 8L60 19L60 32L49 40L49 44L42 51L22 51L15 44L15 40L4 32L4 19L15 8ZM11 45L18 51L13 55L13 60L4 60L4 50ZM53 45L46 51L51 55L51 60L60 60L60 50Z'

function MarkImpl({ size = 20 }: { size?: number }) {
  return (
    <svg
      viewBox="0 0 64 64"
      width={size}
      height={size}
      fill="currentColor"
      aria-hidden="true"
      focusable="false"
      style={{ display: 'block' }}
    >
      <path d={size < 48 ? SMALL : LARGE} />
    </svg>
  )
}

export const Mark = memo(MarkImpl)
