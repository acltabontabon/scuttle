/**
 * A small path rasteriser, so the brand assets can be made on any machine
 * without installing one.
 *
 * It understands the path commands the brand uses (M L H V C A Z), fills them
 * or strokes them, and box-filters down from a finer grid. That is all an icon
 * needs, and it is fewer lines than explaining how to install something else.
 */

import { deflateSync } from 'node:zlib'

const CURVE_STEPS = 28

/** A path as straight pieces: `[{ closed, points: [[x, y], …] }, …]`. */
export function flatten(d) {
  const tokens = d.match(/[a-zA-Z]|-?(?:\d*\.\d+|\d+)/g) ?? []
  const subpaths = []
  let at = 0
  let current = null
  let [x, y] = [0, 0]
  let start = [0, 0]
  let command = ''
  const next = () => Number(tokens[at++])
  const to = (px, py) => {
    current.points.push([px, py])
    ;[x, y] = [px, py]
  }

  while (at < tokens.length) {
    if (/^[a-zA-Z]$/.test(tokens[at])) command = tokens[at++]
    switch (command) {
      case 'M':
        ;[x, y] = start = [next(), next()]
        current = { closed: false, points: [[x, y]] }
        subpaths.push(current)
        command = 'L'
        break
      case 'L':
        to(next(), next())
        break
      case 'H':
        to(next(), y)
        break
      case 'V':
        to(x, next())
        break
      case 'C': {
        const [x0, y0] = [x, y]
        const [x1, y1, x2, y2, x3, y3] = [next(), next(), next(), next(), next(), next()]
        for (let step = 1; step <= CURVE_STEPS; step++) {
          const t = step / CURVE_STEPS
          const u = 1 - t
          to(
            u ** 3 * x0 + 3 * u * u * t * x1 + 3 * u * t * t * x2 + t ** 3 * x3,
            u ** 3 * y0 + 3 * u * u * t * y1 + 3 * u * t * t * y2 + t ** 3 * y3,
          )
        }
        break
      }
      case 'A': {
        // Circular arcs only: the brand has no use for tilted ellipses.
        const [r, , , large, sweep, x1, y1] = [next(), next(), next(), next(), next(), next(), next()]
        const [x0, y0] = [x, y]
        const half = Math.hypot(x1 - x0, y1 - y0) / 2
        const radius = Math.max(r, half)
        const away = Math.sqrt(radius ** 2 - half ** 2) * (large === sweep ? -1 : 1)
        const cx = (x0 + x1) / 2 - (away * (y1 - y0)) / (2 * half)
        const cy = (y0 + y1) / 2 + (away * (x1 - x0)) / (2 * half)
        const from = Math.atan2(y0 - cy, x0 - cx)
        let turn = Math.atan2(y1 - cy, x1 - cx) - from
        if (sweep && turn < 0) turn += 2 * Math.PI
        if (!sweep && turn > 0) turn -= 2 * Math.PI
        for (let step = 1; step <= CURVE_STEPS; step++) {
          const angle = from + (turn * step) / CURVE_STEPS
          to(cx + radius * Math.cos(angle), cy + radius * Math.sin(angle))
        }
        break
      }
      case 'Z':
        current.closed = true
        to(...start)
        break
      default:
        throw new Error(`the rasteriser does not know the path command ${command}`)
    }
  }
  return subpaths
}

function rgb(hex) {
  return [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16))
}

function filled(subpaths, side) {
  const edges = subpaths.flatMap(({ points }) =>
    points.map((point, i) => [point, points[(i + 1) % points.length]]),
  )
  const inside = new Uint8Array(side * side)
  for (let row = 0; row < side; row++) {
    const y = row + 0.5
    const crossings = []
    for (const [[ax, ay], [bx, by]] of edges) {
      if (ay <= y !== by <= y) {
        crossings.push([ax + ((y - ay) * (bx - ax)) / (by - ay), by > ay ? 1 : -1])
      }
    }
    crossings.sort((a, b) => a[0] - b[0])
    let winding = 0
    for (let i = 0; i + 1 < crossings.length; i++) {
      winding += crossings[i][1]
      if (winding === 0) continue
      const from = Math.max(0, Math.ceil(crossings[i][0] - 0.5))
      const until = Math.min(side, Math.ceil(crossings[i + 1][0] - 0.5))
      inside.fill(1, row * side + from, row * side + Math.max(from, until))
    }
  }
  return inside
}

/** Stroked with square-cut ends, as `stroke-linecap="butt"` draws them. */
function stroked(subpaths, width, side) {
  const inside = new Uint8Array(side * side)
  const reach = width / 2
  for (const { points, closed } of subpaths) {
    for (let i = 0; i + 1 < points.length; i++) {
      const [ax, ay] = points[i]
      const [bx, by] = points[i + 1]
      const [dx, dy] = [bx - ax, by - ay]
      const length = dx * dx + dy * dy
      if (length === 0) continue
      const left = Math.max(0, Math.floor(Math.min(ax, bx) - reach))
      const right = Math.min(side - 1, Math.ceil(Math.max(ax, bx) + reach))
      const top = Math.max(0, Math.floor(Math.min(ay, by) - reach))
      const bottom = Math.min(side - 1, Math.ceil(Math.max(ay, by) + reach))
      for (let row = top; row <= bottom; row++) {
        for (let column = left; column <= right; column++) {
          const [px, py] = [column + 0.5 - ax, row + 0.5 - ay]
          const along = (px * dx + py * dy) / length
          if (!closed && ((i === 0 && along < 0) || (i === points.length - 2 && along > 1))) continue
          const t = Math.max(0, Math.min(1, along))
          if ((px - t * dx) ** 2 + (py - t * dy) ** 2 <= reach * reach) inside[row * side + column] = 1
        }
      }
    }
  }
  return inside
}

/**
 * Paint `layers` onto a transparent square, `size` pixels a side.
 *
 * A layer is `{ d, fill }` or `{ d, stroke, width }` in a box `view` units
 * wide. A paint is one colour, or two for a gradient from top to bottom.
 */
export function render(layers, view, size) {
  const finer = size >= 512 ? 4 : 8
  const side = size * finer
  const scale = side / view
  const out = new Float64Array(size * size * 4)

  for (const layer of layers) {
    const subpaths = flatten(layer.d).map((sub) => ({
      ...sub,
      points: sub.points.map(([x, y]) => [x * scale, y * scale]),
    }))
    const inside = layer.fill
      ? filled(subpaths, side)
      : stroked(subpaths, layer.width * scale, side)
    const paint = [layer.fill ?? layer.stroke].flat().map(rgb)
    const [upper, lower] = [paint[0], paint.at(-1)]

    for (let y = 0; y < size; y++) {
      const t = (y + 0.5) / size
      const colour = upper.map((value, c) => value + (lower[c] - value) * t)
      for (let x = 0; x < size; x++) {
        let hits = 0
        for (let row = 0; row < finer; row++) {
          const from = (y * finer + row) * side + x * finer
          for (let column = 0; column < finer; column++) hits += inside[from + column]
        }
        if (hits === 0) continue
        const cover = hits / (finer * finer)
        const pixel = (y * size + x) * 4
        const below = out[pixel + 3] * (1 - cover)
        const alpha = cover + below
        for (let c = 0; c < 3; c++) {
          out[pixel + c] = (colour[c] * cover + out[pixel + c] * below) / alpha
        }
        out[pixel + 3] = alpha
      }
    }
  }

  const pixels = Buffer.alloc(size * size * 4)
  for (let i = 0; i < pixels.length; i += 4) {
    for (let c = 0; c < 3; c++) pixels[i + c] = Math.round(out[i + c])
    pixels[i + 3] = Math.round(out[i + 3] * 255)
  }
  return pixels
}

const CRC = Uint32Array.from({ length: 256 }, (_, n) => {
  let c = n
  for (let bit = 0; bit < 8; bit++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
  return c
})

function chunk(type, data) {
  const body = Buffer.concat([Buffer.from(type), data])
  let crc = ~0
  for (const byte of body) crc = CRC[(crc ^ byte) & 255] ^ (crc >>> 8)
  const framed = Buffer.alloc(body.length + 8)
  framed.writeUInt32BE(data.length, 0)
  body.copy(framed, 4)
  framed.writeUInt32BE(~crc >>> 0, body.length + 4)
  return framed
}

/** RGBA pixels as a PNG file. */
export function png(pixels, size) {
  const row = size * 4
  const raw = Buffer.alloc((row + 1) * size)
  for (let y = 0; y < size; y++) pixels.copy(raw, y * (row + 1) + 1, y * row, (y + 1) * row)
  const header = Buffer.alloc(13)
  header.writeUInt32BE(size, 0)
  header.writeUInt32BE(size, 4)
  header.set([8, 6, 0, 0, 0], 8)
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ])
}

/**
 * Several sizes as one Windows icon. Only the largest may be a PNG; older
 * parts of Windows, and installers, expect bitmaps for the rest.
 */
export function ico(images) {
  const encoded = images.map(({ pixels, size }) => {
    if (size >= 256) return png(pixels, size)
    const maskRow = Math.ceil(size / 32) * 4
    const bitmap = Buffer.alloc(40 + size * size * 4 + maskRow * size)
    bitmap.writeUInt32LE(40, 0)
    bitmap.writeInt32LE(size, 4)
    bitmap.writeInt32LE(size * 2, 8)
    bitmap.writeUInt16LE(1, 12)
    bitmap.writeUInt16LE(32, 14)
    bitmap.writeUInt32LE(size * size * 4 + maskRow * size, 20)
    for (let y = 0; y < size; y++) {
      for (let x = 0; x < size; x++) {
        const from = ((size - 1 - y) * size + x) * 4
        const to = 40 + (y * size + x) * 4
        bitmap[to] = pixels[from + 2]
        bitmap[to + 1] = pixels[from + 1]
        bitmap[to + 2] = pixels[from]
        bitmap[to + 3] = pixels[from + 3]
        if (pixels[from + 3] === 0) {
          bitmap[40 + size * size * 4 + y * maskRow + (x >> 3)] |= 0x80 >> (x & 7)
        }
      }
    }
    return bitmap
  })
  const directory = Buffer.alloc(6 + 16 * images.length)
  directory.writeUInt16LE(1, 2)
  directory.writeUInt16LE(images.length, 4)
  let offset = directory.length
  images.forEach(({ size }, i) => {
    const entry = 6 + 16 * i
    directory[entry] = directory[entry + 1] = size % 256
    directory.writeUInt16LE(1, entry + 4)
    directory.writeUInt16LE(32, entry + 6)
    directory.writeUInt32LE(encoded[i].length, entry + 8)
    directory.writeUInt32LE(offset, entry + 12)
    offset += encoded[i].length
  })
  return Buffer.concat([directory, ...encoded])
}
