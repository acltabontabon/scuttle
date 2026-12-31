import { memo, useMemo } from 'react'

import { atLeast, bytes, bytesParts, count, scatter } from '@/lib/format'
import type { CategorySummary } from '@/lib/types'
import { CATEGORY_PLAIN } from '@/visuals/CategoryMeta'
import { Glyph } from '@/visuals/Glyph'

import { countOf, figure } from './browse'

import styles from './Heap.module.css'

/**
 * How many objects to draw for a pile.
 *
 * Logarithmic, so eighteen screenshots look like more than three, a thousand
 * look faintly ridiculous, and nothing ever tries to draw a thousand glyphs.
 */
function heapSize(things: number): number {
  return Math.max(2, Math.min(11, Math.round(Math.log2(things + 1)) + 2))
}

interface HeapProps {
  kind: CategorySummary
  /** Staggers the settling animation across a row of piles. */
  index: number
  /**
   * How big this pile is against the biggest one on the floor, 0 to 1. Forty
   * gigabytes looks like more than thirty megabytes before either figure has
   * been read.
   */
  weight: number
  active: boolean
  dimmed: boolean
  onPick: () => void
}

/** One kind of thing, drawn as the heap it is. Pressing it shows only those. */
function HeapImpl({ kind, index, weight, active, dimmed, onPick }: HeapProps) {
  const things = countOf(kind.totals)
  const { bytes: held, at_least } = figure(kind.totals)
  const { value, unit } = bytesParts(held)
  const objects = useMemo(() => {
    const total = heapSize(things)
    return Array.from({ length: total }, (_, i) => {
      const seed = `${kind.category}:${i}`
      // Objects spread outward and settle downward, so the heap reads as
      // something poured out rather than a neat stack.
      const spread = 1 - i / total
      return {
        key: seed,
        x: (scatter(seed, 1) - 0.5) * 48 * (0.45 + spread),
        y: (scatter(seed, 2) - 0.5) * 14 + i * 1.1,
        rotate: (scatter(seed, 3) - 0.5) * 44,
        size: 18 + scatter(seed, 4) * 7,
        variant: i,
        delay: index * 60 + i * 40,
      }
    })
  }, [kind.category, things, index])

  // Square-rooted, so the largest pile is emphatic without the smallest
  // becoming a speck. Sizes on a floor are compared by eye, not measured.
  const scale = 0.8 + Math.sqrt(Math.max(0, Math.min(1, weight))) * 0.4

  return (
    <button
      className={styles.heap}
      style={{ '--heap-scale': scale.toFixed(3) } as React.CSSProperties}
      onClick={onPick}
      aria-pressed={active}
      data-dimmed={dimmed || undefined}
      data-category={kind.category}
      aria-label={`${kind.title}: ${CATEGORY_PLAIN[kind.category]}. ${count(things, 'thing')}, ${atLeast(held, at_least)}.`}
    >
      <span className={styles.objects} aria-hidden="true">
        <span className={styles.shadow} />
        {objects.map((object) => (
          <span
            key={object.key}
            className={styles.object}
            style={
              {
                '--x': `calc(-50% + ${object.x}px)`,
                '--y': `${-object.y}px`,
                '--r': `${object.rotate}deg`,
                animationDelay: `${object.delay}ms`,
              } as React.CSSProperties
            }
          >
            <Glyph category={kind.category} size={object.size} variant={object.variant} />
          </span>
        ))}
      </span>
      <span className={styles.name}>{kind.title}</span>
      <span className={styles.size}>{at_least ? `${value}+ ${unit}` : bytes(held)}</span>
    </button>
  )
}

export const Heap = memo(HeapImpl)
