import { htmlLanguage } from '@codemirror/lang-html'
import { markdownLanguage } from '@codemirror/lang-markdown'
import { fileReference } from '@/lib/fileLinks'
import type { Picture } from './notebook'
import { fence, holds } from './inner'
import { unnumbered } from './output/equations'
import { tooHeavy } from './weight'

export type Part =
  /** `inner`: the pictures and HTML that stand in the text as a fence with their index. */
  | { kind: 'markdown'; text: string; plain?: boolean; inner?: Part[] }
  | { kind: 'html'; html: string }
  | { kind: 'missing'; name: string }
  | { kind: 'picture'; alt: string; src: string; name?: string }
  | { kind: 'picture'; alt: string; path: string }

// Only change complete pairs. In particular, an environment already inside display math stays there.
// `text` starts at `at` in `source`. `kept` says that a formula must stay in its line.
function formulas(source: string, at: number, text: string, kept: Kept, room: Room) {
  if (!text.includes('$') && !text.includes('\\begin{')) return text
  // Code or a picture can stand before `text` on its first line.
  const head = source.slice(source.lastIndexOf('\n', at - 1) + 1, at)
  let out = ''
  for (const [i, piece] of text.split(/(\r?\n[ \t]*\r?\n)/).entries()) {
    out += paragraph(piece, i ? '' : head, at, kept, room)
    at += piece.length
  }
  return out
}

type Kept = (from: number, to: number) => boolean

// What displays may still add to a cell. Each one repeats the quote and list marks of its line, and a hostile line has
// thousands of marks before thousands of formulas.
type Room = { left: number }

// The parser reads these as one block or one span, which a display would cut in two.
const WHOLE = /^(?:Table|ATXHeading\d|SetextHeading\d|Emphasis|StrongEmphasis|Strikethrough|Link)$/

// The words after a display start a line. There they must not start a list, a quote or a heading.
const BLOCK_MARK = /[ \t]*(?:(?=(?:[-+*]|#{1,6})[ \t]|>)|\d{1,9}(?=[.)][ \t]))/y

// The quote and list marks before a formula. A line that a display adds needs them too.
const CONTAINER = /^[ \t]*(?:>[ \t]*)*(?:(?:[-*+]|\d{1,9}[.)])[ \t]+)?/
const LINE_END = /[ \t]*(?=\r?\n|$)/y

// The parser draws a display only when each pair of dollars has its own line. It drops text beside the first pair.
function display(body: string, cont: string) {
  return '\n' + cont + '$$\n' + body + '\n' + cont + '$$\n' + cont
}

// The chat reads `$x$` as a formula and adds dollars. Inside a formula's words that breaks it. TeX ignores the spaces.
const inner = (tex: string) => tex.replace(/(?<![\\$])\$(?![\s$])((?:\\.|[^\\$\n])+?)(?<!\s)\$(?!\$)/g, '$$ $1 $$')

function paragraph(text: string, head: string, at: number, kept: Kept, room: Room) {
  let out = ''
  let from = 0
  let open: { at: number; end: string } | undefined
  for (const match of text.matchAll(/\\(?:\\|\$|\[|\]|(?:begin|end)\{[a-zA-Z]+\*?\})|\$\$?/g)) {
    const [mark] = match
    if (mark === '\\\\' || mark === '\\$') continue
    if (!open) {
      if (mark.startsWith('\\end') || mark === '\\]') continue
      open = { at: match.index, end: mark.replace('begin', 'end').replace('[', ']') }
    } else if (mark === open.end) {
      let end = match.index + mark.length
      let span = unnumbered(text.slice(open.at, end))
      if (open.end !== '$') span = inner(span)
      const bare = mark.startsWith('\\end')
      // Streamdown treats same-line double dollars as inline, where KaTeX rejects a tag.
      const tagged = mark === '$$' && !span.includes('\n') && /\\tag\b/.test(span)
      const split = mark === '$$' && span.includes('\n')
      // Jupyter displays `$$x$$` wherever it stands.
      const alone = mark === '$$' && !split && span.slice(2, -2).trim() !== '' && !kept(at + open.at, at + end)
      if (bare || tagged || split || alone || (mark === '$' && span.includes('\n'))) {
        const line = text.lastIndexOf('\n', open.at)
        const before = (line < 0 ? head : '') + text.slice(line + 1, open.at)
        const prefix = CONTAINER.exec(before)![0]
        const cont = prefix.replace(/[-*+\d.)]/g, ' ')
        LINE_END.lastIndex = end
        // `display` adds four copies of the marks, two pairs of dollars and four line ends.
        const added = 4 * cont.length + 8
        if (added <= room.left && (!split || before !== prefix || !/^\$\$[ \t]*\r?\n/.test(span) || !/\n[ \t>]*\$\$$/.test(span) || !LINE_END.test(text))) {
          room.left -= added
          let body = bare ? span : span.slice(mark.length, -mark.length)
          if (split) {
            body = body.replace(/\n[ \t>]*$/, '')
            // A first line of its own already has its marks.
            const own = /^[ \t]*\r?\n/.exec(body)
            body = own ? body.slice(own[0].length) : cont + body.trimStart()
          } else body = cont + body.trim()
          span = display(body, cont)
          BLOCK_MARK.lastIndex = end
          const block = alone && BLOCK_MARK.exec(text)
          if (block) {
            // The backslash goes before the sign: `\-`, or `1\.`.
            span += block[0] + '\\'
            end += block[0].length
          }
        }
      } else if (mark === '$' && !/\w/.test(text[end] ?? '') && !/\s/.test(span[1]!)) {
        span = span.slice(0, -1).trimEnd() + '$'
      }
      out += text.slice(from, open.at) + span
      from = end
      open = undefined
    }
  }
  // Otherwise the renderer can take a later paragraph as the rest of an unclosed display.
  if (open?.end === '$$') return out + text.slice(from, open.at) + '\\$\\$' + text.slice(open.at + 2)
  return out + text.slice(from)
}

function image(src: string, alt: string, attachments: ReadonlyMap<string, Picture>): Part | undefined {
  if (/^data:image\/(?:png|jpeg|gif|webp|svg\+xml)(?:;[^,]*)?,/i.test(src)) return { kind: 'picture', src, alt }
  if (src.startsWith('attachment:')) {
    let name = src.slice('attachment:'.length)
    let item = attachments.get(name)
    if (!item) {
      try {
        name = decodeURIComponent(name)
      } catch {
        // A literal percent sign is valid in a name.
      }
      item = attachments.get(name)
    }
    if (!item) return { kind: 'missing', name }
    const data = item.type === 'image/svg+xml' ? ',' + encodeURIComponent(item.data.toWellFormed()) : ';base64,' + item.data
    return { kind: 'picture', alt, name, src: 'data:' + item.type + data }
  }
  // Only relative image files. Never pass a notebook's URL or an absolute path to the file reader.
  if (/^[a-z][\w+.-]*:/i.test(src)) return
  const path = fileReference(src)?.path
  if (path && !/^[/~]|:/.test(path) && /\.(?:png|jpe?g|gif|webp|svg)$/i.test(path)) return { kind: 'picture', path, alt }
}

function attribute(tag: string, key: string) {
  for (const m of tag.matchAll(/\s([\w:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/g)) {
    if (m[1]!.toLowerCase() === key) return m[2] ?? m[3] ?? m[4] ?? ''
  }
  return ''
}

// The Markdown grammar treats a whole HTML block as one token. Inspect its structure without a browser DOM.
function contents(html: string) {
  const images: string[] = []
  let words = false
  let visible = false
  htmlLanguage.parser.parse(html).iterate({
    enter({ name, from, to }) {
      if (name === 'Text' || name === 'EntityReference' || name === 'CharacterReference') {
        if (html.slice(from, to).trim()) words = true
      } else if (name === 'OpenTag' || name === 'SelfClosingTag') {
        const tag = html.slice(from, to)
        if (/^<img\b/i.test(tag)) images.push(tag)
        if (/^<(?:table|hr|svg|video|input)\b/i.test(tag)) visible = true
        return false
      }
    },
  })
  return { words, visible, images }
}

const label = (text: string) => text.replace(/[\r\n]+/g, ' ').replace(/[[\]\\|]/g, '\\$&')

// Return long prose as plain text to bound the work of both Markdown parsers. `tooHeavy` bounds the rest.
const PROSE_LIMIT = 64 * 1024

// The start of a footnote or of the address of a link, which the words of another part can use.
const DEFINITION = /^[ \t>*+\-\d.)]*\[[^[\]\n]+\]:/m

// Footnotes have one numbering and one list for the whole cell, so its parts become one text.
function together(parts: Part[]): Part[] {
  if (parts.length < 2 || !parts.some(part => part.kind === 'markdown' && DEFINITION.test(part.text))) return parts
  const inner: Part[] = []
  let text = ''
  for (const part of parts) {
    if (part.kind === 'markdown') text += part.text
    else text += fence(inner.push(part) - 1)
  }
  return holds(text, inner.length) ? [{ kind: 'markdown', text, inner }] : parts
}

export function splitProse(source: string, attachments: ReadonlyMap<string, Picture>): Part[] {
  if (source.length > PROSE_LIMIT) {
    // A single embedded image can easily exceed the prose budget.
    const single = /^!\[([^\]\n]*)\]\((data:image\/[^)]+)\)$/i.exec(source)
    if (single) {
      const part = image(single[2]!, single[1]!, attachments)
      if (part) return [part]
    }
    if (/^<img\b[^>]*>$/i.test(source)) {
      const part = image(attribute(source, 'src'), attribute(source, 'alt'), attachments)
      if (part) return [part]
    }
    return [{ kind: 'markdown', text: source, plain: true }]
  }
  if (tooHeavy(source)) return [{ kind: 'markdown', text: source, plain: true }]
  if (!/[<$\\!]/.test(source)) return [{ kind: 'markdown', text: source }]
  const parts: Part[] = []
  let from = 0
  let words = ''
  let tableEnd = 0
  let link: { at: number; href: string } | undefined
  const room: Room = { left: PROSE_LIMIT }
  // The starts of the whole blocks and spans, in order, with the furthest end up to each.
  const starts: number[] = []
  const ends: number[] = []
  const kept: Kept = (first, last) => {
    let low = 0
    let high = starts.length
    while (low < high) {
      const middle = (low + high) >> 1
      if (starts[middle]! <= first) low = middle + 1
      else high = middle
    }
    // An HTML link is open: a display would cut it, as it would a Markdown one.
    return link !== undefined || (low > 0 && ends[low - 1]! >= last)
  }
  function keep(first: number, last: number) {
    starts.push(first)
    ends.push(Math.max(last, ends.at(-1) ?? 0))
  }

  function flush() {
    if (words.trim()) parts.push({ kind: 'markdown', text: words })
    words = ''
    link = undefined
  }

  function addImage(src: string, alt: string, inTable: boolean, markdown?: string) {
    if (inTable) {
      words += label(alt)
      return
    }
    const picture = image(src, alt, attachments)
    if (picture) {
      flush()
      parts.push(picture)
    } else if (markdown) words += markdown
    else if (/^https?:\/\//i.test(src) && URL.canParse(src)) {
      words += '![' + label(alt) + '](<' + new URL(src).href + '>)'
    } else words += label(alt)
  }

  function inline(tag: string, inTable: boolean) {
    if (/^<br\b/i.test(tag)) words += inTable ? ' ' : '  \n'
    if (/^<img\b/i.test(tag)) addImage(attribute(tag, 'src'), attribute(tag, 'alt'), inTable)
    if (/^<a\s/i.test(tag)) {
      const href = attribute(tag, 'href')
      link = /^(?:https?:\/\/|mailto:)/i.test(href) && URL.canParse(href) ? { at: words.length, href: new URL(href).href } : undefined
    } else if (/^<\/a\s*>/i.test(tag) && link) {
      const body = words.slice(link.at)
      if (body.trim()) words = words.slice(0, link.at) + '[' + body + '](<' + link.href + '>)'
      link = undefined
    }
  }

  function block(html: string) {
    const { words: hasText, images, visible } = contents(html)
    if (!hasText && images.length) {
      for (const tag of images) inline(tag, false)
    } else if (hasText && images.length === 1 && html.startsWith(images[0]!)) {
      // A standalone image can start an HTML block that includes its caption.
      inline(images[0]!, false)
      const rest = html.slice(images[0]!.length)
      words += formulas(rest, 0, rest, () => false, room)
    } else if (hasText || visible) {
      flush()
      parts.push({ kind: 'html', html })
    }
  }

  // Use the editor's Markdown grammar for spans, fences, indented code, links and block boundaries.
  markdownLanguage.parser.parse(source).iterate({
    enter(node) {
      const { name, to } = node
      if (name === 'Table') tableEnd = to
      if (WHOLE.test(name)) keep(node.from, to)
      // A pasted row on its own has no header separator, so the grammar sees a paragraph.
      if (name === 'Paragraph' && /^\|[^\n]*\|$/.test(source.slice(node.from, to))) {
        tableEnd = to
        keep(node.from, to)
      }
      const media = name === 'Paragraph' && /^<(?:svg|video)\b/i.test(source.slice(node.from, to))
      if (!media && !['CodeBlock', 'FencedCode', 'InlineCode', 'HTMLBlock', 'HTMLTag', 'Image', 'Comment', 'CommentBlock', 'ProcessingInstruction', 'ProcessingInstructionBlock'].includes(name)) return
      words += formulas(source, from, source.slice(from, node.from), kept, room)
      from = to
      const raw = source.slice(node.from, to)
      if (name === 'Image') {
        const url = node.node.getChild('URL')
        const src = url ? source.slice(url.from, url.to).replace(/^<|>$/g, '') : ''
        addImage(src, raw.slice(2, raw.indexOf(']')), to <= tableEnd, raw)
      } else if (name === 'HTMLBlock' || media) block(raw)
      else if (name === 'HTMLTag') inline(raw, to <= tableEnd)
      else if (name.endsWith('Code') || name === 'CodeBlock') words += raw
      return false
    },
  })
  words += formulas(source, from, source.slice(from), kept, room)
  flush()
  return together(parts)
}
