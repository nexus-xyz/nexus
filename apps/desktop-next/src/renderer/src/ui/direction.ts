import type { Element, ElementContent, Root } from 'hast'

const BLOCKS = new Set(['p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'ul', 'ol', 'li', 'blockquote', 'table', 'th', 'td'])
// Hebrew, Arabic and the other scripts that Unicode keeps in its right-to-left ranges.
const LETTER = /(?=\p{L})(?:([\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufeff\u{10800}-\u{10fff}\u{1e800}-\u{1efff}])|.)/u

type Direction = 'ltr' | 'rtl'

/** The direction of the first letter. Code says nothing about it, and formulas are still code here. */
function first(node: ElementContent): Direction | undefined {
  if (node.type === 'text') {
    const letter = LETTER.exec(node.value)
    return letter ? (letter[1] ? 'rtl' : 'ltr') : undefined
  }
  if (node.type !== 'element' || node.tagName === 'code') return
  for (const child of node.children) {
    const direction = first(child)
    if (direction) return direction
  }
}

function mark(node: Element | Root, around: Direction) {
  for (const child of node.children) {
    if (child.type !== 'element' || child.tagName === 'code') continue
    const direction = (BLOCKS.has(child.tagName) && first(child)) || around
    if (direction !== around) child.properties.dir = direction
    mark(child, direction)
  }
}

/**
 * Rehype: each block reads in the direction of its first letter, as `dir="auto"` does. Only a block that differs from
 * the one around it gets a `dir`. `dir="auto"` itself would count the letters of code and formulas.
 */
export const direction = () => (tree: Root) => mark(tree, 'ltr')
