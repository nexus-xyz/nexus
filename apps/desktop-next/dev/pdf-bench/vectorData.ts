// pdf.js packs DrawOPS and their coordinates into one Float32Array.
const commands = ['M', 'L', 'C', 'Q', 'Z']
const coordinates = [2, 2, 6, 4, 0]

export function pathData(data: Float32Array) {
  let path = ''
  for (let i = 0; i < data.length;) {
    const op = data[i++]!
    const count = coordinates[op]
    if (count === undefined || i + count > data.length) throw new Error('Invalid PDF path')
    path += commands[op] + data.subarray(i, i + count).join(' ')
    i += count
  }
  return path
}

type Glyph = { fontChar: string; width: number; isSpace?: boolean }
type Spacing = { size: number; unit: number; char: number; word: number; horizontal: number }

export function textRuns(glyphs: (Glyph | number)[], s: Spacing) {
  const runs: { x: number; text: string }[] = []
  let x = 0
  let run
  for (const glyph of glyphs) {
    if (typeof glyph === 'number') {
      x -= glyph * s.size * s.horizontal / 1000
      run = undefined
      continue
    }
    if (!run) {
      run = { x, text: '' }
      runs.push(run)
    }
    run.text += glyph.fontChar
    const spacing = s.char + (glyph.isSpace ? s.word : 0)
    x += (glyph.width * s.size * s.unit + spacing) * s.horizontal
    if (spacing) run = undefined
  }
  return { runs, advance: x }
}

export const CHANNEL_THRESHOLD = 32

export function difference(a: Uint8ClampedArray, b: Uint8ClampedArray) {
  if (!a.length || a.length !== b.length || a.length % 4) throw new Error('Mismatched RGBA samples')
  const sums = [0, 0, 0, 0]
  let changed = 0
  for (let i = 0; i < a.length; i += 4) {
    let peak = 0
    for (let c = 0; c < 4; c++) {
      const delta = Math.abs(a[i + c]! - b[i + c]!)
      sums[c]! += delta
      peak = Math.max(peak, delta)
    }
    if (peak > CHANNEL_THRESHOLD) changed++
  }
  const pixels = a.length / 4
  return { meanAbsoluteRGBA: sums.map(sum => sum / pixels), fractionOverThreshold: changed / pixels }
}
