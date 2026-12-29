import { spawnSync } from 'node:child_process'

// What the corpus runner measures against, made without the reader's own code: poppler's `pdftotext` (words, lines and
// blocks with their boxes, and the page's text in reading order) and qpdf's JSON (page labels, outline). A tool that is
// not installed gives undefined, and the checks that need it skip.

/** `[left, top, right, bottom]` in points from the page's top left. */
export type Rect = readonly [number, number, number, number]

export interface Word {
  text: string
  rect: Rect
}
export interface Line {
  rect: Rect
  words: Word[]
}
/** A run of lines that poppler groups together: a paragraph, a margin note, a caption, a heading. */
export interface Block {
  rect: Rect
  lines: Line[]
}
export interface PageTruth {
  size: [number, number]
  blocks: Block[]
  /** The page's text in poppler's reading order, hyphenated line breaks joined. */
  plain: string
}

export const lineText = (line: Line) => line.words.map((word) => word.text).join(' ')
export const blockWords = (block: Block) => block.lines.flatMap((line) => line.words)
export const blockText = (block: Block) => block.lines.map(lineText).join(' ')
export const wordCount = (truth: PageTruth) => truth.plain.split(/\s+/).filter(Boolean).length
export const linesOf = (truth: PageTruth) => truth.blocks.flatMap((block) => block.lines)

const attr = (tag: string, name: string): number | undefined => {
  const found = new RegExp(` ${name}="([^"]*)"`).exec(tag)
  const value = found ? Number(found[1]) : NaN
  return Number.isFinite(value) ? value : undefined
}
const rectOf = (tag: string): Rect | undefined => {
  const rect = ['xMin', 'yMin', 'xMax', 'yMax'].map((name) => attr(tag, name))
  return rect.every((side) => side !== undefined) ? (rect as unknown as Rect) : undefined
}
const unescape = (text: string) => text.replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('&quot;', '"').replaceAll('&apos;', "'").replaceAll('&amp;', '&')

function run(program: string, args: string[]): Buffer | undefined {
  const out = spawnSync(program, args, { maxBuffer: 1 << 30, stdio: ['ignore', 'pipe', 'ignore'] })
  return out.status === 0 ? out.stdout : undefined
}

/** Whether the tool answers at all. */
export function installed(program: string): boolean {
  for (const flag of ['--version', '-v']) if (spawnSync(program, [flag], { stdio: 'ignore' }).status !== null) return true
  return false
}

/** Poppler sometimes cuts a word just after a ligature, leaving two touching boxes. */
export function appendWord(line: Line, { text, rect }: Word): void {
  const before = line.words.at(-1)
  if (before && /[ﬀ-ﬆ]$/.test(before.text) && Math.abs(rect[0] - before.rect[2]) <= 0.5) {
    before.text += text
    before.rect = [before.rect[0], Math.min(before.rect[1], rect[1]), rect[2], Math.max(before.rect[3], rect[3])]
  } else line.words.push({ text, rect })
}

/** Page `page` (from 1) of the PDF at `path`, read by pdftotext. */
export function readPage(path: string, page: number): PageTruth | undefined {
  const number = String(page)
  const html = run('pdftotext', ['-f', number, '-l', number, '-bbox-layout', path, '-'])
  if (!html) return
  const truth: PageTruth = { size: [0, 0], blocks: [], plain: '' }
  for (const raw of html.toString('utf8').split('\n')) {
    const line = raw.trim()
    if (line.startsWith('<page ')) truth.size = [attr(line, 'width') ?? 0, attr(line, 'height') ?? 0]
    else if (line.startsWith('<block ')) {
      const rect = rectOf(line)
      if (!rect) return
      truth.blocks.push({ rect, lines: [] })
    } else if (line.startsWith('<line ')) {
      const rect = rectOf(line)
      const block = truth.blocks.at(-1)
      if (!rect || !block) return
      block.lines.push({ rect, words: [] })
    } else if (line.startsWith('<word ')) {
      const rect = rectOf(line)
      const current = truth.blocks.at(-1)?.lines.at(-1)
      const from = line.indexOf('>') + 1
      const to = line.lastIndexOf('</word>')
      if (!rect || !current || to < from) return
      appendWord(current, { text: unescape(line.slice(from, to)), rect })
    }
  }
  const plain = run('pdftotext', ['-f', number, '-l', number, '-enc', 'UTF-8', path, '-'])
  if (!plain) return
  truth.plain = plain.toString('utf8').replaceAll('\f', '')
  return truth
}

/** The text of pages `first` to `last` (from 1) in poppler's reading order, one string per page, from one call. */
export function readPlain(path: string, first: number, last: number): string[] | undefined {
  const out = run('pdftotext', ['-f', String(first), '-l', String(last), '-enc', 'UTF-8', path, '-'])
  if (!out) return
  const pages = out.toString('utf8').split('\f')
  pages.pop()
  return pages
}

/** qpdf's JSON for the keys `keys` (`pagelabels`, `outlines`). Exit 3 is "warnings": the JSON is still whole. */
export function qpdfJson(path: string, keys: string[]): Record<string, unknown> | undefined {
  const out = spawnSync('qpdf', ['--json=2', ...keys.map((key) => `--json-key=${key}`), path], { maxBuffer: 1 << 30, stdio: ['ignore', 'pipe', 'ignore'] })
  if (out.status !== 0 && out.status !== 3) return
  try {
    return JSON.parse(out.stdout.toString('utf8')) as Record<string, unknown>
  } catch {
    return
  }
}

const roman = (number: number): string => {
  const table: [number, string][] = [[1000, 'M'], [900, 'CM'], [500, 'D'], [400, 'CD'], [100, 'C'], [90, 'XC'], [50, 'L'], [40, 'XL'], [10, 'X'], [9, 'IX'], [5, 'V'], [4, 'IV'], [1, 'I']]
  let out = ''
  for (const [value, text] of table) while (number >= value) [out, number] = [out + text, number - value]
  return out
}
/** A, B … Z, AA, BB … ZZ, AAA: a letter repeated, as a PDF counts. */
const letters = (number: number): string => (number < 1 ? '' : String.fromCharCode(65 + ((number - 1) % 26)).repeat(Math.floor((number - 1) / 26) + 1))
const numbered = (style: string | undefined, number: number): string => {
  switch (style) {
    case '/D':
      return String(number)
    case '/r':
      return roman(number).toLowerCase()
    case '/R':
      return roman(number)
    case '/a':
      return letters(number).toLowerCase()
    case '/A':
      return letters(number)
    default:
      return ''
  }
}

interface Range {
  index: number
  label: { '/P'?: string; '/St'?: number; '/S'?: string }
}
/** The printed page labels the PDF's own `/PageLabels` give, one per page, worked out from qpdf's reading of the number tree. Undefined when the PDF has none. */
export function expectedLabels(json: Record<string, unknown>, pages: number): string[] | undefined {
  const ranges = (json.pagelabels as Range[] | undefined)?.filter((range) => typeof range?.index === 'number' && range.label).sort((a, b) => a.index - b.index)
  if (!ranges?.length || ranges[0]!.index !== 0) return
  const out: string[] = []
  let at = 0
  for (let page = 0; page < pages; page++) {
    while (at + 1 < ranges.length && ranges[at + 1]!.index <= page) at++
    const { index, label } = ranges[at]!
    const prefix = (label['/P'] ?? '').replace(/^[ub]:/, '')
    out.push(`${prefix}${numbered(label['/S'], (label['/St'] ?? 1) + (page - index))}`)
  }
  return out
}

export interface Item {
  title: string
  page?: number
}
interface Outlined {
  title?: string
  destpageposfrom1?: number
  kids?: Outlined[]
}
/** The outline in reading order (parents before their children), depth first. */
export function expectedOutline(json: Record<string, unknown>): Item[] {
  const out: Item[] = []
  const walk = (list: Outlined[] | undefined) => {
    for (const item of list ?? []) {
      out.push({ title: item.title ?? '', page: item.destpageposfrom1 })
      walk(item.kids)
    }
  }
  walk(json.outlines as Outlined[] | undefined)
  return out
}
