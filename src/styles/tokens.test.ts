import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'

/**
 * Contrast is a requirement, not a matter of taste. This reads the real token
 * file, so a palette change that makes text unreadable fails here rather than
 * in front of somebody.
 */

// Resolved from the project root: under jsdom `import.meta.url` is an
// http:// URL and cannot be turned back into a file path.
const css = readFileSync(resolve(process.cwd(), 'src/styles/tokens.css'), 'utf8')

function channel(value: number): number {
  const c = value / 255
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => channel(parseInt(hex.slice(i, i + 2), 16)))
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!
}

function contrast(a: string, b: string): number {
  const [la, lb] = [luminance(a), luminance(b)]
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05)
}

/** Every declaration in the block that starts with `selector`. */
function block(selector: string): Record<string, string> {
  const from = css.indexOf(`${selector} {`)
  if (from < 0) throw new Error(`no block for ${selector}`)
  const body = css.slice(from, css.indexOf('}', from))
  const pairs = [...body.matchAll(/--([a-z0-9-]+):\s*([^;]+);/g)]
  return Object.fromEntries(pairs.map((m) => [m[1]!, m[2]!]))
}

const THEMES = {
  light: block(':root'),
  dark: block(':root[data-theme="dark"]'),
}
const GROUNDS = ['canvas', 'sidebar', 'surface', 'sunken']

describe.each(Object.entries(THEMES))('the %s palette', (_name, tokens) => {
  const against = (text: string, ground: string) => contrast(tokens[text]!, tokens[ground]!)

  it.each(['text', 'text-2', 'text-3', 'accent-text', 'warn-text', 'danger-text'])(
    'sets --%s readably on every surface',
    (text) => {
      for (const ground of GROUNDS) {
        expect(against(text, ground), `--${text} on --${ground}`).toBeGreaterThanOrEqual(4.5)
      }
    },
  )

  it('keeps text readable on the tints and fills that carry it', () => {
    for (const [text, fill] of [
      ['on-accent', 'accent'],
      ['on-accent', 'accent-hover'],
      ['on-danger', 'danger'],
      ['on-danger', 'danger-hover'],
      ['accent-text', 'accent-soft'],
      ['warn-text', 'warn-soft'],
      ['danger-text', 'danger-soft'],
      ['text', 'accent-soft'],
      ['text', 'warn-soft'],
      ['text', 'danger-soft'],
    ] as const) {
      expect(against(text, fill), `--${text} on --${fill}`).toBeGreaterThanOrEqual(4.5)
    }
  })

  it('draws the edge of a control so it can be found', () => {
    for (const ground of ['canvas', 'surface']) {
      expect(against('control', ground)).toBeGreaterThanOrEqual(3)
    }
  })

  it('draws separators that can be seen', () => {
    for (const ground of ['canvas', 'surface']) {
      expect(against('line', ground)).toBeGreaterThanOrEqual(1.15)
      expect(against('line-strong', ground)).toBeGreaterThanOrEqual(1.4)
    }
  })

  it('tells the parts of the storage bar apart', () => {
    const parts = ['bar-recommended', 'bar-review', 'bar-used', 'bar-free']
    for (let i = 0; i + 1 < parts.length; i++) {
      expect(against(parts[i]!, parts[i + 1]!), `${parts[i]} beside ${parts[i + 1]}`)
        .toBeGreaterThanOrEqual(1.25)
    }
  })
})

it('gives a dark system the same palette as a person who chose dark', () => {
  expect(block(':root:not([data-theme="light"])')).toEqual(THEMES.dark)
})
