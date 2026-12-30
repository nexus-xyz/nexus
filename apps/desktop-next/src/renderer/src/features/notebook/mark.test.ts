import { afterEach, expect, it, vi } from 'vitest'
import { findKey } from './findKey'
import { codeWidth, drawnMatches, drawnText, ranges } from './mark'

afterEach(() => { vi.unstubAllGlobals() })

it('takes Find only with the platform modifier and keeps Enter on buttons', () => {
  expect(findKey('f', false, false, false, false)).toBeUndefined()
  expect(findKey('f', true, false, false, false)).toBe('open')
  expect(findKey('Enter', false, false, true, false)).toBeUndefined()
  expect(findKey('Escape', false, false, true, true)).toBe('close')
  for (const key of ['Enter', 'G', 'F3']) {
    expect(findKey(key, key === 'G', false, true, true)).toBe(1)
    expect(findKey(key, key === 'G', true, true, true)).toBe(-1)
  }
})

it('lines up the code mark after two empty blocks drawn as newline placeholders', () => {
  const source = 'one\n\n\nneedle'
  const before = ['one', '\n', '\n']
  const start = before.reduce((n, line) => n + codeWidth(line, true) + 1, 0)
  expect(source.slice(start)).toBe('needle')
  expect(codeWidth('\n', false)).toBe(1)
})

it('keeps every drawn match but pairs none with a hit when the counts differ', () => {
  for (const [text, hits] of [[' then word', 2], ['word then word', 1]] as const) {
    const drawn = drawnMatches(text, 'word', hits)
    expect(drawn.paired).toBe(false)
    expect(drawn.matches.length).toBeGreaterThan(0)
  }
  const drawn = drawnMatches('word then word', 'word', 2)
  expect(drawn.paired).toBe(true)
  expect(drawn.matches.map(match => match.index)).toEqual([0, 10])
})

it('matches the second line of a Markdown fence and the prose after it at their range offsets', () => {
  const nodes = [{ at: 0, node: { data: 'ab' } }, { at: 3, node: { data: 'xyz' } }, { at: 7, node: { data: 'after' } }]
  const text = drawnText(nodes)
  expect(drawnMatches(text, 'xyz', 1).matches[0]?.index).toBe(3)
  expect(drawnMatches(text, 'after', 1).matches[0]?.index).toBe(7)
  expect(drawnMatches(text, 'ab xyz', 1).matches[0]?.index).toBe(0)
})

// The least of a drawn root: its text nodes, each in a block of its own.
function root(texts: string[], excerpt?: string) {
  const nodes = texts.map(data => {
    const block = {}
    return { data, length: data.length, textContent: data, parentElement: { closest: (selector: string) => selector.startsWith('p, ') ? block : null } }
  })
  let at = 0
  vi.stubGlobal('document', { createTreeWalker: () => ({ nextNode: () => nodes[at++] ?? null }) })
  vi.stubGlobal('NodeFilter', { SHOW_TEXT: 4 })
  vi.stubGlobal('Range', class {
    text = ''
    from = 0
    setStart(node: { data: string }, from: number) { this.text = node.data; this.from = from }
    setEnd(_node: unknown, to: number) { this.text = this.text.slice(this.from, to) }
  })
  return {
    hasAttribute: (name: string) => name === 'data-prose',
    querySelector: (selector: string) => selector === '[data-excerpt]' && excerpt ? { firstChild: { data: excerpt, textContent: excerpt } } : null,
  } as unknown as HTMLElement
}

it('keeps the visible highlights and shows the current match apart when the counts differ', () => {
  const hit = (start: number) => ({ cell: 0, output: -1, length: 40, start, end: start + 4, excerpt: 'word' })
  const hits = [hit(0), hit(10), hit(20)]
  function draw(excerpt?: string) {
    const added: [boolean, string][] = []
    const missing = ranges(root(['word one', 'word two'], excerpt), hits, 'word', hits[0]!,
      (found, range) => added.push([found === hits[0], (range as unknown as { text: string }).text]))
    return { missing, added }
  }
  expect(draw()).toEqual({ missing: true, added: [[false, 'word'], [false, 'word']] })
  expect(draw('word').added).toEqual([[false, 'word'], [false, 'word'], [true, 'word']])
})

it('separates prose blocks that have no text between them', () => {
  const found: string[] = []
  const hits = [{ cell: 0, output: -1, length: 10, start: 0, end: 10 }]
  ranges(root(['Title', 'text']), hits, 'title text', hits[0]!, () => found.push('range'))
  expect(found).toEqual(['range'])
  ranges(root(['Title', 'text']), hits, 'titletext', hits[0]!, () => found.push('joined'))
  expect(found).toEqual(['range'])
})
