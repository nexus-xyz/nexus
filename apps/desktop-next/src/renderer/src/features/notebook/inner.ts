import { math } from '@streamdown/math'
import type { Root } from 'mdast'
import remarkParse from 'remark-parse'
import { defaultRemarkPlugins, parseMarkdownIntoBlocks } from 'streamdown/core'
import { unified } from 'unified'
import { richText, withoutMarks } from '@/lib/richText'

const early = unified().use(remarkParse).use(Object.values(defaultRemarkPlugins))

/** The parser and the plugins of the reader. Until the math library is here, it reads with `early`. */
export const reader = early().use([math.remarkPlugin!])

/** The language of a fence that stands for a picture or HTML. A notebook cannot know it, so it cannot write one. */
export const PART = 'part-' + crypto.randomUUID()

export const FENCE = new RegExp('```' + PART + '\\n(\\d+)\\n```', 'g')

export const fence = (index: number) => '\n\n```' + PART + '\n' + index + '\n```\n\n'

// This parse comes on top of the reader's own, and a hostile text of 64 KB can hold each of them for seconds.
const LIMIT = 16 * 1024

/** True when the reader takes `text` as one block and finds each of its `count` fences. A code fence or a comment that
 *  is still open before one would hide it, and all that follows. */
export function holds(text: string, count: number) {
  if (text.replace(FENCE, '').length > LIMIT) return false
  const rich = richText(text)
  const all = (drawn: string, parser: { parse(text: string): Root }) => {
    if (parseMarkdownIntoBlocks(drawn).length !== 1) return false
    const found = parser.parse(drawn).children.filter(node => node.type === 'code' && node.lang === PART)
    return found.length === count && found.every((node, index) => 'value' in node && node.value === String(index))
  }
  return all(rich, reader) && (!rich.includes('$$') || all(withoutMarks(rich, false), early))
}
