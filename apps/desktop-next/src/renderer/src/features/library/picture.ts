import type { BoardShape, DocBlock, Preview, SheetCell } from '@shared/rest/library'
import { wash } from './Art'

// A doc, a sheet or a whiteboard on a card, drawn once into a picture. As elements each was up to 160 pieces, and to
// work out their styles took half of a scroll: 40 stops of over 50 ms on a slow computer, and none without them.

type Drawable = Exclude<Preview, { kind: 'picture' }>
type Pen = OffscreenCanvasRenderingContext2D

const SANS = 'Inter, system-ui, sans-serif'
const MONO = '"Geist Mono", ui-monospace, monospace'
const color = (name: string) => `var(--color-${name})`

/** The lines that the words break into. Chinese and Japanese break between any two letters. */
export function linesOf(text: string, width: number, measure: (words: string) => number): string[] {
  const lines: string[] = []
  for (const part of text.split('\n')) {
    let line = ''
    for (const word of part.match(/[\p{sc=Han}\p{sc=Hira}\p{sc=Kana}][、。，．！？」）]*\s*|[^\s\p{sc=Han}\p{sc=Hira}\p{sc=Kana}]+\s*|\s+/gu) ?? []) {
      if (measure((line + word).trimEnd()) <= width) {
        line += word
        continue
      }
      if (line) lines.push(line.trimEnd())
      line = ''
      // One that is wider than the line breaks where it must.
      if (measure(word.trimEnd()) <= width) line = word
      else
        for (const letter of word) {
          if (line && measure(line + letter) > width) {
            lines.push(line)
            line = ''
          }
          line += letter
        }
    }
    lines.push(line.trimEnd())
  }
  return lines
}
/** The first letter says it, as `dir="auto"` does. */
export const rightToLeft = (text: string) => /[\p{sc=Arab}\p{sc=Hebr}\p{sc=Syrc}\p{sc=Thaa}]/u.test(/\p{L}/u.exec(text)?.[0] ?? '')

/** What a colour of the theme is now. A canvas does not know `var()`. */
function inks() {
  const probe = document.createElement('i')
  probe.hidden = true
  document.body.append(probe)
  const known = new Map<string, string>()
  return {
    of(wanted: string) {
      let is = known.get(wanted)
      if (!is) {
        probe.style.color = wanted
        known.set(wanted, (is = getComputedStyle(probe).color))
      }
      return is
    },
    end: () => probe.remove(),
  }
}
type Ink = (wanted: string) => string
type Size = readonly [wide: number, high: number]

const measured = (pen: Pen) => (words: string) => pen.measureText(words).width
/** Its middle is at `y`, as in a line of its own height. Its foot stands on a whole pixel of the screen, or it is blurred. */
function write(pen: Pen, words: string, x: number, y: number) {
  pen.textBaseline = 'alphabetic'
  const { fontBoundingBoxAscent: up, fontBoundingBoxDescent: under } = pen.measureText('x')
  const { d, f } = pen.getTransform()
  pen.fillText(words, x, (Math.round((y + (up - under) / 2) * d + f) - f) / d)
}

/** Lines on whole pixels of the screen. One that is thinner than a pixel is a pixel wide, and that much fainter. */
function lineAcross(pen: Pen, x: number, y: number, long: number) {
  const { d } = pen.getTransform()
  pen.globalAlpha = Math.min(1, d)
  pen.fillRect(x, Math.round(y * d) / d, long, Math.max(1, Math.round(d)) / d)
  pen.globalAlpha = 1
}
function lineDown(pen: Pen, x: number, y: number, long: number) {
  const { a } = pen.getTransform()
  pen.globalAlpha = Math.min(1, a)
  pen.fillRect(Math.round(x * a) / a, y, Math.max(1, Math.round(a)) / a, long)
  pen.globalAlpha = 1
}

const [SIDE, TOP] = [36, 32]
/** Size, line, weight, colour, room above and below, and how far in. */
const BLOCK: Record<Exclude<DocBlock['is'], 'line'>, [size: number, line: number, weight: number, color: string, above: number, below: number, inset: number]> = {
  h1: [24, 32, 600, 'foreground', 0, 8, 0],
  h2: [16, 24, 600, 'foreground', 12, 4, 0],
  p: [14, 22, 400, 'muted-foreground', 0, 8, 0],
  li: [14, 22, 400, 'muted-foreground', 0, 4, 20],
  quote: [14, 22, 400, 'faint', 0, 8, 14],
  code: [13, 18, 400, 'muted-foreground', 0, 0, 0],
  row: [14, 22, 400, 'muted-foreground', 4, 5, 0],
}
function doc(pen: Pen, ink: Ink, [across, down]: Size, blocks: readonly DocBlock[]) {
  const wide = across - SIDE * 2
  let y = TOP
  /** The room under the last one and over the next are one, as on a page. */
  let under = 0
  const rule = (at: number) => {
    pen.fillStyle = ink(color('border'))
    lineAcross(pen, SIDE, at, wide)
  }
  for (const { is, text } of blocks) {
    if (y > down) return
    if (is === 'line') {
      y += Math.max(0, 12 - under)
      rule(y)
      y += 13
      under = 12
      continue
    }
    const [size, high, weight, tone, above, below, inset] = BLOCK[is]
    if (is === 'h2') y += Math.max(0, above - under)
    else y += above
    pen.font = `${weight} ${size}px ${is === 'code' ? MONO : SANS}`
    const back = rightToLeft(text)
    pen.direction = back ? 'rtl' : 'ltr'
    pen.textAlign = 'start'
    const x = back ? across - SIDE - inset : SIDE + inset
    const from = y
    for (const [n, line] of (is === 'code' || is === 'row' ? [text] : linesOf(text, wide - inset, measured(pen))).entries()) {
      if (y > down) break
      if (is === 'li' && !n) {
        pen.fillStyle = ink(color('faint'))
        write(pen, '•', back ? x + 14 : x - 14, y + high / 2)
      }
      pen.fillStyle = ink(color(tone))
      pen.save()
      pen.beginPath()
      pen.rect(SIDE, y - 4, wide, high + 8)
      pen.clip()
      write(pen, line, x, y + high / 2)
      pen.restore()
      y += high
    }
    if (is === 'quote') {
      pen.fillStyle = ink(color('border'))
      pen.fillRect(back ? across - SIDE - 2 : SIDE, from, 2, y - from)
    }
    if (is === 'row') rule(y + 4)
    y += below
    under = below
  }
}

const [HEAD, GUTTER, ROW] = [24, 28, 28]
function sheet(pen: Pen, ink: Ink, [across]: Size, rows: readonly SheetCell[][]) {
  const columns = rows[0]!.length
  const wide = (across - GUTTER) / columns
  const high = HEAD + rows.length * ROW
  pen.fillStyle = ink(color('muted'))
  pen.fillRect(0, 0, across, HEAD)
  pen.fillRect(0, 0, GUTTER, high)
  pen.fillStyle = ink(color('border'))
  for (let n = 0; n <= rows.length; n++) lineAcross(pen, 0, HEAD + n * ROW - 1, across)
  for (let n = 0; n <= columns; n++) lineDown(pen, GUTTER + n * wide - 1, 0, high)
  pen.font = `400 12px ${SANS}`
  pen.fillStyle = ink(color('faint'))
  pen.textAlign = 'center'
  for (let n = 0; n < columns; n++) write(pen, String.fromCharCode(65 + n), GUTTER + (n + 0.5) * wide, HEAD / 2)
  for (let n = 0; n < rows.length; n++) write(pen, String(n + 1), GUTTER / 2, HEAD + (n + 0.5) * ROW)
  for (const [n, row] of rows.entries())
    for (const [at, cell] of row.entries()) {
      const [x, y, room] = [GUTTER + at * wide + 8, HEAD + n * ROW, wide - 17]
      if (cell.formula) {
        pen.fillStyle = ink(color('selected'))
        pen.beginPath()
        pen.roundRect(x + room * 0.4, y + 10, room * 0.6, 8, 4)
        pen.fill()
        continue
      }
      if (!cell.text) continue
      pen.font = `${cell.bold ? 600 : 400} 13px ${SANS}`
      pen.fillStyle = ink(color('foreground'))
      pen.direction = 'ltr'
      pen.textAlign = cell.number ? 'right' : 'left'
      let text = cell.text
      if (pen.measureText(text).width > room) {
        const letters = [...text]
        while (letters.length && pen.measureText(`${letters.join('')}…`).width > room) letters.pop()
        text = `${letters.join('').trimEnd()}…`
      }
      write(pen, text, cell.number ? x + room : x, y + ROW / 2)
    }
}

const INK: Record<string, string> = { ink: 'foreground', gray: 'faint', ice: 'note-ice', apricot: 'note-apricot', mint: 'note-mint', iris: 'note-iris', orchid: 'note-orchid', red: 'failed' }
const LETTER: Record<string, number> = { s: 14, m: 18, l: 26, xl: 38 }
function board(pen: Pen, ink: Ink, [wide, high]: Size, { box: [x, y, w, h], shapes }: Extract<Preview, { kind: 'board' }>) {
  // The whole of it, in the middle, with some air.
  const edge = Math.max(w, h * 1.6, 200) * 0.07
  const scale = Math.min(wide / (w + edge * 2), high / (h + edge * 2))
  pen.translate(wide / 2 - (x + w / 2) * scale, high / 2 - (y + h / 2) * scale)
  pen.scale(scale, scale)
  pen.lineCap = pen.lineJoin = 'round'
  for (const one of shapes) shape(pen, ink, one)
}
function shape(pen: Pen, ink: Ink, { is, at, color: named, fill, size, text, line, arrow }: BoardShape) {
  const [x, y, w, h] = at
  const own = color(Object.hasOwn(INK, named) ? INK[named]! : INK.ink!)
  pen.beginPath()
  if (is === 'line') {
    for (const point of line!) pen.lineTo(...point)
    const [end, before] = [line!.at(-1)!, line!.findLast((point) => Math.hypot(point[0] - line!.at(-1)![0], point[1] - line!.at(-1)![1]) > 1)]
    if (arrow && before) {
      const turn = Math.atan2(end[1] - before[1], end[0] - before[0])
      for (const [n, side] of [2.62, -2.62].entries()) {
        const tip = [end[0] + Math.cos(turn + side) * 11, end[1] + Math.sin(turn + side) * 11] as const
        if (n) pen.lineTo(...tip)
        else {
          pen.moveTo(...tip)
          pen.lineTo(...end)
        }
      }
    }
    pen.strokeStyle = ink(own)
    pen.lineWidth = 3
    return pen.stroke()
  }
  if (is === 'rect' || is === 'sticky' || is === 'frame') pen.roundRect(x, y, w, h, is === 'sticky' ? 4 : 10)
  else if (is === 'ellipse') pen.ellipse(x + w / 2, y + h / 2, w / 2, h / 2, 0, 0, Math.PI * 2)
  else if (is === 'diamond') {
    for (const point of [[x + w / 2, y], [x + w, y + h / 2], [x + w / 2, y + h], [x, y + h / 2]] as const) pen.lineTo(...point)
    pen.closePath()
  }
  if (is !== 'text') {
    if (is === 'sticky' || is === 'frame' || fill !== 'none') {
      pen.fillStyle = ink(is === 'sticky' ? wash(own, 40) : is === 'frame' ? color('hover') : fill === 'solid' ? own : wash(own, 16))
      pen.fill()
    }
    if (is !== 'sticky') {
      pen.strokeStyle = ink(is === 'frame' ? color('border') : own)
      pen.lineWidth = 2
      pen.stroke()
    }
  }
  if (!text) return
  const letter = LETTER[size ?? 'm'] ?? 18
  const free = is === 'text' || is === 'frame'
  pen.font = `500 ${letter}px ${SANS}`
  pen.textBaseline = 'alphabetic'
  pen.direction = rightToLeft(text) ? 'rtl' : 'ltr'
  pen.textAlign = free ? 'left' : 'center'
  pen.fillStyle = ink(color(is === 'frame' ? 'faint' : fill === 'solid' && is !== 'text' && is !== 'sticky' ? 'card' : 'foreground'))
  // The name of a frame stands over it, in one line.
  const lines = is === 'frame' ? [text] : linesOf(text, Math.max(letter * 2, w - (free ? 0 : 16)), measured(pen))
  const top = is === 'frame' ? y - 8 : is === 'text' ? y + letter : y + h / 2 - ((lines.length - 1) * letter * 1.25) / 2 + letter * 0.35
  for (const [n, words] of lines.entries()) pen.fillText(words, free ? x : x + w / 2, top + n * letter * 1.25)
}

const words = (preview: Drawable) => (preview.kind === 'doc' ? preview.blocks : preview.kind === 'sheet' ? preview.rows.flat() : preview.shapes).map(({ text }) => text ?? '').join(' ')

/** Where it stands on a card, in whole pixels. A doc and a sheet are paper that stands up from the lower edge. */
export function placeOn([wide, high]: Size, kind: Preview['kind']): { left: number; top: number; width: number; height: number } {
  if (kind === 'board') return { left: 0, top: 0, width: wide, height: high }
  const left = Math.round(wide * (kind === 'doc' ? 0.13 : 0.09))
  const top = Math.round(high * (kind === 'picture' ? 0.18 : 0.12))
  return { left, top, width: wide - left * 2, height: high - top }
}

/** An address of the picture for a card of this size, in the theme of now. It has as many pixels as it gets on a screen of this scale. */
export async function pictureOf(preview: Drawable, card: Size, sharp: number): Promise<string> {
  // The letters of another language are their own file, and a canvas does not wait for it.
  await Promise.all([400, 500, 600].map((weight) => document.fonts.load(`${weight} 14px Inter`, words(preview))))
  const { width, height } = placeOn(card, preview.kind)
  const canvas = new OffscreenCanvas(Math.round(width * sharp), Math.round(height * sharp))
  const pen = canvas.getContext('2d')!
  // A doc and a sheet stand there at half their size.
  const part = preview.kind === 'board' ? 1 : 0.5
  const size = [width / part, height / part] as const
  pen.scale(sharp * part, sharp * part)
  const { of, end } = inks()
  try {
    if (preview.kind === 'doc') doc(pen, of, size, preview.blocks)
    else if (preview.kind === 'sheet') sheet(pen, of, size, preview.rows)
    else board(pen, of, size, preview)
  } finally {
    end()
  }
  const blob = await canvas.convertToBlob({ type: 'image/png' })
  const src = await new Promise<string>((done, failed) => {
    const reader = new FileReader()
    reader.onload = () => done(reader.result as string)
    reader.onerror = () => failed(reader.error as Error)
    reader.readAsDataURL(blob)
  })
  // Read once before it shows, so it takes the place of the one before it in one frame.
  const image = new Image()
  image.src = src
  await image.decode()
  return src
}

let last: Promise<unknown> = Promise.resolve()
/** One at a time, when the page has nothing else to do. One whose card went away meanwhile is not drawn. */
export function drawInTurn(preview: Drawable, card: Size, sharp: number, signal: AbortSignal): Promise<string> {
  const mine = last.then(async () => {
    await new Promise<void>((go) => requestIdleCallback(() => go(), { timeout: 500 }))
    signal.throwIfAborted()
    return pictureOf(preview, card, sharp)
  })
  last = mine.catch(() => undefined)
  return mine
}
