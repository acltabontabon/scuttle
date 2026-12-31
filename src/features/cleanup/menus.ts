import type { Store } from '@/app/store'
import type { MenuAt } from '@/components/Menu'
import { platform } from '@/lib/platform'
import type { Candidate } from '@/lib/types'

import { levelOf } from './levels'

/** "Show in Finder", by the name the system's own file manager has. */
export function revealLabel(): string {
  return `Show in ${platform() === 'windows' ? 'Explorer' : platform() === 'macos' ? 'Finder' : 'file manager'}`
}

type Deeds = Pick<Store, 'openDetail' | 'reveal' | 'quarantine' | 'keep' | 'moving'>

/** What can be done with one finding, wherever it is listed. */
export function itemMenu(item: Candidate, store: Deeds): MenuAt['items'] {
  const { openDetail, reveal, quarantine, keep, moving } = store
  return [
    { label: 'Show details', icon: 'info', run: () => openDetail(item) },
    { label: revealLabel(), icon: 'external', run: () => void reveal(item) },
    'line',
    {
      label: 'Move to quarantine…',
      icon: 'quarantine',
      disabled: moving || levelOf(item) === 'protected',
      run: () => void quarantine(item),
    },
    { label: 'Keep', icon: 'check', run: () => void keep([item]) },
  ]
}
