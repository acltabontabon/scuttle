import type { Category, Confidence, Impact, Risk } from '@/lib/types'

import type { IconName } from './Icon'

/**
 * What the interface adds to the core's vocabulary. Titles come with the
 * results; these are for the places that have none yet, and for the words
 * around them.
 */
export const CATEGORY: Record<Category, { title: string; what: string; icon: IconName }> = {
  developer_debris: {
    title: 'Developer artifacts',
    what: 'Build output your own tools can make again.',
    icon: 'developer',
  },
  dev_caches: {
    title: 'Development caches',
    what: 'What package managers and build tools keep to save time.',
    icon: 'package',
  },
  agent_leftovers: {
    title: 'AI agent leftovers',
    what: 'Temporary files coding agents left behind.',
    icon: 'agent',
  },
  game_dev: {
    title: 'Game development',
    what: 'What game engines generate from a project.',
    icon: 'game',
  },
  games: {
    title: 'Uninstalled games',
    what: 'Files from games no launcher has installed.',
    icon: 'game',
  },
  ghosts: {
    title: 'Application leftovers',
    what: 'Files from software Scuttle cannot find on this computer.',
    icon: 'app',
  },
  caches: {
    title: 'Application caches',
    what: 'Caches of applications Scuttle could identify.',
    icon: 'cache',
  },
  temporary: {
    title: 'Temporary files',
    what: 'Working files whose work looks finished.',
    icon: 'clock',
  },
  installers: {
    title: 'Installers and archives',
    what: 'Downloads that have probably done their job.',
    icon: 'installer',
  },
  copies: { title: 'Duplicates', what: 'The same contents, more than once.', icon: 'copies' },
  screenshots: {
    title: 'Screenshots',
    what: 'Old screenshots, and bursts of nearly the same one.',
    icon: 'image',
  },
  heavy_strays: {
    title: 'Large files',
    what: 'Large, which is not a reason to remove them.',
    icon: 'file',
  },
  oddments: {
    title: 'Unclassified files',
    what: 'Noticed, but Scuttle cannot tell what they belong to.',
    icon: 'info',
  },
}

export const CATEGORIES = Object.keys(CATEGORY) as Category[]

/** Everything that comes of making software; the core's own list. */
export const DEVELOPER: readonly Category[] = [
  'developer_debris',
  'dev_caches',
  'agent_leftovers',
  'game_dev',
]

export const CONFIDENCE_WORD: Record<Confidence, string> = {
  high: 'High',
  medium: 'Medium',
  low: 'Low',
}

export const RISK_WORD: Record<Risk, string> = {
  low: 'Low',
  moderate: 'Moderate',
  high: 'High',
  protected: 'Protected',
}

/** What being wrong would cost. Safety copy, so plain. */
export const RISK_MEANING: Record<Risk, string> = {
  low: 'If this is wrong, it costs a download or a rebuild.',
  moderate: 'Getting this back without quarantine would take some effort.',
  high: 'This may be something you made. Scuttle does not suggest removing it.',
  protected: 'Scuttle will not act on this.',
}

/** What moving it means, for a column. The sentence is in the details. */
export const IMPACT_SHORT: Record<Impact, string> = {
  regenerable: 'Rebuilt when needed',
  redownloadable: 'Downloaded again when needed',
  personal_file: 'Your own file',
  application_data: 'Application data',
  application_install: 'Part of an application',
}
