import { math } from '@streamdown/math'
import type { Root, RootContent } from 'mdast'
import remarkParse from 'remark-parse'
import { defaultRemarkPlugins } from 'streamdown/core'
import { unified } from 'unified'
import { richText } from '@/lib/richText'

// The parser and the plugins of the reader, so that the index holds what it draws.
const reader = unified().use(remarkParse).use(Object.values(defaultRemarkPlugins)).use([math.remarkPlugin!])

// The parser runs on the reader's thread. A longer hostile text can hold it for more than 50 ms.
export const LIMIT = 4 * 1024

/** The text to search as it is, for Markdown that is too costly to parse. A picture's bytes are no words. */
export function source(markdown: string) {
  const text = markdown.replace(/(data:image\/[\w.+-]+[;,])[^)\s"'>]+/g, '$1')
  if (text.length > LIMIT) return text
}

const inline = new Set(['emphasis', 'strong', 'delete', 'link', 'linkReference', 'text', 'inlineCode', 'html'])

/** The words that `source` draws as Markdown: no marks, addresses, fence languages or formulas. */
export function rendered(markdown: string) {
  const whole = source(markdown)
  if (whole !== undefined) return whole
  const text = richText(markdown)
  let out = ''
  try {
    const tree = reader.runSync(reader.parse(text)) as Root
    // No recursion: a hostile notebook can nest thousands of quotes.
    const nodes: (Root | RootContent | '\n')[] = [tree]
    // The reader draws the footnotes after everything else.
    const notes: RootContent[] = []
    const seen = new Set<RootContent>()
    for (let node = nodes.pop(); node !== undefined; node = nodes.pop()) {
      if (node === '\n') {
        if (out && !out.endsWith('\n')) out += '\n'
      } else if (node.type === 'footnoteDefinition' && !seen.has(node)) {
        seen.add(node)
        notes.push(node)
      } else {
        const block = node.type !== 'root' && !inline.has(node.type)
        if (block) {
          if (out && !out.endsWith('\n')) out += '\n'
          nodes.push('\n')
        }
        if (node.type === 'break') out += '\n'
        else if (node.type === 'text' || node.type === 'inlineCode' || node.type === 'html') out += node.value
        // A formula is drawn by KaTeX, which the highlights skip.
        else if (node.type === 'code') out += node.lang === 'formula' ? '' : node.value
        else if ('children' in node) for (let i = node.children.length - 1; i >= 0; i--) nodes.push(node.children[i]!)
      }
      if (!nodes.length) while (notes.length) nodes.push(notes.pop()!)
    }
  } catch {
    return markdown
  }
  return out.replace(/\n$/, '')
}
