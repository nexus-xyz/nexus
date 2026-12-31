import { createReadStream } from 'node:fs'
import { normalize } from 'node:path'
import { pipeline } from 'node:stream/promises'
import { createGunzip } from 'node:zlib'
import type { LatexSpot } from '@shared/contract/latex'

interface Hit {
  line: number
  score: number
  x: number
  baseline: number
  spot: LatexSpot
}
type Target = { source: string; line: number } | { page: number; x: number; y: number }

// Tectonic records scaled TeX points from the top left, including the one-inch origin.
const point = 72 / (72.27 * 65536)
const record = /^[(xgkhr$](\d+),(\d+)(?:,\d+)?:(-?\d+),(-?\d+)(?::(-?\d+),(-?\d+),(-?\d+))?/

async function scan(file: string, target?: Target) {
  const sources = new Map<number, string>()
  // An Input record can follow its first page. Keep just the best candidate for each tag.
  const hits = new Map<number, Hit>()
  const boxes: string[] = []
  let lastText: { tag: number; line: number; baseline: number } | undefined
  let margin: { baseline: number; center: number } | undefined
  let page = 0
  let scale = point
  let unit = 1
  let magnification = 1000
  let offsetX = 0
  let offsetY = 0
  function visit(row: string) {
    if (row.startsWith('Input:')) {
      const end = row.indexOf(':', 6)
      if (end > 6 && end + 1 < row.length) sources.set(+row.slice(6, end), normalize(row.slice(end + 1)))
      return
    }
    if (!target) return
    if (row[0] === '{') {
      lastText = undefined
      margin = undefined
      boxes.length = 0
      page = +row.slice(1)
      scale = point * unit * magnification / 1000
      return
    }
    if (row[0] === '}') {
      // Later pages cannot improve an exact line or a completed reverse jump.
      // An unknown tag can still get its Input record after the page.
      if ('page' in target) return page === target.page && [...hits.keys()].every(tag => sources.has(tag))
      return [...hits].some(([tag, hit]) => hit.score === 0 && sources.get(tag) === target.source)
    }
    if (!page) {
      if (row.startsWith('Unit:')) unit = +row.slice(5)
      if (row.startsWith('Magnification:')) magnification = +row.slice(14)
      if (row.startsWith('X Offset:')) offsetX = +row.slice(9)
      if (row.startsWith('Y Offset:')) offsetY = +row.slice(9)
      return
    }
    if ('page' in target && page !== target.page) return
    if ('line' in target) {
      if (row[0] === '(') boxes.push(row)
      if (row[0] === ')') {
        boxes.pop()
        return
      }
    }
    // Most records have nothing to do with this jump. Avoid parsing their coordinates.
    const comma = row.indexOf(',')
    if (comma < 2) return
    const tag = Number(row.slice(1, comma))
    if ('source' in target && sources.has(tag) && sources.get(tag) !== target.source) return
    const line = parseInt(row.slice(comma + 1), 10)
    if (!line) return
    const previous = hits.get(tag)
    const distance = 'line' in target ? Math.abs(target.line - line) : 0
    if ('line' in target && previous && distance > previous.score) return
    const match = record.exec(row)
    if (!match) return
    const x = (Number(match[3]) + offsetX) * scale
    const baseline = (Number(match[4]) + offsetY) * scale
    const width = Number(match[5] ?? 0) * scale
    const height = Number(match[6] ?? 0) * scale
    const depth = Number(match[7] ?? 0) * scale
    if (row[0] === '(' && (width <= 0 || height <= 0)) return
    // Prefer a text position to the enclosing line box, which often names the end of the paragraph.
    const penalty = row[0] === '(' ? 0.5 : row[0] === 'x' || row[0] === 'g' ? 0 : 0.25
    // At the left margin the box can name the paragraph's last line. Use the text
    // across the middle of the marked line instead of the previous line's baseline.
    if ('page' in target && row[0] === '(' && target.x >= x && target.x < x + height &&
        target.y >= (Number(match[4]) + offsetY - Number(match[6])) * scale && target.y <= baseline + depth) {
      margin = { baseline, center: x + width / 2 }
    }
    let score = 'line' in target ? distance + penalty :
      (target.x - x) ** 2 + (target.y - baseline) ** 2 + penalty
    // Page decorations can share a source line with the next paragraph. Prefer
    // repeated text positions on one baseline to isolated page numbers and glue.
    if ('line' in target && boxes.length && !penalty) {
      if (row[0] !== 'x' || lastText?.tag !== tag || lastText.line !== line || lastText.baseline !== baseline) score += 0.125
      if (row[0] === 'x') lastText = { tag, line, baseline }
    }
    if (margin?.baseline === baseline && (!penalty || row[0] === 'k')) score = -1 / (1 + Math.abs(x - margin.center))
    if (previous && score > previous.score) return
    if ('line' in target) {
      // Adjacent lines share glue at a figure boundary. Prefer the left edge on the first baseline.
      if (previous && score === previous.score && (page !== previous.spot.page || baseline !== previous.baseline || x >= previous.x)) return
    }
    let spot = { page, x, y: baseline - height, width, height: height + depth }
    // A text record identifies the line, but only its enclosing box has bounds.
    if ('line' in target && (!width || !spot.height)) {
      for (let i = boxes.length - 1; i >= 0; i--) {
        const box = record.exec(boxes[i]!)
        if (!box || !(Number(box[5]) > 0 && Number(box[6]) > 0)) continue
        spot = {
          page, x: (Number(box[3]) + offsetX) * scale, y: (Number(box[4]) + offsetY - Number(box[6])) * scale,
          width: Number(box[5]) * scale, height: (Number(box[6]) + Number(box[7])) * scale,
        }
        if (spot.width >= spot.height) break
      }
      if (boxes.length && (!spot.width || !spot.height)) score += 0.25
      if (previous && score > previous.score) return
    }
    hits.set(tag, { line, score, x, baseline, spot })
  }

  let found = false
  await pipeline(createReadStream(file), createGunzip({ chunkSize: 32768 }).setEncoding('utf8'), async (chunks) => {
    let tail = ''
    for await (const chunk of chunks) {
      const block = tail + chunk
      // Collecting dependencies needs only the sparse Input records, even after the first page.
      const rows = !target && !block.includes('Input:') ? [] : block.split('\n')
      tail = rows.pop() ?? block.slice(block.lastIndexOf('\n') + 1)
      if (tail.length > 65536) throw new Error('Invalid SyncTeX record')
      for (const row of rows) {
        if (visit(row)) {
          found = true
          return
        }
      }
    }
    if (tail) visit(tail)
  }).catch(error => {
    // Ending the async iterator early closes the remaining gzip stream.
    if (!found || error.code !== 'ABORT_ERR') throw error
  })
  let best: (Hit & { source: string }) | undefined
  for (const [tag, source] of sources) {
    if (target && 'source' in target && source !== target.source) continue
    const hit = hits.get(tag)
    if (hit && (!best || hit.score < best.score)) best = { ...hit, source }
  }
  return { best, sources }
}

export async function toPdf(file: string, source: string, line: number): Promise<LatexSpot | null> {
  const { best } = await scan(file, { source: normalize(source), line })
  return best?.spot ?? null
}

export async function toSource(file: string, page: number, x: number, y: number): Promise<{ source: string; line: number } | null> {
  const { best } = await scan(file, { page, x, y })
  return best ? { source: best.source, line: best.line } : null
}

export async function inputsIn(file: string): Promise<string[]> {
  return [...new Set((await scan(file)).sources.values())]
}
