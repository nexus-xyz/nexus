import type { PDFDocumentProxy } from 'pdfjs-dist'
import type { Card, Hue, Pair } from '@shared/pdfNotes'
import { cardPicture } from './cardPicture'
import { openPdf } from './file'
import type { Box } from './read/glyphs'
import { curvesOf } from './read/ink'
import { RGB } from './read/marks'

// A copy of the file with the notes in it, for any other app: highlights as highlights with their words, drawings as
// ink, and a card as a picture of itself with its words behind it. pdf.js writes it after what the file has, which
// stays as it is (nexus #2968).

export type Written = { page: number; hue: Hue } & ({ kind: 'highlight'; boxes: readonly Box[]; words?: string } | { kind: 'ink'; width: number; strokes: readonly (readonly Pair[])[] } | { kind: 'card'; at: Pair; card: Card })

/** `AnnotationEditorType` of pdf.js. */
const TYPES = { highlight: 9, ink: 15, card: 13 }
const INK = [17, 17, 19]
const AUTHOR = 'Nexus'
const STRENGTH = 0.4

/** What pdf.js keeps of a new mark until it writes the file. */
async function serialized(pdf: PDFDocumentProxy, mark: Written, id: string): Promise<object> {
  const page = await pdf.getPage(mark.page)
  const view = page.getViewport({ scale: 1 })
  const at = (x: number, y: number) => view.convertToPdfPoint(x, y) as [number, number]
  const rectOf = (boxes: readonly Box[]) => {
    let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity
    for (const [l, t, r, b] of boxes) {
      const [x1, y1] = at(l, t)
      const [x2, y2] = at(r, b)
      left = Math.min(left, x1, x2)
      top = Math.min(top, y1, y2)
      right = Math.max(right, x1, x2)
      bottom = Math.max(bottom, y1, y2)
    }
    return [left, top, right, bottom]
  }
  const note = (words: string | undefined, rect: number[]) => (words ? { popup: { contents: words, rect: [rect[2]!, rect[3]! - 100, rect[2]! + 180, rect[3]!] } } : {})
  const common = { annotationType: TYPES[mark.kind], pageIndex: mark.page - 1, user: AUTHOR, date: new Date(), rotation: 0 }
  if (mark.kind === 'highlight') {
    const rect = rectOf(mark.boxes)
    return {
      ...common,
      color: RGB[mark.hue],
      opacity: STRENGTH,
      rect,
      quadPoints: mark.boxes.flatMap(([l, t, r, b]) => [at(l, t), at(r, t), at(l, b), at(r, b)].flat()),
      outlines: mark.boxes.map(([l, t, r, b]) => [at(l, b), at(l, t), at(r, t), at(r, b)].flat()),
      ...note(mark.words, rect),
    }
  }
  if (mark.kind === 'ink') {
    const all = mark.strokes.flat()
    const wide = mark.width
    const rect = rectOf(all.map(([x, y]): Box => [x - wide, y - wide, x + wide, y + wide]))
    const lines = mark.strokes.map((points) => [NaN, NaN, NaN, NaN, ...at(...points[0]!), ...curvesOf(points).flatMap((curve) => curve.flatMap((one) => at(...one)))])
    return { ...common, color: INK, opacity: 1, thickness: wide, rect, paths: { lines, points: mark.strokes.map((points) => points.flatMap((one) => at(...one))) } }
  }
  const [x, y] = mark.at
  const rect = rectOf([[x, y, x + mark.card.size[0], y + mark.card.size[1]]])
  return { ...common, bitmapId: id, bitmap: cardPicture(mark.card, mark.hue), rect, ...note(mark.card.text.trim(), rect) }
}

/** The file's bytes with the marks in it. It is read once more before it is given: what is not whole is no copy. */
export async function withMarks(bytes: Uint8Array, marks: readonly Written[]): Promise<Uint8Array> {
  const file = openPdf(bytes)
  let copy: ReturnType<typeof openPdf> | undefined
  try {
    const pdf = await file.pdf
    const before = await countOn(pdf, marks)
    for (const [n, mark] of marks.entries()) pdf.annotationStorage.setValue(`pdfjs_internal_editor_${n}`, await serialized(pdf, mark, `card-${n}`))
    const written = await pdf.saveDocument()
    copy = openPdf(written)
    const again = await copy.pdf
    const after = await countOn(again, marks)
    if (again.numPages !== pdf.numPages || [...after].some(([page, count]) => count < before.get(page)! + marks.filter((mark) => mark.page === page).length)) throw new Error("The new copy didn't open correctly, so it wasn't saved.")
    return written
  } finally {
    file.close()
    copy?.close()
  }
}
async function countOn(pdf: PDFDocumentProxy, marks: readonly Written[]): Promise<Map<number, number>> {
  const counts = new Map<number, number>()
  for (const page of new Set(marks.map((mark) => mark.page))) counts.set(page, (await (await pdf.getPage(page)).getAnnotations()).length)
  return counts
}
