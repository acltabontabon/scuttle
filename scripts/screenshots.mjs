#!/usr/bin/env node
/**
 * Takes the pictures of the interface in docs/media, for the README and the
 * website: the real frontend in the design workbench, over invented data.
 *
 *   npm run dev                       in one terminal
 *   npm run screenshots               in another, or with names: -- overview
 *
 * `social` is the picture that links to the website show.
 *
 * It drives an installed Chrome with a profile of its own that is thrown away
 * afterwards, and needs `cwebp` (from the `webp` package) to compress.
 */
import { execFile } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { promisify } from 'node:util'

const run = promisify(execFile)
const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const media = join(root, 'docs/media')
const from = process.env.WORKBENCH ?? 'http://localhost:5273'
const chrome = [
  process.env.CHROME,
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  '/usr/bin/google-chrome',
].find((path) => path && existsSync(path))
if (!chrome) throw new Error('No Chrome found. Name one with CHROME=…')

/** Points, not pixels: the size the window opens at. */
const WINDOW = [1120, 740]
const SHOTS = {
  overview: 'page=overview',
  developer: 'page=developer&project=/Users/sam/Code/silakbo&picked=b2,b3,b4',
  agents: 'page=developer&part=agents',
  cleanup: 'page=cleanup&profile=deep_review&detail=b2&picked=b2,b3,b4,w1',
  review: 'page=cleanup&profile=recommended&review=recommended',
  quarantine: 'page=quarantine',
  history: 'page=history',
}

const work = mkdtempSync(join(tmpdir(), 'scuttle-shots-'))
mkdirSync(media, { recursive: true })
const asked = process.argv.slice(2)

/** Chrome, with a profile of its own, looking at one page. */
const look = (address, png, [width, height], scale) =>
  run(chrome, [
    '--headless=new',
    `--user-data-dir=${png}.profile`,
    '--no-first-run',
    '--disable-extensions',
    '--allow-file-access-from-files',
    '--hide-scrollbars',
    `--force-device-scale-factor=${scale}`,
    `--window-size=${width},${height}`,
    '--virtual-time-budget=3000',
    `--screenshot=${png}`,
    address,
  ], { timeout: 60_000 })

async function shoot(name, query, theme) {
  const file = `${name}-${theme}`
  const png = join(work, `${file}.png`)
  await look(`${from}/preview.html?focus&still&data=whole&theme=${theme}&${query}`, png, WINDOW, 2)
  const webp = join(media, `${file}.webp`)
  await run('cwebp', ['-quiet', '-q', '86', '-m', '6', png, '-o', webp])
  console.log(`${file}.webp  ${Math.round(statSync(webp).size / 1024)} KB`)
}

const left = Object.entries(SHOTS)
  .filter(([name]) => asked.length === 0 || asked.includes(name))
  .flatMap(([name, query]) => ['light', 'dark'].map((theme) => [name, query, theme]))
// A few browsers at a time, each with a profile of its own.
const shooter = async () => {
  for (let next = left.shift(); next; next = left.shift()) await shoot(...next)
}
try {
  await Promise.all(Array.from({ length: 4 }, shooter))
  // Last: it shows one of the pictures above.
  if (asked.length === 0 || asked.includes('social')) {
    const social = join(root, 'www/public/social.png')
    const png = join(work, 'social.png')
    await look(pathToFileURL(join(root, 'brand/social.html')).href, png, [1200, 630], 1)
    copyFileSync(png, social)
    console.log(`social.png  ${Math.round(statSync(social).size / 1024)} KB`)
  }
} finally {
  rmSync(work, { recursive: true, force: true })
}
