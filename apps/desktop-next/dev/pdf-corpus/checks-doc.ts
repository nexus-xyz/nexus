import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { glyphsUnder, marksIn } from '../../src/renderer/src/features/pdf/read/marks'
import { pageTyped, printed } from '../../src/renderer/src/features/pdf/read/labels'
import { fold } from '../../src/renderer/src/features/pdf/read/pageIndex'
import { band } from '../../src/renderer/src/features/pdf/read/preview'
import { recolour } from '../../src/renderer/src/features/pdf/read/theme'
import { textAcross } from '../../src/renderer/src/features/pdf/read/text'
import { textBlock } from '../../src/renderer/src/features/pdf/read/textBlock'
import { blockText, blockWords, type Line, linesOf, type PageTruth, type Rect, type Word, expectedLabels, expectedOutline, qpdfJson } from './truth'
import { prose, centre, type Ctx, drawPage, edgeBand, fail, goesTo, openNode, type Outcome, pass, plainLine, skip, words } from './ctx'
import { trials } from './checks-text'

// The corpus runner's checks of the document's parts: labels, outline, links, save, import, tiles, zoom and theme.

export async function labels(ctx: Ctx): Promise<Outcome> {
  if (!ctx.qpdf) return skip('qpdf is not installed')
  const json = qpdfJson(ctx.path, ['pagelabels'])
  if (!json) return skip('qpdf could not read the file')
  const n = ctx.pages
  const expected = expectedLabels(json, n)
  if (!expected) return printedNumbers(ctx)
  const wrong: string[] = []
  let count = 0
  expected.forEach((want, at) => {
    const got = printed(ctx.labels, at + 1) ?? ''
    if (got !== want) {
      count++
      if (wrong.length < 3) wrong.push(`p.${at + 1} shows ${JSON.stringify(got)}, the PDF says ${JSON.stringify(want)}`)
    }
  })
  // Typing a label goes to the first page that has it.
  let typed = 0
  for (let page = 1; page <= n; page += Math.max(Math.floor(n / 12), 1)) {
    const label = expected[page - 1]!
    if (!label) continue
    const first = expected.indexOf(label) + 1 || page
    if (pageTyped(ctx.labels, label) !== first) {
      count++
      wrong.push(`typing ${JSON.stringify(label)} does not go to page ${first}`)
    }
    typed++
  }
  const distinct = new Set(expected).size
  return count === 0 ? pass(`all ${n} labels match the PDF's own (${distinct} distinct); ${typed} typed labels resolve`) : fail(`${count} wrong: ${wrong.join(' | ')}`)
}

/** The page number a page prints in its top or bottom tenth, by poppler: a line there that starts or ends with a word of one to four digits. */
function printedNumber(truth: PageTruth): number | undefined {
  for (const line of linesOf(truth)) {
    const middle = (line.rect[1] + line.rect[3]) / 2
    const edge = edgeBand(truth.size[1])
    if (middle > edge && middle < truth.size[1] - edge) continue
    for (const word of [line.words[0], line.words.at(-1)]) if (word && /^[0-9]{1,4}$/.test(word.text)) return Number(word.text)
  }
}

/** A PDF with no `/PageLabels`: if the pages print their own numbers at a steady offset from the PDF's (page 300 prints 292), the reader should show them. */
async function printedNumbers(ctx: Ctx): Promise<Outcome> {
  if (!ctx.poppler) return skip('the PDF has no /PageLabels, and pdftotext is not installed to read its printed numbers')
  const found: [number, number][] = []
  for (const page of await ctx.sample()) {
    const truth = ctx.truth(page)
    const number = truth && printedNumber(truth)
    if (number !== undefined) found.push([page, number])
  }
  return checkPrintedNumbers(found, ctx.labels)
}

export function checkPrintedNumbers(found: [number, number][], labels: Ctx['labels']): Outcome {
  const offsets = new Map<number, number>()
  for (const [page, number] of found) offsets.set(page - number, (offsets.get(page - number) ?? 0) + 1)
  const [offset, agree] = [...offsets].reduce<[number, number] | undefined>((best, one) => (!best || one[1] > best[1] ? one : best), undefined) ?? []
  const shown = (labels ?? []).flatMap((label, at) => label ? [[at + 1, label] as const] : [])
  if (offset === undefined || agree === undefined || found.length < 4 || agree * 10 < found.length * 6) {
    const reason = found.length ? `prints a number on ${found.length} sampled pages but not at one steady offset` : 'prints no page numbers that poppler finds'
    const detail = `the PDF has no /PageLabels and ${reason}`
    const first = shown[0]
    return first ? fail(`${detail}, but the reader shows ${shown.length} labels (p.${first[0]} shows ${JSON.stringify(first[1])})`) : skip(detail)
  }
  if (offset === 0) {
    const other = shown.find(([page, label]) => label !== String(page))
    return other ? fail(`printed numbers equal page numbers, but the reader shows p.${other[0]} as ${JSON.stringify(other[1])}`) : skip('no /PageLabels; printed numbers equal page numbers; nothing to show')
  }
  const wrong = found
    .filter(([page, number]) => {
      const label = printed(labels, page)
      return (page - number === offset || label !== undefined) && label !== String(number)
    })
    .slice(0, 3)
    .map(([page, number]) => `p.${page} prints ${number}, the reader shows ${JSON.stringify(printed(labels, page))}`)
  const detail = `no /PageLabels; ${agree} of ${found.length} sampled pages print their number at an offset of ${offset} (p.${found[0]![0]} prints ${found[0]![1]})`
  return wrong.length ? fail(`${detail}, but the reader does not show them: ${wrong.join(' | ')}`) : pass(`${detail}; the reader shows them`)
}

export async function outline(ctx: Ctx): Promise<Outcome> {
  if (!ctx.qpdf) return skip('qpdf is not installed')
  const json = qpdfJson(ctx.path, ['outlines'])
  if (!json) return skip('qpdf could not read the file')
  const expected = expectedOutline(json)
  const ours = ctx.outline
  if (!expected.length) return ours.length ? fail(`the PDF has no outline but the sidebar lists ${ours.length} entries`) : skip('the PDF has no outline, and the sidebar shows none')
  let [at, lost, wrong] = [0, 0, 0]
  const examples: string[] = []
  for (const entry of ours) {
    const title = plainLine(entry.title)
    const found = expected.slice(at).findIndex((item) => plainLine(item.title) === title)
    if (found < 0) {
      lost++
      if (examples.length < 3) examples.push(`${JSON.stringify(entry.title)} is not in the PDF's outline`)
      continue
    }
    const item = expected[at + found]!
    at += found + 1
    if (item.page !== undefined && entry.to && item.page !== entry.to.page) {
      wrong++
      if (examples.length < 3) examples.push(`${JSON.stringify(entry.title)} goes to p.${entry.to.page}, the PDF says p.${item.page}`)
    }
  }
  const withPage = expected.filter((item) => item.page !== undefined).length
  const detail = `${ours.length} entries in the sidebar, ${expected.length} in the PDF (${withPage} with a page)`
  return lost === 0 && wrong === 0 && ours.length * 100 >= withPage * 98 ? pass(`${detail}; titles and pages match`) : fail(`${detail}; ${lost} not in the PDF, ${wrong} on the wrong page: ${examples.join(' | ')}`)
}

type Label = { kind: 'figure' } | { kind: 'table' } | { kind: 'heading'; name: string } | { kind: 'statement'; name: string } | { kind: 'equation' }

function labelOf(word: string): Label | undefined {
  switch (fold(word).replace(/\.+$/, '')) {
    case 'figure':
    case 'fig':
      return { kind: 'figure' }
    case 'table':
      return { kind: 'table' }
    case 'section':
    case 'sec':
      return { kind: 'heading', name: 'section' }
    case 'chapter':
      return { kind: 'heading', name: 'chapter' }
    case 'appendix':
      return { kind: 'heading', name: 'appendix' }
    case 'theorem':
    case 'lemma':
    case 'proposition':
    case 'corollary':
    case 'definition':
    case 'algorithm':
      return { kind: 'statement', name: fold(word).replace(/\.+$/, '') }
    case 'equation':
    case 'eq':
    case 'eqn':
      return { kind: 'equation' }
  }
}

/** A reference's number as printed ("3.2", "A.1", "(5)"): digits and dots, maybe a letter first or last. */
function numberOf(text: string): string | undefined {
  const number = text.replace(/^[(),;:.[\]]+|[(),;:.[\]]+$/g, '')
  return number && [...number].length <= 8 && /[0-9]/.test(number) && /^[A-Za-z0-9.]+$/.test(number) && /^[0-9A-Z]/.test(number) ? number : undefined
}

/** Whether a line opens a figure's or table's caption: "Figure 3." or "Table 2:" (a number that ends in a colon or a full stop), as a body line that starts with "Figure 3 shows" does not. */
function isCaption(line: Line): boolean {
  const first = line.words[0] && fold(line.words[0].text).replace(/\.+$/, '')
  const second = line.words[1] && fold(line.words[1].text)
  return ['figure', 'fig', 'table'].includes(first ?? '') && !!second && /^[0-9]/.test(second) && /[:.]$/.test(second)
}

function onLine(truth: PageTruth, rect: Rect): { inside: Word[]; before?: Word } {
  const inside: Word[] = []
  let before: Word | undefined
  for (const word of truth.blocks.flatMap(blockWords)) {
    const [x, y] = centre(word.rect)
    if (x >= rect[0] - 1 && x <= rect[2] + 1 && y >= rect[1] - 1 && y <= rect[3] + 1) inside.push(word)
    else {
      const across = Math.min(word.rect[3], rect[3]) - Math.max(word.rect[1], rect[1])
      if (word.rect[2] <= rect[0] + 3 && word.rect[0] > rect[0] - 90 && across >= 0.5 * (rect[3] - rect[1])) before = before && before.rect[2] >= word.rect[2] ? before : word
    }
  }
  return { inside, before }
}

interface Link {
  rect: Rect
  to: { page: number; down: number }
}

/** The internal links of page `page`, as the reader follows them: where they land, and the link's box in points from the page's top left. */
async function internalLinks(ctx: Ctx, page: number): Promise<{ links: Link[]; dead: number }> {
  const proxy = await ctx.pdf.getPage(page)
  const view = proxy.getViewport({ scale: 1 })
  const links: Link[] = []
  let dead = 0
  for (const told of (await proxy.getAnnotations()) as { subtype: string; dest?: unknown; rect: number[] }[]) {
    if (told.subtype !== 'Link' || !told.dest) continue
    const to = await goesTo(ctx.pdf, told.dest).catch(() => undefined)
    if (!to) {
      dead++
      continue
    }
    const [a, b] = [view.convertToViewportPoint(told.rect[0]!, told.rect[1]!), view.convertToViewportPoint(told.rect[2]!, told.rect[3]!)] as [[number, number], [number, number]]
    links.push({ rect: [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[0], b[0]), Math.max(a[1], b[1])], to })
  }
  return { links, dead }
}

/** A section can land above a figure. Ignore prose in a neighbouring column. */
export function proseBeforeCaption(lines: Line[], lands: number, caption: Line): boolean {
  const [left, top, right] = caption.rect
  let count = 0
  for (const line of lines) {
    const [x, y, end] = line.rect
    if (y <= lands + 2 || y >= top || line.words.length < 6) continue
    const overlap = Math.min(end, right) - Math.max(x, left)
    if (overlap >= 0.5 * Math.min(end - x, right - left) && ++count >= 2) return true
  }
  return false
}

export async function links(ctx: Ctx): Promise<Outcome> {
  if (!ctx.poppler) return skip('pdftotext is not installed')
  let [internal, testable, landed, bands, covered, dead] = [0, 0, 0, 0, 0, 0]
  const bad: string[] = []
  const seen: string[] = []
  const bandSeen: string[] = []
  let bandTests = 0
  for (const page of await ctx.sample()) {
    const truth = ctx.truth(page)
    if (!truth) continue
    const found = await internalLinks(ctx, page)
    dead += found.dead
    for (const link of found.links) {
      internal++
      const to = link.to.page
      // Where the link lands: the caption of a figure or table at the landing, whatever the link says. A figure's anchor sits above its drawing (the caption up to 450 points below it), a table's at its caption. The reader previews a link with `band`.
      const target = ctx.truth(to)
      const height = (await ctx.size(to))[1]
      const lands = link.to.down > 0 ? link.to.down * height : undefined
      if (bandTests < 80 && target && lands !== undefined) {
        const lines = linesOf(target)
        const caption = lines
          .filter((line) => isCaption(line) && line.rect[1] >= lands - 30 && line.rect[1] <= lands + 450)
          .reduce<Line | undefined>((best, line) => (!best || Math.abs(line.rect[1] - lands) < Math.abs(best.rect[1] - lands) ? line : best), undefined)
        const key = caption && `${to}:${Math.trunc(caption.rect[1])}`
        if (caption && key && !bandSeen.includes(key) && !proseBeforeCaption(lines, lands, caption)) {
          bandSeen.push(key)
          bandTests++
          bands++
          const shown = await ctx.text(to)
          const box = band(shown, lands)
          if (box[1] <= caption.rect[1] + 2 && box[3] >= caption.rect[3] - 2) covered++
          else if (bad.length < 4) bad.push(`p.${to}: the preview band [${box.map((side) => side.toFixed(0)).join(', ')}] misses the caption at y ${caption.rect[1].toFixed(0)} (the link lands at ${lands.toFixed(0)})`)
        }
      }
      const { inside, before } = onLine(truth, link.rect)
      const number = numberOf(inside.map((word) => word.text).join(' '))
      if (!before || !number) continue
      const label = labelOf(before.text)
      if (!label || seen.includes(`${to}:${number}`) || testable >= 60) continue
      seen.push(`${to}:${number}`)
      if (!target) continue
      testable++
      const plain = plainLine(target.plain)
      let found_: boolean
      switch (label.kind) {
        case 'figure':
          found_ = ['figure', 'fig.', 'fig'].some((name) => plain.includes(`${name} ${number}`))
          break
        case 'table':
          found_ = plain.includes(`table ${number}`)
          break
        case 'heading':
          found_ = plain.includes(`${label.name} ${number}`) || linesOf(target).some((line) => line.words[0]?.text.replace(/\.+$/, '') === number)
          break
        case 'statement':
          found_ = plain.includes(`${label.name} ${number}`)
          break
        case 'equation':
          found_ = plain.includes(`(${number})`)
          break
      }
      if (found_) landed++
      else if (bad.length < 4) bad.push(`p.${page}: ${JSON.stringify(before.text)} ${number} goes to p.${to}, which does not say it`)
    }
  }
  if (internal === 0) return skip(`no internal links on the sampled pages${dead ? ` (${dead} links with a destination that does not resolve)` : ''}`)
  if (testable === 0 && bands === 0) return skip(`${internal} internal links, none named by a Figure, Table, Section or similar word and none landing at a caption to check`)
  const detail = `${internal} internal links, ${landed} of ${testable} named ones land on a page that says so; ${covered} of ${bands} caption bands (found by where the links land) cover their caption${dead ? `; ${dead} link destinations do not resolve` : ''}`
  return landed * 10 >= testable * 9 && covered * 10 >= bands * 9 ? pass(detail) : fail(`${detail}; ${bad.join(' | ')}`)
}

function qpdfCheck(path: string): number | null {
  return spawnSync('qpdf', ['--check', path], { stdio: 'ignore' }).status
}

export async function save(ctx: Ctx): Promise<Outcome> {
  if (!ctx.qpdf) return skip('qpdf is not installed')
  const folder = mkdtempSync(join(tmpdir(), 'pdf-corpus-save-'))
  try {
    const [source, copy] = [join(folder, 'source.pdf'), join(folder, 'copy.pdf')]
    writeFileSync(source, ctx.bytes)
    const page = (await ctx.sample())[0] ?? 1
    const note = 'A note from the corpus runner.'
    const size = await ctx.size(page)
    const box: [number, number, number, number] = [Math.min(72, size[0] / 4), Math.min(72, size[1] / 4), Math.min(200, size[0] / 2), Math.min(90, size[1] / 2)]
    // The app's own `withMarks`. It is imported by a name that TypeScript does not follow: `copy.ts` reaches the whole window
    // through `file.ts`, which this project (of the Node side) does not hold. The runner's tests give it `openNode` for `file.ts`.
    const copyModule = '../../src/renderer/src/features/pdf/copy'
    const { withMarks } = (await import(/* @vite-ignore */ copyModule)) as { withMarks(bytes: Uint8Array, marks: { kind: 'highlight'; page: number; hue: 'ice'; boxes: (readonly number[])[]; words?: string }[]): Promise<Uint8Array> }
    let written: Uint8Array
    try {
      written = await withMarks(ctx.bytes, [{ kind: 'highlight', page, hue: 'ice', boxes: [box], words: note }])
    } catch (error) {
      const why = error instanceof Error ? error.message : String(error)
      return /password|encrypt/i.test(why) ? skip(`the PDF is encrypted, which a copy with notes refuses (${why})`) : fail(`the copy was refused: ${why}`)
    }
    writeFileSync(copy, written)
    const why: string[] = []
    const [before, after] = [qpdfCheck(source), qpdfCheck(copy)]
    if (after !== 0 && !(before === 3 && after === 3)) why.push(`qpdf --check says ${after} of the copy (of the original: ${before})`)
    const again = openNode(written)
    try {
      const pdf = await again.pdf
      if (pdf.numPages !== ctx.pages) why.push(`the copy has ${pdf.numPages} pages, the original ${ctx.pages}`)
      const marks = (await (await pdf.getPage(page)).getAnnotations()) as { subtype: string; contentsObj?: { str?: string }; textContent?: string[] }[]
      if (!marks.some((mark) => mark.subtype === 'Highlight' && ((mark.contentsObj?.str ?? '') === note || mark.textContent?.includes(note)))) why.push(`the note is not in the copy (${marks.length} annotations on p.${page})`)
    } catch (error) {
      why.push(`the copy does not open: ${error instanceof Error ? error.message : String(error)}`)
    } finally {
      again.close()
    }
    if (Buffer.compare(readFileSync(source), Buffer.from(ctx.bytes)) !== 0) why.push('the original changed')
    return why.length ? fail(why.join('; ')) : pass(`a copy with a note on p.${page} passes qpdf --check, reopens with the note, +${written.length - ctx.bytes.length} bytes`)
  } finally {
    rmSync(folder, { recursive: true, force: true })
  }
}

/** `plain` (a PDF with a plain cross-reference table) with one annotation added to its page `number`, by an incremental update written by hand, as another app would. */
function foreignUpdate(plain: Buffer, number: number, generation: number, annotation: string): Buffer | string {
  const text = plain.toString('latin1')
  const startx = text.lastIndexOf('startxref')
  const prev = Number(/startxref\s+(\d+)/.exec(text.slice(startx))?.[1])
  if (!(prev >= 0) || !text.slice(prev, prev + 8).startsWith('xref')) return 'a cross-reference stream'
  const trailer = text.slice(text.lastIndexOf('trailer'), startx)
  const root = /\/Root\s+(\d+\s+\d+\s+R)/.exec(trailer)?.[1]
  const size = Number(/\/Size\s+(\d+)/.exec(trailer)?.[1])
  if (!root || !(size > 0)) return 'an unreadable trailer'
  const object = (n: number, g: number) => {
    const found = new RegExp(`(?:^|[\\r\\n])${n} ${g} obj\\b`).exec(text)
    if (!found) return
    const from = found.index + found[0].length
    return text.slice(from, text.indexOf('endobj', from)).trim()
  }
  const dict = object(number, generation)
  if (!dict?.startsWith('<<') || !dict.endsWith('>>')) return 'an unreadable page dictionary'
  let [items, body] = ['', dict]
  const direct = /\/Annots\s*\[([^\]]*)\]/.exec(dict)
  const indirect = /\/Annots\s+(\d+)\s+(\d+)\s+R/.exec(dict)
  if (direct) {
    if (direct[1]!.includes('<<')) return 'a page with annotation dictionaries inside its own'
    ;[items, body] = [direct[1]!.trim(), dict.replace(direct[0], '')]
  } else if (indirect) {
    const list = /\[([^\]]*)\]/.exec(object(Number(indirect[1]), Number(indirect[2])) ?? '')
    if (!list) return 'an annotation list that does not read'
    ;[items, body] = [list[1]!.trim(), dict.replace(indirect[0], '')]
  }
  const pieces: Buffer[] = [plain.at(-1) === 10 ? Buffer.alloc(0) : Buffer.from('\n')]
  let length = plain.length + pieces[0]!.length
  const add = (content: string) => {
    const offset = length
    const piece = Buffer.from(content, 'latin1')
    pieces.push(piece)
    length += piece.length
    return offset
  }
  const pageAt = add(`${number} ${generation} obj\n${body.slice(0, -2).trimEnd()} /Annots [${items} ${size} 0 R] >>\nendobj\n`)
  const annotAt = add(`${size} 0 obj\n${annotation}\nendobj\n`)
  const tableAt = length
  const entry = (offset: number, g: number) => `${String(offset).padStart(10, '0')} ${String(g).padStart(5, '0')} n \n`
  add(`xref\n${number} 1\n${entry(pageAt, generation)}${size} 1\n${entry(annotAt, 0)}trailer\n<< /Size ${size + 1} /Prev ${prev} /Root ${root} >>\nstartxref\n${tableAt}\n%%EOF\n`)
  return Buffer.concat([plain, ...pieces])
}

export async function importMarks(ctx: Ctx): Promise<Outcome> {
  if (!ctx.qpdf || !ctx.poppler) return skip('qpdf and pdftotext are needed')
  const folder = mkdtempSync(join(tmpdir(), 'pdf-corpus-import-'))
  try {
    // Another app's update is a plain cross-reference table: rewrite the file that way first.
    const [source, rewritten] = [join(folder, 'source.pdf'), join(folder, 'plain.pdf')]
    writeFileSync(source, ctx.bytes)
    const made = spawnSync('qpdf', ['--object-streams=disable', source, rewritten], { stdio: 'ignore' })
    if (made.status !== 0 && made.status !== 3) return skip('qpdf could not rewrite the file with a plain cross-reference table')
    const plain = readFileSync(rewritten)
    const tried: string[] = []
    const reread = openNode(new Uint8Array(plain))
    try {
      const reader = await reread.pdf
      const done = new Set<number>()
      for (const trial of await trials(ctx, 6)) {
        const word = trial.block.lines[Math.floor(trial.block.lines.length / 2)]?.words.find((one) => [...one.text].length >= 6 && /^\p{L}+$/u.test(one.text))
        if (!word || done.has(trial.page)) continue
        done.add(trial.page)
        const page = trial.page
        const proxy = await reader.getPage(page)
        const view = proxy.getViewport({ scale: 1 })
        const [a, b] = [view.convertToPdfPoint(word.rect[0], word.rect[1]), view.convertToPdfPoint(word.rect[2], word.rect[3])] as [[number, number], [number, number]]
        const [l, r, bottom, top] = [Math.min(a[0], b[0]), Math.max(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[1], b[1])]
        const annotation = `<< /Type /Annot /Subtype /Highlight /Rect [${l} ${bottom} ${r} ${top}] /QuadPoints [${l} ${top} ${r} ${top} ${l} ${bottom} ${r} ${bottom}] /C [1 1 0] /F 4 >>`
        const ref = (proxy as unknown as { ref: { num: number; gen: number } }).ref
        const marked = foreignUpdate(plain, ref.num, ref.gen, annotation)
        if (typeof marked === 'string') {
          tried.push(`p.${page} cannot take the update (${marked})`)
          if (tried.length >= 3) break
          continue
        }
        // What the reader offers of the file: the marks of other apps (`marksIn`), and what each becomes as a note.
        const foreign = openNode(new Uint8Array(marked))
        try {
          const offered = await marksIn(await foreign.pdf)
          const mark = offered.find((one) => one.page === page && one.kind === 'highlight' && Math.abs(one.box[0] - word.rect[0]) < 3 && Math.abs(one.box[1] - word.rect[1]) < 3)
          if (!mark || mark.kind !== 'highlight') return fail(`p.${page}: the highlight over ${JSON.stringify(word.text)} is not offered (${offered.length} marks found)`)
          const { glyphs } = await ctx.text(page)
          const span = glyphsUnder(glyphs, mark.boxes)
          if (!span) return fail(`p.${page}: the highlight over ${JSON.stringify(word.text)} has no letters under it`)
          const said = textAcross({ page: page - 1, glyph: span[0] }, { page: page - 1, glyph: span[1] }, (at) => (at === page - 1 ? { glyphs, height: view.height } : { glyphs: [], height: 0 }))
          return words(said).join(' ') === words(word.text).join(' ') ? pass(`p.${page}: a foreign highlight over ${JSON.stringify(word.text)} is offered and lands on those words`) : fail(`p.${page}: a highlight over ${JSON.stringify(word.text)} lands on ${JSON.stringify(said)}`)
        } finally {
          foreign.close()
        }
      }
    } finally {
      reread.close()
    }
    return skip(`no page of the sample could take a foreign highlight: ${tried.length ? tried.join(', ') : 'no paragraph with a long word'}`)
  } finally {
    rmSync(folder, { recursive: true, force: true })
  }
}

export function tiles(): Outcome {
  return skip('not in this app: pdf.js draws each page whole, and the reader has no tiled render of its own to compare')
}

const area = (rect: Rect) => Math.max(rect[2] - rect[0], 0) * Math.max(rect[3] - rect[1], 0)
const overlap = (a: Rect, b: Rect) => area([Math.max(a[0], b[0]), Math.max(a[1], b[1]), Math.min(a[2], b[2]), Math.min(a[3], b[3])])

export async function zoom(ctx: Ctx): Promise<Outcome> {
  if (!ctx.poppler) return skip('pdftotext is not installed')
  const tried = await trials(ctx, 8)
  if (!tried.length) return skip('no paragraph of three lines on the sampled pages')
  const bad: string[] = []
  for (const trial of tried) {
    const truth = ctx.wordReference(trial.page)
    if (!truth) continue
    const { glyphs } = await ctx.text(trial.page)
    const middle = trial.block.lines[Math.floor(trial.block.lines.length / 2)]!
    // The longest word of the middle line: a double tap on a lone formula symbol has no paragraph to find.
    const word = middle.words.filter((one) => [...one.text].length >= 4 && /^\p{L}+$/u.test(one.text)).reduce<Word | undefined>((best, one) => (!best || [...one.text].length > [...best.text].length ? one : best), undefined)
    if (!word) continue
    const [x, y] = centre(word.rect)
    const size = await ctx.size(trial.page)
    const name = `p.${trial.page} at (${x.toFixed(0)},${y.toFixed(0)})`
    const block = textBlock(glyphs, x, y)
    if (!block) {
      bad.push(`${name}: no block`)
      continue
    }
    const text = (rect: readonly number[]) => `[${rect.map((side) => side.toFixed(0)).join(', ')}]`
    if (!block.every(Number.isFinite) || block[2] - block[0] < 10 || block[3] - block[1] < 5) {
      bad.push(`${name}: an empty or broken block ${text(block)}`)
      continue
    }
    if (block[0] < -1 || block[1] < -1 || block[2] > size[0] + 1 || block[3] > size[1] + 1) {
      bad.push(`${name}: the block ${text(block)} is outside the ${size[0].toFixed(0)} x ${size[1].toFixed(0)} page`)
      continue
    }
    if (overlap(block, trial.block.rect) < 0.5 * Math.min(area(trial.block.rect), area(block))) {
      bad.push(`${name}: the block ${text(block)} is not on the paragraph ${text(trial.block.rect)}`)
      continue
    }
    // Another column beside the paragraph is not part of its block.
    for (const other of truth.blocks) {
      const apart = other.rect[0] >= trial.block.rect[2] - 2 || other.rect[2] <= trial.block.rect[0] + 2
      const across = Math.min(other.rect[3], trial.block.rect[3]) - Math.max(other.rect[1], trial.block.rect[1])
      // Entry numbers and dot leaders that poppler splits from their titles are not a column of text.
      if (apart && across > 0.3 * (other.rect[3] - other.rect[1]) && prose(blockText(other)).length >= 3 && overlap(block, other.rect) > 0.4 * area(other.rect)) {
        bad.push(`${name}: the block spans the column or note beside it ${text(other.rect)}`)
        break
      }
    }
  }
  return bad.length ? fail(`${bad.length} of ${tried.length}: ${bad.slice(0, 3).join(' | ')}`) : pass(`${tried.length} smart-zoom blocks are non-empty, on the page, on their paragraph and not merged across columns`)
}

/** OKLab (Ottosson's matrices) of an sRGB pixel, for lightness, chroma and hue. */
function oklab(r: number, g: number, b: number): [number, number, number] {
  const lin = (c: number) => (c / 255 <= 0.04045 ? c / 255 / 12.92 : ((c / 255 + 0.055) / 1.055) ** 2.4)
  const [lr, lg, lb] = [lin(r), lin(g), lin(b)]
  const l = Math.cbrt(0.41222147 * lr + 0.53633254 * lg + 0.051445995 * lb)
  const m = Math.cbrt(0.2119035 * lr + 0.6806995 * lg + 0.10739696 * lb)
  const s = Math.cbrt(0.08830246 * lr + 0.28171885 * lg + 0.6299787 * lb)
  return [0.21045426 * l + 0.7936178 * m - 0.004072047 * s, 1.9779985 * l - 2.4285922 * m + 0.4505937 * s, 0.025904037 * l + 0.78277177 * m - 0.80867577 * s]
}

/** Whether `text` carries an accent: a letter beyond ASCII with a mark, or a combining mark. */
const accented = (text: string) => [...text].some((c) => (c >= 'À' && c <= 'ɏ' && c !== '×' && c !== '÷') || (c >= '̀' && c <= 'ͯ'))

const luminance = (data: Uint8ClampedArray) => {
  let sum = 0
  for (let at = 0; at < data.length; at += 4) sum += (0.2126 * data[at]! + 0.7152 * data[at + 1]! + 0.0722 * data[at + 2]!) / 255
  return sum / Math.max(data.length / 4, 1)
}

export async function theme(ctx: Ctx): Promise<Outcome> {
  const pages = await ctx.renderPages(6)
  if (!pages.length) return skip('the PDF has no pages to draw')
  // Pale fills: draw the pages in Light and in Dark (the reader's own `recolour`, the slow way of what its shader does) and compare each pale coloured pixel's hue; and the paper itself (a scan's page is all picture) must turn dark.
  let [pale, kept, sepiaKept] = [0, 0, 0]
  let worstTurn = 0
  const paper: string[] = []
  const turnOf = (from: [number, number, number], to: [number, number, number]) => (((Math.atan2(to[2], to[1]) - Math.atan2(from[2], from[1])) * 180) / Math.PI + 540) % 360 - 180
  for (const page of pages) {
    const light = await drawPage(ctx.pdf, page, 1.5)
    const dark = new Uint8ClampedArray(light.data)
    recolour('dark', dark, light.width)
    const sepia = new Uint8ClampedArray(light.data)
    recolour('sepia', sepia, light.width)
    const [lightMean, darkMean] = [luminance(light.data), luminance(dark)]
    if (lightMean > 0.6 && darkMean > 0.5) paper.push(`p.${page} is ${lightMean.toFixed(2)} light and ${darkMean.toFixed(2)} on Dark`)
    for (let at = 0; at < light.data.length; at += 4) {
      // A pale colour has lightness over 0.85 and a clear chroma.
      const from = oklab(light.data[at]!, light.data[at + 1]!, light.data[at + 2]!)
      if (from[0] < 0.85 || Math.hypot(from[1], from[2]) < 0.035) continue
      pale++
      const turn = Math.abs(turnOf(from, oklab(dark[at]!, dark[at + 1]!, dark[at + 2]!)))
      worstTurn = Math.max(worstTurn, turn)
      if (turn <= 12) kept++
      if (Math.abs(turnOf(from, oklab(sepia[at]!, sepia[at + 1]!, sepia[at + 2]!))) <= 12) sepiaKept++
    }
  }
  // Accents: no upright glyph's tint box is taller than the band the reader cuts it to (0.74 em up, 0.22 em down).
  let accents = 0
  const tall: string[] = []
  for (const page of pages)
    for (const glyph of (await ctx.text(page)).glyphs) {
      if (accented(glyph.text) && glyph.em >= 4 && glyph.box[2] - glyph.box[0] <= 2 * glyph.em) {
        accents++
        const high = glyph.box[3] - glyph.box[1]
        if (high > 0.96 * glyph.em + 0.8 && tall.length < 3) tall.push(`p.${page} ${JSON.stringify(glyph.text)} ${high.toFixed(1)} pt for a ${glyph.em.toFixed(1)} pt em`)
      }
    }
  const hueOk = pale < 200 || kept * 10 >= pale * 9
  const hue = pale < 200 ? 'no pale fills to check' : `${kept} of ${pale} pale pixels keep their hue on Dark (worst turn ${worstTurn.toFixed(0)} degrees; ${sepiaKept} on Sepia, informational)`
  const accent = accents === 0 ? 'no accented glyphs to check' : `${accents} accented glyphs, ${tall.length} too tall`
  if (hueOk && !tall.length && !paper.length) return pass(`paper turns dark on ${pages.length} pages; ${hue}; ${accent}`)
  return fail(`${hue}; ${accent}${paper.length ? `; the paper stays light: ${paper.join(' | ')}` : ''}${tall.length ? `: ${tall.join(' | ')}` : ''}`)
}
