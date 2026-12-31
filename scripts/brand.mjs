#!/usr/bin/env node
/**
 * Everything that carries Scuttle's mark, from one drawing.
 *
 *   node scripts/brand.mjs            write all of it
 *   node scripts/brand.mjs --sheet    also write a contact sheet to look at
 *
 * Run by hand, not by the build: what it writes is committed. The macOS icon
 * needs `iconutil`, which only macOS has; elsewhere that one file is left as
 * it is.
 *
 * The mark is a crab seen from above. Its claws are square brackets, its shell
 * is the block between them, and its legs are cut away from the shell so that
 * the whole of it still reads in one colour at sixteen pixels.
 */

import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { ico, png, render } from './lib/raster.mjs'

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..')
const at = (...parts) => join(ROOT, ...parts)

export const GRAPHITE = ['#26302d', '#121716']
export const EMERALD = '#3ecf9b'
export const EMERALD_DEEP = '#0b7a5b'
export const INK = '#151a18'
export const PAPER = '#f3f5f1'

// ---------------------------------------------------------------------------
// The mark, on a 64 by 64 grid
// ---------------------------------------------------------------------------

const mirrored = (points) => points.map(([x, y]) => [64 - x, y])
const outline = (points) => `M${points.map((p) => p.join(' ')).join('L')}Z`

/** Half of the claws and shell, from the tip of a claw to the middle below. */
const BODY = [
  [27, 7], [27, 15], [17.3, 15], [13, 19.3], [13, 27.2], [20.6, 32.7], [25, 29],
]
const SIDE = [
  [23, 50], [15, 42], [15, 38.5], [5, 31.2], [5, 16], [14, 7],
]
const LEG = [
  [12.4, 43.2], [17.6, 48.4], [13, 52.2], [13, 59], [5, 59], [5, 48.6],
]

/** Heavier, and on the pixel grid of a 16-pixel icon. */
const SMALL_BODY = [
  [28, 8], [28, 16], [18, 16], [13, 21], [13, 28], [21, 34], [25, 30],
]
const SMALL_SIDE = [
  [22, 51], [15, 44], [15, 40], [4, 32], [4, 19], [15, 8],
]
const SMALL_LEG = [
  [11, 45], [18, 51], [13, 55], [13, 60], [4, 60], [4, 50],
]

function drawing(body, side, leg) {
  return [
    outline([...body, ...mirrored(body).reverse(), ...mirrored(side).reverse(), ...side]),
    outline(leg),
    outline(mirrored(leg)),
  ].join('')
}

export const MARK = drawing(BODY, SIDE, LEG)
export const MARK_SMALL = drawing(SMALL_BODY, SMALL_SIDE, SMALL_LEG)

function placed(d, scale, dx, dy) {
  return d.replace(
    /(-?[\d.]+) (-?[\d.]+)/g,
    (_, x, y) => `${+(x * scale + dx).toFixed(2)} ${+(y * scale + dy).toFixed(2)}`,
  )
}

// ---------------------------------------------------------------------------
// The word, drawn rather than typeset: no font to license or to be missing
// ---------------------------------------------------------------------------

const PEN = 5.6
const LETTERS = [
  // [advance, strokes], on a baseline at 48 with lowercase starting at 20
  [29.5, 'M24.2 18.2C23.2 13.8 19.6 11.6 14.4 11.6C8.8 11.6 5 14.5 5 19C5 24 9.2 25.8 14.8 27.2C21.2 28.8 25.4 30.8 25.4 36.4C25.4 41.8 21 45.4 14.4 45.4C8.2 45.4 4.2 42.6 3.2 37.6'],
  [26.5, 'M24 29.6C22.6 25.2 19.2 22.6 14.6 22.6C8.2 22.6 3.8 27.2 3.8 34C3.8 40.8 8.2 45.4 14.6 45.4C19.2 45.4 22.6 42.8 24 38.4'],
  [28, 'M4.8 20V36.2C4.8 42 7.8 45.4 13 45.4C18.6 45.4 22.6 41.6 22.6 35.6M22.6 20V48'],
  [19.5, 'M8.8 12.6V38.6C8.8 43.2 10.8 45.2 15 45.2H18.4M2.2 22.6H18.2'],
  [20, 'M8.8 12.6V38.6C8.8 43.2 10.8 45.2 15 45.2H18.4M2.2 22.6H18.2'],
  [12.5, 'M5.6 8V48'],
  [28, 'M4 34.8H24.6C24.6 27.4 20.6 22.6 14.4 22.6C8.2 22.6 3.8 27.2 3.8 34C3.8 40.8 8.2 45.4 14.6 45.4C19 45.4 22.4 43.4 23.9 39.6'],
]

function shifted(d, dx) {
  let axis = 0
  let command = ''
  return d.replace(/[A-Z]|-?[\d.]+/g, (token) => {
    if (/[A-Z]/.test(token)) {
      command = token
      axis = 0
      return token
    }
    const across = command === 'H' || (command !== 'V' && axis++ % 2 === 0)
    return `${across ? +(Number(token) + dx).toFixed(2) : token} `
  }).trim().replace(/ +/g, ' ').replace(/ ?([A-Z]) ?/g, '$1')
}

function word(dx = 0) {
  let x = dx
  const strokes = LETTERS.map(([advance, d]) => {
    const letter = shifted(d, x)
    x += advance
    return letter
  })
  return { d: strokes.join(''), width: x - dx }
}

// ---------------------------------------------------------------------------
// Compositions
// ---------------------------------------------------------------------------

/** The corner macOS and iOS use, near enough: a superellipse. */
function tile(from, size) {
  const half = size / 2
  const points = Array.from({ length: 160 }, (_, i) => {
    const angle = (i / 160) * 2 * Math.PI
    const on = (v) => half + half * Math.sign(v) * Math.abs(v) ** (2 / 5)
    return [
      +(from + on(Math.cos(angle))).toFixed(2),
      +(from + on(Math.sin(angle))).toFixed(2),
    ]
  })
  return outline(points)
}

/** A plain rounded square, which is what Windows draws around things. */
function roundedSquare(from, size, r) {
  const to = from + size
  return (
    `M${from + r} ${from}H${to - r}A${r} ${r} 0 0 1 ${to} ${from + r}V${to - r}` +
    `A${r} ${r} 0 0 1 ${to - r} ${to}H${from + r}A${r} ${r} 0 0 1 ${from} ${to - r}` +
    `V${from + r}A${r} ${r} 0 0 1 ${from + r} ${from}Z`
  )
}

function centred(d, scale) {
  return placed(d, scale, 512 - 32 * scale, 512 - 33 * scale)
}

/** Apple's grid: the tile fills 824 of 1024, and the rest is room for a shadow. */
const MAC = [
  { d: tile(100, 824), fill: GRAPHITE },
  { d: centred(MARK, 9), fill: EMERALD },
]
/** Windows has no such grid and draws the icon as large as it is. */
const WINDOWS = [
  { d: roundedSquare(24, 976, 212), fill: GRAPHITE },
  { d: centred(MARK, 10.8), fill: EMERALD },
]
const WINDOWS_SMALL = [
  { d: roundedSquare(0, 1024, 208), fill: GRAPHITE },
  { d: centred(MARK_SMALL, 12.6), fill: EMERALD },
]
/** Home screens cut their own corners. */
const FULL = [
  { d: 'M0 0H1024V1024H0Z', fill: GRAPHITE },
  { d: centred(MARK, 10.4), fill: EMERALD },
]

function svg(width, height, layers, title = 'Scuttle') {
  const gradients = []
  const shapes = layers.map((layer) => {
    const paint = layer.fill ?? layer.stroke
    let colour = paint
    if (Array.isArray(paint)) {
      const id = `g${gradients.length}`
      gradients.push(
        `<linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${paint[0]}"/>` +
          `<stop offset="1" stop-color="${paint[1]}"/></linearGradient>`,
      )
      colour = `url(#${id})`
    }
    return layer.fill
      ? `<path fill="${colour}" d="${layer.d}"/>`
      : `<path fill="none" stroke="${colour}" stroke-width="${layer.width}" stroke-linejoin="round" d="${layer.d}"/>`
  })
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" role="img" aria-label="${title}">` +
    `${gradients.length ? `<defs>${gradients.join('')}</defs>` : ''}${shapes.join('')}</svg>\n`
  )
}

function lockup(mark, ink) {
  const letters = word(80)
  return svg(Math.ceil(80 + letters.width), 64, [
    { d: MARK, fill: mark },
    { d: letters.d, stroke: ink, width: PEN },
  ])
}

function wordmark(ink) {
  const letters = word(0)
  return svg(Math.ceil(letters.width), 64, [{ d: letters.d, stroke: ink, width: PEN }])
}

/** A favicon has to work on a light tab strip and on a dark one. */
const favicon =
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><style>path{fill:${EMERALD_DEEP}}` +
  `@media(prefers-color-scheme:dark){path{fill:${EMERALD}}}</style><path d="${MARK_SMALL}"/></svg>\n`

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

function write(path, data) {
  mkdirSync(dirname(at(path)), { recursive: true })
  writeFileSync(at(path), data)
  console.log(`  ${path}`)
}

const picture = (layers, view, size) => png(render(layers, view, size), size)
const windowsAt = (size) => (size <= 48 ? WINDOWS_SMALL : WINDOWS)

function main() {
  write('brand/symbol.svg', svg(64, 64, [{ d: MARK, fill: EMERALD_DEEP }]))
  write('brand/symbol-dark.svg', svg(64, 64, [{ d: MARK, fill: EMERALD }]))
  write('brand/symbol-black.svg', svg(64, 64, [{ d: MARK, fill: '#000000' }]))
  write('brand/symbol-white.svg', svg(64, 64, [{ d: MARK, fill: '#ffffff' }]))
  write('brand/symbol-small.svg', svg(64, 64, [{ d: MARK_SMALL, fill: EMERALD_DEEP }]))
  write('brand/wordmark.svg', wordmark(INK))
  write('brand/wordmark-dark.svg', wordmark(PAPER))
  write('brand/logo.svg', lockup(EMERALD_DEEP, INK))
  write('brand/logo-dark.svg', lockup(EMERALD, PAPER))
  write('brand/app-icon-macos.svg', svg(1024, 1024, MAC))
  write('brand/app-icon-windows.svg', svg(1024, 1024, WINDOWS))

  // Tauri reads the PNGs for windows and on Linux, the .icns and .ico for the
  // rest.
  write('src-tauri/icons/32x32.png', picture(WINDOWS_SMALL, 1024, 32))
  write('src-tauri/icons/128x128.png', picture(WINDOWS, 1024, 128))
  write('src-tauri/icons/128x128@2x.png', picture(WINDOWS, 1024, 256))
  write('src-tauri/icons/icon.png', picture(MAC, 1024, 1024))
  write(
    'src-tauri/icons/icon.ico',
    ico([16, 20, 24, 32, 40, 48, 64, 128, 256].map((size) => ({
      size,
      pixels: render(windowsAt(size), 1024, size),
    }))),
  )
  macIcon()

  for (const [name, colour] of [
    ['template', '#000000'],
    ['dark', INK],
    ['light', PAPER],
  ]) {
    const layers = [{ d: MARK_SMALL, fill: colour }]
    write(`src-tauri/icons/tray/tray-${name}.png`, picture(layers, 64, 16))
    write(`src-tauri/icons/tray/tray-${name}@2x.png`, picture(layers, 64, 32))
  }

  write('www/public/favicon.svg', favicon)
  write('www/public/favicon.ico', ico([16, 32, 48].map((size) => ({
    size,
    pixels: render(WINDOWS_SMALL, 1024, size),
  }))))
  write('www/public/icon-180.png', picture(FULL, 1024, 180))

  if (process.argv.includes('--sheet')) sheet()
}

function macIcon() {
  if (process.platform !== 'darwin') {
    console.log('  (src-tauri/icons/icon.icns needs macOS; left as it is)')
    return
  }
  const folder = mkdtempSync(join(tmpdir(), 'scuttle-icon-'))
  const set = join(folder, 'Scuttle.iconset')
  mkdirSync(set)
  try {
    for (const size of [16, 32, 128, 256, 512]) {
      writeFileSync(join(set, `icon_${size}x${size}.png`), picture(macAt(size), 1024, size))
      writeFileSync(join(set, `icon_${size}x${size}@2x.png`), picture(macAt(size * 2), 1024, size * 2))
    }
    execFileSync('iconutil', ['-c', 'icns', set, '-o', at('src-tauri/icons/icon.icns')])
    console.log('  src-tauri/icons/icon.icns')
  } finally {
    rmSync(folder, { recursive: true, force: true })
  }
}

/** Below 64 pixels the margin costs more than it gives. */
function macAt(size) {
  return size >= 64
    ? MAC
    : [
        { d: tile(56, 912), fill: GRAPHITE },
        { d: centred(MARK_SMALL, 11.4), fill: EMERALD },
      ]
}

/** Every size side by side, each on the ground it will be seen on. */
function sheet() {
  const sizes = [16, 24, 32, 48, 64, 128, 256, 512]
  const image = (layers, view, size) =>
    `<img width="${size}" height="${size}" src="data:image/png;base64,${picture(layers, view, size).toString('base64')}">`
  const row = (ground, draw) =>
    `<div style="background:${ground};padding:24px;display:flex;gap:24px;align-items:end">${sizes.map(draw).join('')}</div>`
  write(
    'brand/sheet.html',
    `<!doctype html><title>Scuttle marks</title><body style="margin:0">` +
      row('#ffffff', (size) => image(macAt(size), 1024, size)) +
      row('#1b1f1e', (size) => image(windowsAt(size), 1024, size)) +
      row('#ffffff', (size) => image([{ d: size < 48 ? MARK_SMALL : MARK, fill: EMERALD_DEEP }], 64, size)) +
      row('#121716', (size) => image([{ d: size < 48 ? MARK_SMALL : MARK, fill: EMERALD }], 64, size)) +
      `<div style="padding:32px;background:#fff">${lockup(EMERALD_DEEP, INK)}</div>` +
      `<div style="padding:32px;background:#121716">${lockup(EMERALD, PAPER)}</div></body>`,
  )
}

main()
