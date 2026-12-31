import { markdownLanguage } from '@codemirror/lang-markdown'

// A short text can still make so many elements that the window stops answering. A unit is about one element on the
// page. A cell at the limit opens in one or two seconds. No text cell of the real notebooks we tried reaches it.
const LIMIT = 8000
// The parser slows down with each quote or list inside another, before there is anything to count.
const DEPTH = 100
const MARKS = new RegExp(`^(?:[ \\t]*(?:>|[-*+][ \\t]|\\d{1,9}[.)][ \\t])){${DEPTH}}`, 'm')
// A formula costs more than its text: KaTeX makes elements for each letter.
const FORMULA = 8
const LETTER = 2

/** The units of the formulas: the text between a pair of dollars, or of a `\begin` and its `\end`. */
function formulas(text: string) {
  let units = 0
  let open: { at: number; end: string } | undefined
  for (const match of text.matchAll(/\\(?:\\|\$|(?:begin|end)\{[a-zA-Z]+\*?\})|\$\$?|\n[ \t]*\n/g)) {
    const [mark] = match
    if (mark[0] === '\n') {
      open = undefined
    } else if (mark === '\\\\' || mark === '\\$') {
      continue
    } else if (!open) {
      if (!mark.startsWith('\\end')) open = { at: match.index + mark.length, end: mark.replace('begin', 'end') }
    } else if (mark === open.end) {
      units += FORMULA + LETTER * (match.index - open.at)
      open = undefined
    }
  }
  return units
}

/** True when Markdown would take too long to draw this text. */
export function tooHeavy(source: string) {
  if (MARKS.test(source)) return true
  let units = 0
  let depth = 0
  // The columns of the table we are in: a short row is filled up to them.
  let columns = 0
  let outside = ''
  let from = 0
  const cursor = markdownLanguage.parser.parse(source).cursor()
  for (;;) {
    const { name } = cursor
    let inside = true
    if (name === 'Table') {
      const header = cursor.node.getChild('TableHeader')
      columns = header?.getChildren('TableCell').length ?? 1
      units += columns
    } else if (name === 'TableRow') {
      units += columns
      inside = false
    } else if (name === 'TableHeader') {
      inside = false
    } else if (name === 'FencedCode' || name === 'CodeBlock' || name === 'InlineCode') {
      units += 2
      outside += source.slice(from, cursor.from)
      from = cursor.to
      inside = false
    } else if (name === 'HTMLBlock') {
      // Each image of an HTML block is a picture of its own.
      units += 1 + (source.slice(cursor.from, cursor.to).match(/<img\b/gi)?.length ?? 0) * 4
    } else if (name === 'HardBreak' || name === 'URL') {
      units += 2
    } else if (!name.endsWith('Mark') && !name.endsWith('Delimiter')) {
      units++
    }
    if (units > LIMIT || depth > DEPTH) return true
    if (inside && cursor.firstChild()) {
      depth++
      continue
    }
    while (!cursor.nextSibling()) {
      if (!cursor.parent()) return units + formulas(outside + source.slice(from)) > LIMIT
      depth--
    }
  }
}
