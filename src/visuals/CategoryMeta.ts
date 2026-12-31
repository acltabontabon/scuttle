import type { Category, Confidence, Risk } from '@/lib/types'

/**
 * Presentation-only facts about the vocabulary the core sends.
 *
 * Titles come from Rust (`Category::title`) so every surface agrees; what
 * lives here is the interface's own business — the one-line description shown
 * under a pile, and the words used for verdicts.
 */

export const CATEGORY_BLURB: Record<Category, string> = {
  developer_debris: 'Compiled output your own tools can make again.',
  dev_caches: 'What package managers and build tools keep to save time.',
  agent_leftovers: 'What coding agents left behind while they worked.',
  game_dev: 'What game engines generate from your project.',
  // Scuttle reads what launchers wrote down, so it says what it found there
  // rather than asserting that somebody uninstalled something.
  games: 'Files from games no launcher has installed.',
  ghosts: 'Files that look left over from software Scuttle cannot find.',
  caches: 'Caches Scuttle can name the owner of.',
  temporary: 'Working files whose work is over.',
  installers: 'Installers and archives whose job looks finished.',
  copies: 'The same bytes, more than once.',
  screenshots: 'Captures nobody has looked at in a while.',
  heavy_strays: 'Large things. Not junk, just large.',
  oddments: 'Things Scuttle noticed but cannot name.',
}

/**
 * How each kind reads aloud: used for accessible names, where the drawing and
 * the short title are no help.
 */
export const CATEGORY_PLAIN: Record<Category, string> = {
  developer_debris: 'build output your tools can make again',
  dev_caches: 'caches of package managers and build tools',
  agent_leftovers: 'temporary files left behind by coding agents',
  game_dev: 'files a game engine generated from a project',
  games: 'files left from games that are no longer installed',
  ghosts: 'possible leftovers from software that is no longer installed',
  caches: 'caches belonging to apps Scuttle could identify',
  temporary: 'temporary files that look finished with',
  installers: 'installers and archives you have probably already used',
  copies: 'files that exist more than once',
  screenshots: 'screenshots you have not looked at in a long time',
  heavy_strays: 'unusually large files',
  oddments: 'things Scuttle noticed but cannot identify',
}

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

/**
 * What the risk level actually means for the person reading it. Written
 * plainly — this is safety copy, and safety copy is never funny.
 */
export const RISK_MEANING: Record<Risk, string> = {
  low: 'If this turns out to be wrong, it costs you a download or a rebuild.',
  moderate: 'Getting this back would take some effort.',
  high: 'This may be something you made. Scuttle will not suggest removing it.',
  protected: 'Scuttle will not act on this at all.',
}
