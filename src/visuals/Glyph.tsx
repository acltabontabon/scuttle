import { memo } from 'react'

import type { Category } from '@/lib/types'

/**
 * One small drawn object per pile.
 *
 * These are deliberately imperfect: coordinates are off-grid, strokes are
 * uneven and nothing is quite symmetrical, so the piles read as objects
 * someone dragged out rather than as an icon set. They are drawn in the
 * current text colour so they inherit whatever the surface is doing.
 */

interface GlyphProps {
  category: Category
  size?: number
  /** A seed so repeated glyphs in one pile are not identical. */
  variant?: number
  className?: string
}

const STROKE = {
  fill: 'none',
  stroke: 'currentColor',
  strokeWidth: 1.7,
  strokeLinecap: 'round' as const,
  strokeLinejoin: 'round' as const,
}

function shapes(category: Category, variant: number) {
  // A tiny deterministic wobble, so two screenshots in a pile are not clones.
  const w = ((variant * 37) % 7) - 3

  switch (category) {
    case 'ghosts':
      return (
        <>
          <path
            {...STROKE}
            d={`M6 21 L6 ${10 + w * 0.2} C6 5.4 9.6 2.5 14 2.5 C18.4 2.5 22 5.4 22 ${10 + w * 0.2} L22 21 L18.6 18 L15.4 21 L12.2 18 L9 21 Z`}
          />
          <circle cx="11.2" cy="10.6" r="1.5" fill="currentColor" />
          <circle cx="17" cy="10.6" r="1.5" fill="currentColor" />
        </>
      )
    case 'screenshots':
      return (
        <>
          <rect {...STROKE} x={3.5} y={5.5 + w * 0.2} width="15" height="11" rx="1.4" />
          <rect {...STROKE} x={8} y={9} width="15" height="11" rx="1.4" />
          <path {...STROKE} d="M11 15.5 L14.4 12.6 L17 14.8 L20 11.6" />
        </>
      )
    case 'installers':
      return (
        <>
          <path {...STROKE} d={`M4 8.4 L14 3.4 L24 8.4 L24 18 L14 ${23 + w * 0.1} L4 18 Z`} />
          <path {...STROKE} d="M4 8.4 L14 13.4 L24 8.4" />
          <path {...STROKE} d="M14 13.4 L14 23" />
        </>
      )
    case 'heavy_strays':
      return (
        <>
          <path
            {...STROKE}
            d={`M5 21 C4 13 8 ${7 + w * 0.3} 14 7 C20 ${7 + w * 0.2} 24 13 23 21 Z`}
          />
          <path {...STROKE} d="M10.6 7.4 L11.6 3.6 L16.6 3.6 L17.4 7.4" />
          <path {...STROKE} d="M9.4 15.5 L18.4 15.5" opacity="0.5" />
        </>
      )
    case 'copies':
      return (
        <>
          <rect {...STROKE} x={3.4} y={3.6} width="13.4" height="13.4" rx="1.6" />
          <rect {...STROKE} x={9.6} y={8.4 + w * 0.15} width="13.4" height="13.4" rx="1.6" />
        </>
      )
    case 'caches':
      return (
        <>
          <ellipse {...STROKE} cx="14" cy={6.6} rx="9.4" ry="3.4" />
          <path {...STROKE} d={`M4.6 6.6 L4.6 ${12 + w * 0.15} C4.6 13.9 8.8 15.4 14 15.4 C19.2 15.4 23.4 13.9 23.4 ${12 + w * 0.15} L23.4 6.6`} />
          <path {...STROKE} d="M4.6 12.8 L4.6 18.2 C4.6 20.1 8.8 21.6 14 21.6 C19.2 21.6 23.4 20.1 23.4 18.2 L23.4 12.8" />
        </>
      )
    case 'developer_debris':
      return (
        <>
          <path {...STROKE} d={`M9.6 ${7 + w * 0.2} L4 13.4 L9.6 19.8`} />
          <path {...STROKE} d="M18.4 7 L24 13.4 L18.4 19.8" />
          <path {...STROKE} d="M15.6 4.4 L12.4 22.4" />
        </>
      )
    case 'dev_caches':
      return (
        <>
          <path {...STROKE} d={`M14 ${3.2 + w * 0.1} L24 8.2 L14 13.2 L4.2 8 Z`} />
          <path {...STROKE} d="M4.4 12.6 L14 17.6 L23.8 12.8" />
          <path {...STROKE} d={`M4.6 17.2 L14 ${22.2 + w * 0.1} L23.6 17.4`} opacity="0.75" />
        </>
      )
    case 'agent_leftovers':
      return (
        <>
          <path {...STROKE} d={`M7.6 8.6 L20.6 8.2 C22.4 8.2 23.4 9.4 23.4 11 L23 19 C23 20.8 21.8 21.8 20.2 21.8 L7.8 22 C6 22 5 20.8 5 19.2 L4.8 11.4 C4.8 9.6 6 8.6 7.6 8.6 Z`} />
          <path {...STROKE} d={`M14 8.2 L${14.4 + w * 0.2} 4.6`} />
          <circle cx={14.5 + w * 0.2} cy="3.2" r="1.4" fill="currentColor" />
          <circle cx="10.6" cy="14" r="1.5" fill="currentColor" />
          <circle cx="17.6" cy="13.8" r="1.5" fill="currentColor" />
          <path {...STROKE} d="M11.4 18.4 L16.8 18.2" opacity="0.6" />
        </>
      )
    case 'game_dev':
      return (
        <>
          <path {...STROKE} d={`M14.2 3 L23.6 ${9.6 + w * 0.1} L20.2 21.4 L8 21.8 L4.4 9.8 Z`} />
          <path {...STROKE} d="M14.2 3 L14 12.8 L4.4 9.8" opacity="0.8" />
          <path {...STROKE} d="M23.6 9.6 L14 12.8 L8 21.8" opacity="0.8" />
          <path {...STROKE} d="M14 12.8 L20.2 21.4" opacity="0.8" />
        </>
      )
    case 'games':
      return (
        <>
          <path
            {...STROKE}
            d={`M8.4 7.6 L19.6 ${7.4 + w * 0.1} C23 7.4 24.6 11.4 25 16.4 C25.2 19.6 23.4 20.8 21.6 19.4 L18.4 16.6 L9.8 16.8 L6.6 19.8 C4.8 21.2 2.8 19.8 3 16.6 C3.4 11.6 5 7.6 8.4 7.6 Z`}
          />
          <path {...STROKE} d="M9.6 10 L9.6 13.8 M7.7 11.9 L11.5 11.9" />
          <circle cx="18.6" cy="10.6" r="1.1" fill="currentColor" />
          <circle cx="20.6" cy="13" r="1.1" fill="currentColor" />
        </>
      )
    case 'temporary':
      return (
        <>
          <path {...STROKE} d="M7 3.6 L21.2 3.4" />
          <path {...STROKE} d="M6.8 22.4 L21 22.6" />
          <path
            {...STROKE}
            d={`M8.6 3.8 L8.8 7 C9 9.8 13 11.2 13 ${13 + w * 0.1} C13 14.8 9 16.2 8.8 19 L8.6 22.2`}
          />
          <path
            {...STROKE}
            d={`M19.4 3.8 L19.2 7 C19 9.8 15 11.2 15 ${13 + w * 0.1} C15 14.8 19 16.2 19.2 19 L19.4 22.2`}
          />
          <path {...STROKE} d="M11.4 20.2 L16.6 20.2" opacity="0.6" />
        </>
      )
    case 'oddments':
    default:
      return (
        <>
          <path
            {...STROKE}
            d={`M14 3.4 C19.6 3.4 23.4 7.6 23.4 13 C23.4 18.6 19 ${22.4 + w * 0.1} 14 22.4 C8.6 22.4 4.6 18.4 4.6 13 C4.6 7.6 8.4 3.4 14 3.4 Z`}
          />
          <path {...STROKE} d="M11.2 10.4 C11.2 8.4 12.6 7.4 14.2 7.4 C15.8 7.4 17 8.4 17 9.9 C17 12 14.2 12.2 14.2 14.4" />
          <circle cx="14.2" cy="17.8" r="1.3" fill="currentColor" />
        </>
      )
  }
}

function GlyphImpl({ category, size = 28, variant = 0, className }: GlyphProps) {
  return (
    <svg
      viewBox="0 0 28 26"
      width={size}
      height={size * (26 / 28)}
      aria-hidden="true"
      focusable="false"
      className={className}
      style={{ overflow: 'visible' }}
    >
      {shapes(category, variant)}
    </svg>
  )
}

export const Glyph = memo(GlyphImpl)
