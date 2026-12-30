// What a person sees: the text of a cell through the same parser and math engine that draw it.
import { math } from '@streamdown/math'
import katex from 'katex'
import type { Root, RootContent } from 'mdast'
import remarkParse from 'remark-parse'
import { defaultRemarkPlugins } from 'streamdown/core'
import { unified } from 'unified'
import { expect, it } from 'vitest'
import { richText } from '@/lib/richText'
import { splitProse } from './prose'

const reader = unified().use(remarkParse).use(Object.values(defaultRemarkPlugins)).use([math.remarkPlugin!])

/** The displayed formulas and the words around them. Throws when a formula cannot be drawn. */
function read(source: string) {
  const formulas: string[] = []
  let words = ''
  for (const part of splitProse(source, new Map())) {
    if (part.kind !== 'markdown') continue
    const nodes: (Root | RootContent)[] = [reader.runSync(reader.parse(richText(part.text))) as Root]
    for (const next of nodes) {
      if ('children' in next) nodes.push(...next.children)
      // The math plugin adds its own kinds of node.
      const node = next as { type: string; value: string; meta?: string | null }
      if (node.type === 'math') {
        // The parser takes text beside the opening dollars for a label and never draws it.
        expect(node.meta).toBeFalsy()
        katex.renderToString(node.value, { displayMode: true, throwOnError: true })
        formulas.push(node.value)
      } else if (node.type === 'text') words += node.value
    }
  }
  return { formulas, words }
}

it.each([
  ['beside both delimiters', '$$x + y\n= z$$\n\nAfter.'],
  ['beside the opening one', '$$\\begin{align*} a &= 1 \\\\\n b &= 2 \\end{align*}\n$$\n\nAfter.'],
  ['beside the closing one', '$$\nx + y\n= z$$\nAfter.'],
  ['in the middle of a sentence', 'See $$x\n+ y$$ After.'],
])('displays a formula with text %s, whole', (_name, source) => {
  const { formulas, words } = read(source)
  expect(formulas).toHaveLength(1)
  expect(formulas[0]).toMatch(/^\s*(x|\\begin)/)
  expect(formulas[0]).toMatch(/(z|\{align\*\}|y)\s*$/)
  expect(words).toContain('After.')
})

it.each([
  ['a quote', '> $$x\n> = z$$\n>\n> After.'],
  ['a quote, delimiters alone', '> $$\n> x = z\n> $$ After.'],
  ['a list', '- item\n- $$x\n  = z$$ After.'],
])('keeps a formula inside %s', (_name, source) => {
  const { formulas, words } = read(source)
  expect(formulas).toHaveLength(1)
  expect(formulas[0]).not.toContain('>')
  expect(words).toContain('After.')
})

it('draws the dollars inside the words of a formula', () => {
  const { formulas } = read('$$\\begin{equation*}\nq, \\quad \\text{for $|q|<1$ and $n$}.\n\\end{equation*}$$')
  expect(formulas).toHaveLength(1)
  expect(formulas[0]).toContain('|q|<1')
})

it('leaves prices and code as they were written', () => {
  const source = 'Pay $5 and $10.\n\n```\n$$x\ny$$\n```'
  expect(splitProse(source, new Map())).toEqual([{ kind: 'markdown', text: source }])
  expect(read(source).formulas).toEqual([])
})

it('stays quick on a long line of delimiters', () => {
  for (const source of ['$'.repeat(60000), '$$a\n'.repeat(15000), '\\begin{'.repeat(9000), '$$' + '$a '.repeat(20000) + '\n$$', '> '.repeat(30000) + '$$a\nb$$']) {
    const start = performance.now()
    splitProse(source, new Map())
    expect(performance.now() - start).toBeLessThan(1000)
  }
})
