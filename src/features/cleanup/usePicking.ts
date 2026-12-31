import { useCallback, useMemo, useRef, useState } from 'react'

import { useStore } from '@/app/store'
import type { MenuAt } from '@/components/Menu'
import type { Candidate } from '@/lib/types'

import { bytesOf, chosen, coveredBy, indexOf, type Index } from './browse'
import type { RowDeeds } from './ItemRow'
import { canPick, levelOf } from './levels'
import { itemMenu } from './menus'
import { applyAll, applyPick } from './selection'

/**
 * Ticking things, and what a set of ticks comes to: the same on every page
 * that lists findings, and the same ticks.
 */
export function usePicking() {
  const store = useStore()
  const { findings, picked, setPicked, openDetail } = store
  const [menu, setMenu] = useState<MenuAt | null>(null)
  const anchor = useRef<string | null>(null)
  const order = useRef<readonly Candidate[]>([])

  const index: Index = useMemo(() => indexOf(findings?.groups ?? []), [findings])
  const items = useMemo(() => chosen(picked, index), [picked, index])

  const deeds: RowDeeds = {
    onPick: (id, run) => {
      const next = applyPick(order.current, picked, id, run ? anchor.current : null)
      anchor.current = id
      // A run may cross things that cannot be picked.
      setPicked(new Set([...next].filter((each) => {
        const item = index.get(each)
        return item !== undefined && canPick(item)
      })))
    },
    onOpen: openDetail,
    onMenu: (item, x, y) => setMenu({ x, y, items: itemMenu(item, store) }),
  }

  const pickAll = useCallback(
    (ids: readonly string[]) => {
      anchor.current = null
      setPicked(applyAll(picked, ids))
    },
    [picked, setPicked],
  )

  return {
    index,
    picked,
    pickAll,
    clear: () => setPicked(new Set()),
    /** What would move, without anything twice. */
    items,
    bytes: bytesOf(items, index),
    isCovered: (item: Candidate) => coveredBy(item, (id) => picked.has(id), index),
    deeds,
    menu,
    setMenu,
    /** The order things are in on the page, for a run of them. */
    inOrder: (all: readonly Candidate[]) => {
      order.current = all
    },
  }
}

export type Picking = ReturnType<typeof usePicking>

/**
 * What the tick in front of a whole row stands for: what is recommended in
 * it. Only where nothing is does it take what is there to be reviewed.
 */
export function standsFor(items: readonly Candidate[]): string[] {
  const recommended = items.filter((item) => levelOf(item) === 'recommended' && canPick(item))
  return (recommended.length > 0 ? recommended : items.filter(canPick)).map((item) => item.id)
}

/** Everything in it that can be picked is, itself or as part of something. */
export function isWhole(items: readonly Candidate[], { picked, isCovered }: Picking): boolean {
  const pickable = items.filter(canPick)
  return pickable.length > 0 && pickable.every((item) => picked.has(item.id) || isCovered(item))
}
