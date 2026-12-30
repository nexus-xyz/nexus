import { htmlLanguage } from '@codemirror/lang-html'
import { markdownLanguage } from '@codemirror/lang-markdown'
import { fileReference } from '@/lib/fileLinks'
import type { Picture } from './notebook'
import { unnumbered } from './output/equations'

type Part =
  | { kind: 'markdown'; text: string; plain?: boolean }
  | { kind: 'html'; html: string }
  | { kind: 'missing'; name: string }
  | { kind: 'picture'; alt: string; src: string; name?: string }
  | { kind: 'picture'; alt: string; path: string }

// Only change complete pairs. In particular, an environment already inside display math stays there.
function formulas(text: string) {
  if (!text.includes('$') && !text.includes('\\begin{')) return text
  return text.split(/(\r?\n[ \t]*\r?\n)/).map(paragraph).join('')
}

function paragraph(text: string) {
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
      const end = match.index + mark.length
      let span = unnumbered(text.slice(open.at, end))
      const bare = mark.startsWith('\\end')
      // Streamdown treats same-line double dollars as inline, where KaTeX rejects a tag.
      const tagged = mark === '$$' && !span.includes('\n') && /\\tag\b/.test(span)
      if (bare || tagged || (mark === '$' && span.includes('\n'))) {
        const body = bare ? span : span.slice(mark.length, -mark.length).trim()
        span = '\n$$\n' + body + '\n$$\n'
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

// Return long prose as plain text to bound the work of both Markdown parsers.
const PROSE_LIMIT = 64 * 1024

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
  if (!/[<$\\!]/.test(source)) return [{ kind: 'markdown', text: source }]
  const parts: Part[] = []
  let from = 0
  let words = ''
  let tableEnd = 0
  let link: { at: number; href: string } | undefined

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
      words += formulas(html.slice(images[0]!.length))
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
      // A pasted row on its own has no header separator, so the grammar sees a paragraph.
      if (name === 'Paragraph' && /^\|[^\n]*\|$/.test(source.slice(node.from, to))) tableEnd = to
      const media = name === 'Paragraph' && /^<(?:svg|video)\b/i.test(source.slice(node.from, to))
      if (!media && !['CodeBlock', 'FencedCode', 'InlineCode', 'HTMLBlock', 'HTMLTag', 'Image', 'Comment', 'CommentBlock', 'ProcessingInstruction', 'ProcessingInstructionBlock'].includes(name)) return
      words += formulas(source.slice(from, node.from))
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
  words += formulas(source.slice(from))
  flush()
  return parts
}
