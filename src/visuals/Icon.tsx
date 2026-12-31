import { memo } from 'react'

/**
 * The interface's icons: one weight, one grid of 16, square joins like the
 * mark's. They accompany words and never replace one without a label.
 */
const PATHS = {
  overview: 'M2.5 3.5h11v4h-11zM2.5 10.5h5v2h-5zM10 10.5h3.5v2H10z',
  developer: 'M5.5 4.5 2 8l3.5 3.5M10.5 4.5 14 8l-3.5 3.5',
  cleanup: 'M2.5 4h1.2M6 4h7.5M2.5 8h1.2M6 8h7.5M2.5 12h1.2M6 12h7.5',
  quarantine: 'M2.5 3h11v3h-11zM3.5 6v7h9V6M6.3 8.8h3.4',
  history: 'M8 2.5a5.5 5.5 0 1 1-5.2 3.7M2.5 3v3.3h3.3M8 5.2V8l2 1.4',
  storage: 'M2.5 9.5h11v3.5h-11zM2.5 9.5l1.7-6h7.6l1.7 6M10.8 11.3h.4',
  organize: 'M2 12.5v-9h4l1.3 1.7H14v7.3zM5.5 9h5M8.8 7.2 10.6 9l-1.8 1.8',
  settings: 'M2.5 4.5h6M11.5 4.5h2M2.5 11.5h2M7.5 11.5h6M8.5 3h3v3h-3zM4.5 10h3v3h-3z',
  search: 'M7 2.5a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9M10.3 10.3l3.2 3.2',
  chevron: 'M6 3.8 10.2 8 6 12.2',
  down: 'M4 6.2 8 10l4-3.8',
  more: 'M3.5 8h.01M8 8h.01M12.5 8h.01',
  close: 'M4 4l8 8M12 4l-8 8',
  check: 'M3.2 8.4 6.4 11.6 12.8 4.8',
  folder: 'M2 12.5v-9h4l1.3 1.7H14v7.3z',
  file: 'M4 2.5h5l3 3v8H4zM9 2.5v3h3',
  warning: 'M8 2.6 14 13H2zM8 6.5v3.2M8 11.3h.01',
  lock: 'M3.5 7h9v6.5h-9zM5.5 7V5a2.5 2.5 0 0 1 5 0v2',
  info: 'M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11M8 7.3v3.4M8 5.2h.01',
  scan: 'M2.5 5.5v-3h3M10.5 2.5h3v3M13.5 10.5v3h-3M5.5 13.5h-3v-3M4.8 8h6.4',
  restore: 'M5.5 3 2.5 6l3 3M2.5 6H10a3.5 3.5 0 0 1 0 7H6',
  trash: 'M2.8 4.5h10.4M6 4.5v-2h4v2M4 4.5l.6 9h6.8l.6-9M6.8 7v4M9.2 7v4',
  branch: 'M4.5 5.5v5M4.5 2.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3M4.5 10.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3M11.5 3.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3M11.5 6.5c0 2.5-7 1.5-7 4',
  agent: 'M4 5.5h8v7H4zM8 5.5v-3M6.5 8.5v1M9.5 8.5v1M2 8v2M14 8v2',
  package: 'M8 2.3 13.5 5v6L8 13.7 2.5 11V5zM2.5 5 8 7.8 13.5 5M8 7.8v5.9',
  game: 'M4.5 4.5h7l2 7.5h-2.3l-1.7-2h-3l-1.7 2H2.5zM5.5 7h2M6.5 6v2M10.3 7h.01',
  app: 'M2.5 3h11v10h-11zM2.5 6h11M4.5 4.5h.01',
  image: 'M2.5 3h11v10h-11zM2.5 11l3.3-3.3 2.4 2.4 1.6-1.6 3.7 3.7M10.6 5.8h.01',
  copies: 'M5.5 5.5h8v8h-8zM10.5 5.5v-3h-8v8h3',
  installer: 'M8 2.5v7M5 6.7 8 9.7l3-3M2.5 10.5v3h11v-3',
  clock: 'M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11M8 5v3l2 1.4',
  cache: 'M2.5 4.5 8 2l5.5 2.5L8 7zM2.5 8 8 10.5 13.5 8M2.5 11.5 8 14l5.5-2.5',
  external: 'M6 3.5H3v9.5h9.5v-3M9 2.5h4.5V7M13.3 2.7 7.5 8.5',
} as const

export type IconName = keyof typeof PATHS

export const Icon = memo(function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth={name === 'more' ? 1.9 : 1.3}
      strokeLinecap={name === 'more' ? 'round' : 'square'}
      strokeLinejoin="miter"
      aria-hidden="true"
      focusable="false"
      style={{ display: 'block', flex: 'none' }}
    >
      <path d={PATHS[name]} />
    </svg>
  )
})
