import { checkCitations } from '../../src/renderer/src/features/pdf/read/cite'
import { citation, cited } from '../../src/renderer/src/features/pdf/read/citation'
import { DocText, type Leaf, type TextAnchor } from '../../src/renderer/src/features/pdf/read/anchor'
import { findOn, MOST, query } from '../../src/renderer/src/features/pdf/read/find'
import { glyphsIn, fold, indexPage, type PageIndex } from '../../src/renderer/src/features/pdf/read/pageIndex'
import { boxesOf } from '../../src/renderer/src/features/pdf/read/blocks'
import { type Mark, ordered, runsOn, textAcross } from '../../src/renderer/src/features/pdf/read/text'
import { pageTyped, printed } from '../../src/renderer/src/features/pdf/read/labels'
import { centre, type Ctx, drawPage, edgeBand, fail, gramAgreement, glyphsInRect, inside, openNode, type Outcome, pagesText, pass, plainLine, prose, readText, skip, words } from './ctx'
import { type Block, blockText, blockWords, type Line, lineText, linesOf, type PageTruth, readPlain, type Rect } from './truth'

// The corpus runner's checks of the page's text: open, text, select, copy, hyphen, find, cite and anchors. Everything the
// reader computes comes from its own functions; the expected words come from Poppler or Vision's raw observations.

/** The most one page may take to draw, as the reader's own bar says. */
const SLOWEST_PAGE_MS = 5_000

const NO_POPPLER = skip('pdftotext is not installed')

export async function open(ctx: Ctx): Promise<Outcome> {
  const pages = Array.from({ length: ctx.pages }, (_, n) => n + 1).filter((page) => page <= 60 || (page - 1) % 10 === 0)
  let worst: [number, number] = [0, 0]
  let total = 0
  for (const page of pages) {
    const size = await ctx.size(page)
    if (!(Number.isFinite(size[0]) && Number.isFinite(size[1]) && size[0] > 0 && size[1] > 0)) return fail(`page ${page} has the size ${size.join(' x ')}`)
    const started = performance.now()
    try {
      await drawPage(ctx.pdf, page, 2)
      await readText(ctx.pdf, page)
    } catch (error) {
      return fail(`page ${page}: ${error instanceof Error ? error.message : String(error)}`)
    }
    const ms = Math.round(performance.now() - started)
    total += ms
    if (ms > worst[0]) worst = [ms, page]
  }
  const detail = `${pages.length} of ${ctx.pages} pages parse and draw: slowest ${worst[0]} ms (page ${worst[1]}), ${(total / 1000).toFixed(1)} s together`
  return worst[0] > SLOWEST_PAGE_MS ? fail(`${detail}; over ${SLOWEST_PAGE_MS} ms`) : pass(detail)
}

export async function text(ctx: Ctx): Promise<Outcome> {
  if (!ctx.poppler) return NO_POPPLER
  const scores: [number, number][] = []
  for (const page of await ctx.sample()) {
    const truth = ctx.wordReference(page)
    if (!truth) continue
    const theirs = prose(truth.plain)
    if (theirs.length < 60) continue
    scores.push([page, gramAgreement(theirs, prose((await ctx.index(page)).folded), 6)])
  }
  if (!scores.length) return skip('no page with enough text to compare (a scan or slides)')
  const mean = scores.reduce((sum, [, score]) => sum + score, 0) / scores.length
  const low = scores.filter(([, score]) => score < 0.7).map(([page]) => page)
  const worst = scores.reduce((a, b) => (b[1] < a[1] ? b : a))
  const detail = `${scores.length} pages: reference 6-word runs found in the reader's text ${(mean * 100).toFixed(0)}% on average, worst page ${worst[0]} at ${(worst[1] * 100).toFixed(0)}%`
  return mean >= 0.85 && low.length * 4 <= scores.length ? pass(detail) : fail(`${detail}; below 70% on pages ${pagesText(low)}`)
}

/** One paragraph to drag over: its page (from 1), poppler's block, and the first and last glyph (from poppler's first and last word) as the reader's glyph list numbers them. */
export interface Trial {
  page: number
  block: Block
  first: number
  last: number
}

/** Whether `other` sits beside `block`: they share part of their height and not their width (a margin note, a column). */
export function besideRect(block: Rect, other: Rect): boolean {
  const across = Math.min(other[3], block[3]) - Math.max(other[1], block[1])
  const high = Math.min(other[3] - other[1], block[3] - block[1])
  return across >= 0.3 * high && (other[0] >= block[2] - 2 || other[2] <= block[0] + 2)
}
const sameRect = (a: Rect, b: Rect) => a.every((side, n) => side === b[n])
const neighbours = (blocks: readonly Block[], block: Block) => blocks.filter((other) => !sameRect(other.rect, block.rect) && blockWords(other).length >= 3 && besideRect(block.rect, other.rect)).length

/** Whether `block` reads as a paragraph of running text and not a table cell, a list or a figure's label: wide, its lines (the last aside) nearly as wide as it, and fewer than three blocks beside it. */
function paragraphLike(blocks: readonly Block[], block: Block): boolean {
  const width = block.rect[2] - block.rect[0]
  const body = block.lines.slice(0, -1)
  if (!block.lines.length) return false
  const full = body.filter((line) => line.rect[2] - line.rect[0] >= 0.7 * width).length
  return width >= 150 && full * 10 >= body.length * 7 && neighbours(blocks, block) < 3
}

/** Paragraphs of the sampled pages: blocks of three lines and 25 words or more, up to three a page, those with another block beside them (a margin note, a column) first. */
export async function trials(ctx: Ctx, pages: number): Promise<Trial[]> {
  const out: Trial[] = []
  for (const page of (await ctx.sample()).slice(0, pages)) {
    const truth = ctx.wordReference(page)
    if (!truth) continue
    const { glyphs } = await ctx.text(page)
    const chosen = truth.blocks.filter((block) => block.lines.length >= 3 && blockWords(block).length >= 25 && paragraphLike(truth.blocks, block))
    chosen.sort((a, b) => Number(neighbours(truth.blocks, b) > 0) - Number(neighbours(truth.blocks, a) > 0))
    for (const block of chosen.slice(0, 3)) {
      const all = blockWords(block)
      const first = glyphsInRect(glyphs, all[0]!.rect)
      const last = glyphsInRect(glyphs, all.at(-1)!.rect)
      if (first && last) out.push({ page, block, first: first[0], last: last[1] })
    }
  }
  return out
}

/** What the reader selects and copies for a drag from glyph `a` of page `pa` to glyph `b` of page `pb` (from 0): its own `textAcross`, the function behind Copy. */
export async function selectionText(ctx: Ctx, a: Mark, b: Mark, around = 0): Promise<string> {
  const pages = await ctx.around(Math.min(a.page, b.page) - around, Math.max(a.page, b.page) + around)
  return textAcross(a, b, (page) => pages.get(page) ?? { glyphs: [], height: 0 })
}

/** A square root's extender glyphs ("ffiffiffi…"), which poppler emits too: a drawn sign, not a word. */
const radical = (word: string) => [...word].length >= 4 && /^[fi]+$/.test(word)

const bad3 = (bad: readonly string[]) => bad.slice(0, 3).join(' | ')

/** Poppler can separate a subscript or footnote mark that the reader attaches to the preceding word. */
export function selectionWordTest(block: Block): (word: string) => boolean {
  const truth = prose(blockText(block))
  const known = new Set(truth)
  const all = blockWords(block)
  for (let at = 1; at < all.length; at++) {
    const suffix = all[at]!.text
    if ([...suffix.replace(/[^\p{L}\p{N}]/gu, '')].length > 2) continue
    for (const word of words(all[at - 1]!.text + suffix)) known.add(word)
  }
  // Long words may span several tokens in the paragraph.
  const letters = truth.join('')
  return (word) => known.has(word) || radical(word) || ([...word].length >= 8 && letters.includes(word))
}

export async function select(ctx: Ctx): Promise<Outcome> {
  if (!ctx.poppler) return NO_POPPLER
  const tried = await trials(ctx, 8)
  if (!tried.length) return skip('no paragraph of three lines on the sampled pages')
  const bad: string[] = []
  for (const trial of tried) {
    const page = trial.page - 1
    const knownWord = selectionWordTest(trial.block)
    const got = prose(await selectionText(ctx, { page, glyph: trial.first }, { page, glyph: trial.last }))
    const foreign = got.filter((word) => !knownWord(word))
    // A margin note or another column comes in as a run of words; stray single words are poppler's and the reader's different reading of a formula or a hyphen.
    let [run, longest] = [0, 0]
    for (const word of got) {
      run = knownWord(word) ? 0 : run + 1
      longest = Math.max(longest, run)
    }
    const why: string[] = []
    if (longest >= 2 || foreign.length > Math.max(2, Math.floor((got.length * 3) / 100))) why.push(`the text holds ${foreign.length} words from outside the paragraph (${foreign.slice(0, 5).join(' ')})`)
    // What is tinted: no line box may sit on another block.
    const truthPage = ctx.wordReference(trial.page)
    if (truthPage) {
      const { glyphs } = await ctx.text(trial.page)
      const leaf = { glyphs, height: (await ctx.size(trial.page))[1], blocks: await ctx.blocks(trial.page) }
      const [from, to] = ordered({ page, glyph: trial.first }, { page, glyph: trial.last }, () => leaf)
      const strays = boxesOf(glyphs, runsOn(from, to, page, leaf)).flatMap((tint) => {
        const found = truthPage.blocks.find((other) => blockWords(other).length >= 3 && !sameRect(other.rect, trial.block.rect) && besideRect(trial.block.rect, other.rect) && !inside(trial.block.rect, centre(tint), 2) && inside(other.rect, centre(tint), 0))
        return found ? [found] : []
      })
      if (strays[0]) why.push(`${strays.length} tinted line boxes lie on other blocks (one on ${JSON.stringify(blockText(strays[0]).slice(0, 30))} at (${strays[0].rect[0].toFixed(0)},${strays[0].rect[1].toFixed(0)}))`)
    }
    if (why.length) bad.push(`p.${trial.page} block at (${trial.block.rect[0].toFixed(0)},${trial.block.rect[1].toFixed(0)}): ${why.join('; ')}`)
  }
  return bad.length ? fail(`${bad.length} of ${tried.length} drags reach into other blocks: ${bad3(bad)}`) : pass(`${tried.length} paragraph drags select only their own block`)
}

/** The same with digits masked: a running head that differs only in its numbers. */
function masked(text: string): string {
  let out = ''
  for (const c of plainLine(text)) {
    if (!/[0-9]/.test(c)) out += c
    else if (!out.endsWith('#')) out += '#'
  }
  return out
}

/** The running headers and footers of page `page` (from 1) by poppler: lines in the top or bottom tenth that another page within three of it has too, digits aside. Their text, as the page prints it. */
function runningLines(ctx: Ctx, page: number): string[] {
  const band = (truth: PageTruth): string[] =>
    linesOf(truth)
      .filter((line) => {
        const middle = (line.rect[1] + line.rect[3]) / 2
        const edge = edgeBand(truth.size[1])
        return middle < edge || middle > truth.size[1] - edge
      })
      .map(lineText)
  const own = ctx.wordReference(page)
  if (!own) return []
  const others: string[][] = []
  for (let other = Math.max(page - 3, 1); other <= Math.min(page + 3, ctx.pages); other++) {
    const truth = other === page ? undefined : ctx.wordReference(other)
    if (truth) others.push(band(truth).map(masked))
  }
  return band(own).filter((line) => {
    const plain = plainLine(line)
    const same = others.filter((one) => one.includes(masked(line))).length
    return same >= 2 && (plain.split(' ').length >= 2 || plain.length >= 8)
  })
}

export async function copy(ctx: Ctx): Promise<Outcome> {
  if (!ctx.poppler) return NO_POPPLER
  const tried = await trials(ctx, 6)
  const bad: string[] = []
  let citations = 0
  for (const trial of tried) {
    const page = trial.page - 1
    const copied = await selectionText(ctx, { page, glyph: trial.first }, { page, glyph: trial.last })
    const truth = prose(blockText(trial.block))
    const got = new Set(prose(copied))
    const lost = truth.filter((word) => !got.has(word))
    if (lost.length > Math.floor(truth.length / 20)) {
      bad.push(`p.${trial.page}: ${lost.length} of ${truth.length} words of the paragraph are missing from the copy (${lost.slice(0, 8).join(' ')}); the copy starts ${JSON.stringify(copied.slice(0, 60))}`)
      continue
    }
    // Copy with citation: the passage, then a line naming the PDF and the page as printed.
    const line = citation(ctx.info, ctx.path, ctx.labels, trial.page, trial.page)
    const withLine = cited(copied, line)
    const label = printed(ctx.labels, trial.page)
    const wants = label ? `p. ${label}` : `p. ${trial.page} of the PDF`
    if (withLine.startsWith(copied) && withLine.endsWith(wants)) citations++
    else bad.push(`p.${trial.page}: the citation line is ${JSON.stringify(line)}, not ending ${JSON.stringify(wants)}`)
  }
  // A copy over a page break leaves out the running headers and footers.
  let pairs = 0
  const kept: string[] = []
  for (const page of await ctx.sample()) {
    if (pairs >= 4 || page >= ctx.pages) continue
    const lines = [...runningLines(ctx, page), ...runningLines(ctx, page + 1)].filter((line) => plainLine(line).length >= 8)
    if (!lines.length) continue
    pairs++
    const [first, second] = [(await ctx.text(page)).glyphs, (await ctx.text(page + 1)).glyphs]
    if (!first.length || !second.length) continue
    const copied = plainLine(await selectionText(ctx, { page: page - 1, glyph: 0 }, { page, glyph: second.length - 1 }, 3))
    for (const line of lines) if (copied.includes(plainLine(line))) kept.push(`pp.${page}-${page + 1}: the copy keeps ${JSON.stringify(line)}`)
  }
  bad.push(...kept)
  const running = pairs === 0 ? 'no running headers or footers to drop' : `${pairs} page breaks drop their running lines`
  if (!tried.length && pairs === 0) return skip('no paragraph of three lines and no running header on the sampled pages')
  return bad.length ? fail(bad3(bad)) : pass(`${tried.length} paragraph copies whole, ${citations} with citation; ${running}`)
}

const isHyphen = (c: string | undefined) => c === '-' || c === '‐' || c === '­'

/** A hyphenated line break poppler shows: the word's stem before the hyphen and the next line's first word, both letters and digits only. */
interface Broken {
  stem: string
  tail: string
}
export function brokenAfter(first: string, next: string): Broken | undefined {
  if (!isHyphen(first.at(-1))) return
  const stem = first.slice(0, -1)
  if (!/\p{L}$/u.test(stem) || [...stem].length < 3 || [...stem].some(isHyphen)) return
  if (!/^\p{Ll}/u.test(next)) return
  const tail = /^[\p{L}\p{N}]*/u.exec(next)![0]
  // A suspended hyphen ("Luft- und Raumfahrt", "pre- and post-war") is a list, not a broken word.
  if (['und', 'and', 'or', 'oder', 'et', 'ou', 'y', 'o', 'e', 'en', 'bzw', 'sowie', 'nor'].includes(tail)) return
  return [...tail].length >= 2 ? { stem, tail } : undefined
}

/** The pages (from 1) whose text, by poppler, ends on a hyphen after a letter (a page number line aside): read in chunks of 80 pages, one poppler call each. */
function pageEndHyphens(ctx: Ctx): number[] {
  const found: number[] = []
  const started = Date.now()
  for (let first = 1; first < ctx.pages; first += 80) {
    if (Date.now() - started > 60_000) break
    const pages = readPlain(ctx.path, first, Math.min(first + 79, ctx.pages))
    if (!pages) break
    pages.forEach((text, at) => {
      const last = text
        .split('\n')
        .map((line) => line.trim())
        .findLast((line) => line && !(line.length <= 5 && /^[A-Za-z0-9]+$/.test(line) && /[0-9]/.test(line)))
      const back = [...(last ?? '')].reverse()
      if (isHyphen(back[0]) && back[1] && /\p{L}/u.test(back[1])) found.push(first + at)
    })
  }
  return found
}

/** A page's body lines in reading order: poppler's lines outside the top and bottom of the page. */
function bodyLines(truth: PageTruth): Line[] {
  const edge = edgeBand(truth.size[1])
  return linesOf(truth).filter((line) => {
    const middle = (line.rect[1] + line.rect[3]) / 2
    return middle > edge && middle < truth.size[1] - edge && line.words.length > 0
  })
}
/** Whether `next` continues `line` down one column: it starts below it with its left edge within 25 points of its own. */
const sameColumn = (line: Line, next: Line) => next.rect[1] > line.rect[1] && Math.abs(next.rect[0] - line.rect[0]) <= 25

/** A document of the pages in `have` (from 1) with their text, as the reader joins it. */
async function docOf(ctx: Ctx, have: readonly number[], indexes?: ReadonlyMap<number, PageIndex>): Promise<DocText> {
  const leaves: (Leaf | undefined)[] = []
  for (let page = 1; page <= ctx.pages; page++) {
    if (!have.includes(page)) leaves.push(undefined)
    else {
      const index = indexes?.get(page) ?? (await ctx.index(page))
      leaves.push({ text: index.folded, lead: index.lead })
    }
  }
  return new DocText(leaves)
}

export async function hyphen(ctx: Ctx): Promise<Outcome> {
  if (!ctx.poppler) return NO_POPPLER
  // Hyphenated line breaks inside a column on the sampled pages: the page's find text must have the word whole.
  let [seen, whole, compound, copyKept] = [0, 0, 0, 0]
  const missing: string[] = []
  for (const page of await ctx.sample()) {
    const truth = ctx.wordReference(page)
    if (!truth) continue
    const index = await ctx.index(page)
    const { glyphs } = await ctx.text(page)
    for (const block of truth.blocks)
      for (let at = 0; at + 1 < block.lines.length; at++) {
        const [one, two] = [block.lines[at]!, block.lines[at + 1]!]
        const [last, next] = [one.words.at(-1), two.words[0]]
        if (!last || !next) continue
        const cut = brokenAfter(last.text, next.text)
        if (!cut || !sameColumn(one, two)) continue
        seen++
        const joined = fold(`${cut.stem}${cut.tail}`)
        if (index.folded.includes(joined) && findOn(page - 1, index, joined, MOST).length) whole++
        else if (index.folded.includes(fold(`${cut.stem}-${cut.tail}`))) compound++
        else if (missing.length < 3) missing.push(`p.${page} ${JSON.stringify(cut.stem)}+${JSON.stringify(cut.tail)}`)
        // What a copy over the break gives (informational: a copy inside a page keeps what is printed).
        const [from, to] = [glyphsInRect(glyphs, last.rect), glyphsInRect(glyphs, next.rect)]
        if (from && to && words(await selectionText(ctx, { page: page - 1, glyph: from[0] }, { page: page - 1, glyph: to[1] })).includes(joined)) copyKept++
      }
  }
  // Breaks at a page's end: the pages joined for find (`DocText`) and a copy over the break.
  let [over, overFind, overCopy] = [0, 0, 0]
  const overBad: string[] = []
  const started = Date.now()
  for (const page of pageEndHyphens(ctx)) {
    if (over >= 6 || Date.now() - started > 60_000) break
    const [now, next] = [ctx.wordReference(page), ctx.wordReference(page + 1)]
    if (!now || !next) continue
    // The lowest body line of the page that ends on a hyphen, and the highest body line of the next page.
    const end = bodyLines(now)
      .filter((line) => isHyphen(line.words.at(-1)?.text.at(-1)))
      .reduce<Line | undefined>((best, line) => (!best || line.rect[3] > best.rect[3] ? line : best), undefined)
    const start = bodyLines(next).reduce<Line | undefined>((best, line) => (!best || line.rect[1] < best.rect[1] ? line : best), undefined)
    const [last, first] = [end?.words.at(-1), start?.words[0]]
    if (!end || !start || !last || !first) continue
    const cut = brokenAfter(last.text, first.text)
    if (!cut) continue
    // The word goes on from the foot of this page to the head of the next: a magazine layout whose next page starts elsewhere is no break.
    if (now.size[1] - end.rect[3] > now.size[1] * 0.3 || start.rect[1] > next.size[1] * 0.3) continue
    over++
    const joined = fold(`${cut.stem}${cut.tail}`)
    if ((await docOf(ctx, [page, page + 1])).text.includes(joined)) overFind++
    else if (overBad.length < 2) overBad.push(`pp.${page}-${page + 1} find has ${JSON.stringify(cut.stem)}+${JSON.stringify(cut.tail)} apart`)
    const [from, to] = [glyphsInRect((await ctx.text(page)).glyphs, last.rect), glyphsInRect((await ctx.text(page + 1)).glyphs, first.rect)]
    if (from && to) {
      if (words(await selectionText(ctx, { page: page - 1, glyph: from[0] }, { page, glyph: to[1] }, 3)).includes(joined)) overCopy++
      else if (overBad.length < 3) overBad.push(`pp.${page}-${page + 1} copy keeps ${JSON.stringify(cut.stem)} and ${JSON.stringify(cut.tail)} apart`)
    }
  }
  if (seen + over === 0) return skip('no hyphenated line or page break on the sampled pages')
  const detail = `line breaks: ${whole} of ${seen} words whole in find (${compound} real compounds kept, ${copyKept} whole in an in-page copy, which is informational); page breaks: ${overFind} of ${over} whole in find, ${overCopy} of ${over} in copy`
  const unjoined = seen - whole - compound
  return unjoined * 20 > seen || overFind < over || overCopy < over ? fail(`${detail}; ${[...missing, ...overBad].join(', ')}`) : pass(detail)
}

export async function find(ctx: Ctx): Promise<Outcome> {
  if (!ctx.poppler) return NO_POPPLER
  let [asked, boxes, boxesOk, off] = [0, 0, 0, 0]
  const bad: string[] = []
  for (const page of await ctx.sample()) {
    const truth = ctx.wordReference(page)
    if (!truth) continue
    const index = await ctx.index(page)
    const { glyphs } = await ctx.text(page)
    const candidates: string[] = []
    for (const block of truth.blocks)
      for (const word of blockWords(block)) {
        const plain = fold(word.text)
        if ([...plain].length >= 5 && [...plain].length <= 12 && /^\p{Ll}+$/u.test(plain) && !candidates.includes(plain)) candidates.push(plain)
      }
    if (!candidates.length) continue
    const whole = fold(truth.plain).split(/\s+/).filter(Boolean).join(' ')
    for (const at of [Math.floor(candidates.length / 4), Math.floor(candidates.length / 2), Math.floor((candidates.length * 3) / 4)]) {
      const word = candidates[Math.min(at, candidates.length - 1)]!
      const wanted = query(word)
      if (!wanted) continue
      asked++
      let count = 0
      for (let from = whole.indexOf(wanted); from >= 0; from = whole.indexOf(wanted, from + wanted.length)) count++
      const hits = findOn(page - 1, index, wanted, MOST)
      if (Math.abs(hits.length - count) > Math.max(1, Math.floor(count / 10))) {
        off++
        if (bad.length < 4) bad.push(`p.${page} ${JSON.stringify(word)}: ${hits.length} hits, the reference counts ${count}`)
      }
      for (const hit of hits.slice(0, 3)) {
        const glyph = glyphs[hit.first]
        if (!glyph) continue
        boxes++
        const middle = centre(glyph.box)
        const onWord = truth.blocks.some((block) => blockWords(block).some((one) => fold(one.text).includes(wanted) && inside(one.rect, middle, 3)))
        if (onWord && fold(hit.found).includes(wanted)) boxesOk++
        else if (bad.length < 4) bad.push(`p.${page} ${JSON.stringify(word)}: a hit box is not on the word`)
      }
    }
  }
  if (asked === 0) return skip('no word of five letters or more on the sampled pages')
  const detail = `${asked} words searched, ${asked - off} counts agree with the reference; ${boxesOk} of ${boxes} hit boxes sit on the word`
  return off === 0 && boxesOk * 10 >= boxes * 9 ? pass(detail) : fail(`${detail}; ${bad.join(' | ')}`)
}

/** The sentences of poppler's text of one page that are plain prose: 60 to 200 characters, eight words, mostly letters, no quote marks or brackets to confuse the marker. */
export function sentences(plain: string): string[] {
  const flat = plain.split(/\s+/).filter(Boolean).join(' ')
  const math = /["“”[\]\\={}<>^_|~+*/∑∫∈≤≥∀∃≈→]/
  return flat
    .split('. ')
    .map((sentence) => sentence.trim())
    .filter((sentence) => {
      const length = [...sentence].length
      if (length < 60 || length > 200 || sentence.split(' ').length < 8 || math.test(sentence)) return false
      // Inline math is not prose: no letter beside a digit ("B1").
      if (sentence.split(' ').some((word) => /[0-9]/.test(word) && /\p{L}/u.test(word))) return false
      const letters = [...sentence].filter((c) => /\p{L}/u.test(c) || c === ' ').length
      return letters * 100 >= length * 92 && /^\p{Lu}/u.test(sentence)
    })
}

export async function cite(ctx: Ctx): Promise<Outcome> {
  if (!ctx.poppler) return NO_POPPLER
  const n = ctx.pages
  const sampled = await ctx.sample()
  const have = [...new Set(sampled.flatMap((page) => [Math.max(page - 1, 1), page, Math.min(page + 1, n)]))].sort((a, b) => a - b)
  const folded = new Map<number, string>()
  for (const page of have) folded.set(page, (await ctx.index(page)).folded)
  const label = (page: number) => printed(ctx.labels, page) ?? String(page)
  let [tried, verified, shiftedTried, shiftedVerified] = [0, 0, 0, 0]
  const bad: string[] = []
  for (const page of sampled) {
    const truth = ctx.wordReference(page)
    if (!truth) continue
    const all = sentences(truth.plain)
    if (!all.length) continue
    const done: string[] = []
    for (const sentence of [all[0], all[Math.floor(all.length / 2)], all.at(-1)]) {
      if (!sentence || done.includes(sentence)) continue
      done.push(sentence)
      // A printed label that is no page's first (a repeated one) cannot name this page.
      if (pageTyped(ctx.labels, label(page)) !== page) continue
      tried++
      const [first] = checkCitations(`[p.${label(page)}: "${sentence}"]`, n, (at) => folded.get(at) ?? '', ctx.labels)
      if (first?.found.state === 'verified' && first.found.page === page) verified++
      else if (bad.length < 3) bad.push(`p.${page} ${JSON.stringify(sentence.slice(0, 40))}: ${JSON.stringify(first?.found)}`)
      // The same words cited a page away never verify (unless that page really has them too).
      for (const other of [page + 1, page - 1]) {
        if (other < 1 || other > n || pageTyped(ctx.labels, label(other)) !== other) continue
        // Near the same words on that page too (a repeated line, a templated sentence): a near match is right.
        const onOther = ctx.wordReference(other)
        if (onOther && gramAgreement(words(sentence), words(onOther.plain), 3) >= 0.6) continue
        shiftedTried++
        const [moved] = checkCitations(`[p.${label(other)}: "${sentence}"]`, n, (at) => folded.get(at) ?? '', ctx.labels)
        if (moved?.found.state === 'verified') {
          shiftedVerified++
          bad.push(`p.${page} cited as p.${other} verified`)
        }
      }
    }
  }
  if (tried === 0) return skip('no plain prose sentence on the sampled pages')
  const detail = `${verified} of ${tried} sampled sentences verify on their page; ${shiftedVerified} of ${shiftedTried} cited a page away verify`
  return verified * 10 >= tried * 9 && shiftedVerified === 0 ? pass(detail) : fail(`${detail}; ${bad.join(' | ')}`)
}

export async function anchors(ctx: Ctx): Promise<Outcome> {
  const n = ctx.pages
  const pages = (await ctx.sample()).slice(0, 6)
  if (!pages.length) return skip('no page with enough text')
  const have = [...new Set(pages.flatMap((page) => [Math.max(page - 1, 1), page, Math.min(page + 1, n)]))].sort((a, b) => a - b)
  const doc = await docOf(ctx, have)
  // Passages: about 70 letters of folded text at a fifth, a half and four fifths of each page.
  const made: [number, TextAnchor][] = []
  for (const page of pages) {
    const text = doc.page(page)
    for (const share of [2, 5, 8]) {
      let from = Math.floor((text.length * share) / 10)
      while (from < text.length && text[from - 1] !== ' ') from++
      let to = Math.min(from + 70, text.length)
      while (to < text.length && text[to] !== ' ') to++
      if (to > from + 20) {
        const anchor = doc.anchor([page, from], [page, to])
        if (anchor) made.push([page, anchor])
      }
    }
  }
  const saved = made.map(([page, anchor]) => [page, JSON.stringify(anchor)] as const)
  if (!saved.length) return fail('no anchor could be made')
  // The PDF read again by a second opening of its own.
  const again = openNode(ctx.bytes)
  const indexes = new Map<number, PageIndex>()
  try {
    const pdf = await again.pdf
    for (const page of have) indexes.set(page, indexPage((await ctx.reopenedText(pdf, page)).glyphs))
  } catch (error) {
    return fail(`reopening: ${error instanceof Error ? error.message : String(error)}`)
  } finally {
    again.close()
  }
  const reopened = await docOf(ctx, have, indexes)
  const bad: string[] = []
  for (const [page, json] of saved) {
    const anchor = JSON.parse(json) as TextAnchor
    const found = reopened.locate(anchor)
    if (!found) {
      bad.push(`p.${page}: not found again`)
      continue
    }
    const said = reopened.page(found.start[0]).slice(found.start[1], found.end[1])
    if (found.found !== 'position' || said !== anchor.quote.exact) bad.push(`p.${page}: found as ${found.found}, ${JSON.stringify(said)}`)
    const index = indexes.get(found.start[0])
    if (!index || !glyphsIn(index, found.start[1], found.end[1])) bad.push(`p.${page}: no glyphs under the passage`)
    // Moved: the position is wrong, the words still find it.
    const moved = reopened.locate({ ...anchor, position: { ...anchor.position, start: anchor.position.start + 9 } })
    if (!moved || reopened.page(moved.start[0]).slice(moved.start[1], moved.end[1]) !== anchor.quote.exact) bad.push(`p.${page}: not found by its words after its position moved`)
  }
  return bad.length ? fail(`${bad.length} of ${saved.length}: ${bad3(bad)}`) : pass(`${saved.length} passages on ${pages.length} pages found again after reopening, also when moved`)
}
