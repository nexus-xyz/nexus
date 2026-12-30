import { DOMParser } from '@xmldom/xmldom'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { find, indexText, LIMIT, MAX_QUERY } from './find'
import { openNotebook } from './read'
import { parts } from './parts'
import { LIMIT as PARSED } from './rendered'

beforeEach(() => {
  vi.stubGlobal('DOMParser', class {
    parseFromString(html: string) {
      return { body: new DOMParser().parseFromString('<body>' + html + '</body>', 'text/html').documentElement }
    }
  })
})
afterEach(() => { vi.unstubAllGlobals() })

function read(...cells: unknown[]) {
  const file = openNotebook(JSON.stringify({ nbformat: 4, cells }))
  if (file.kind !== 'notebook') throw new Error(file.kind)
  return indexText(parts(file.notebook.cells))
}

const raw = (source: string) => ({ cell_type: 'raw', source })
const code = (source: string, ...outputs: unknown[]) => ({ cell_type: 'code', source, outputs })
const result = (data: Record<string, string>) => ({ output_type: 'display_data', data })

it('finds cells beyond the virtual window and restarts in reading order after an edit', () => {
  const above = Array.from({ length: 2000 }, () => raw('elsewhere'))
  const last = code('RandomizedSearchCV', result({ 'text/plain': 'RandomizedSearchCV' }))
  expect(find(read(...above, last), 'randomizedsearchcv').hits).toMatchObject([{ cell: 2000, output: -1 }, { cell: 2000, output: 0 }])
  expect(find(read(raw('new'), ...above, last), 'RandomizedSearchCV').hits[0]?.cell).toBe(2001)
  expect(find(read(...above), 'RandomizedSearchCV')).toEqual({ hits: [], more: false })
})

it('uses visible terminal text across colours and line breaks', () => {
  const sections = read(code('',
    { output_type: 'stream', text: 'stale\rhel\x1b[32mlo\x1b[0m\n  world' },
    { output_type: 'error', traceback: ['hel\x1b[31mlo', 'world'] }))
  expect(find(sections, 'hello world').hits).toMatchObject([{ output: 0, start: 0 }, { output: 1, start: 0 }])
  expect(find(sections, 'stale').hits).toHaveLength(0)
})

it('searches markdown, raw and rich alternatives, including output 51, without indexing scripts', () => {
  const sections = read({ cell_type: 'markdown', source: '# [x]' }, raw('[x]'),
    code('', ...Array(49).fill(result({ 'text/plain': 'other' })),
      result({ 'text/html': '<script>bad()</script><p>[x]</p>', 'text/plain': '[x]' }),
      result({ 'text/html': '<b>[x]</b>', 'text/plain': '[x]' })))
  expect(find(sections, '[x]').hits.map(h => h.output)).toEqual([-1, -1, 49, 50])
  expect(find(sections, 'bad').hits).toHaveLength(0)
})

it('caps the count only if there is another hit and never spans cells', () => {
  const sections = read(raw('a'.repeat(LIMIT)), raw('b'))
  expect(find(sections, 'a').more).toBe(false)
  expect(find(sections, 'a b').hits).toHaveLength(0)
  const many = find(read(raw('x'.repeat(LIMIT + 1))), 'x')
  expect(many.more).toBe(true)
  expect(many.hits).toHaveLength(LIMIT)
})

it('uses the reader fallback only for missing or blank HTML alternatives', () => {
  const sections = [...parts([{ kind: 'code', key: 'a', at: 1, source: '', outputs: [
    { kind: 'html', html: '<table></table>', scripts: false, plain: '  ' },
    { kind: 'html', html: '<img>', scripts: false, plain: 'caption' },
  ] }], html => html === '<table></table>' ? 'A  B' : undefined)]
  expect(sections.map(section => section.text)).toEqual(['', 'A  B', 'caption'])
})

it('ignores broken or empty cells and empty queries', () => {
  const sections = read(null, raw(''), code(''), raw('Visible'))
  expect(sections).toEqual([{ cell: 3, output: -1, text: 'Visible' }])
  for (const query of ['', '  ', 'longer than the text']) expect(find(sections, query)).toEqual({ hits: [], more: false })
})

it('keeps source offsets after letters whose lowercase form takes more space', () => {
  const text = 'İ Straße 𐐀WORD'
  const [hit] = find(read(raw(text)), '𐐨word').hits
  expect(text.slice(hit?.start, hit?.end)).toBe('𐐀WORD')
})

it('accepts the longest query and ignores oversized pastes before compiling a pattern', () => {
  const text = 'a'.repeat(50000)
  const sections = read(raw(text))
  expect(find(sections, text.slice(0, MAX_QUERY)).hits[0]?.end).toBe(MAX_QUERY)
  expect(find(sections, text.slice(0, MAX_QUERY + 1))).toEqual({ hits: [], more: false })
  expect(find(sections, text)).toEqual({ hits: [], more: false })
})

it('counts the visible word after a hidden address, path or comment only once', () => {
  for (const source of [
    '[docs](https://example.com/word) then word',
    '![chart](word.png "word") then word',
    '<!-- word -->\nword',
    'a <!-- word --> word',
    '[docs][word] then word\n\n[word]: https://example.com/word',
    '<a title="word">word</a>',
  ]) {
    const sections = read({ cell_type: 'markdown', source })
    expect(find(sections, 'word').hits, source).toHaveLength(1)
  }
})

it('finds the text shown by the HTML fallback without indexing hidden attributes or content', () => {
  const sections = read({
    cell_type: 'markdown',
    source: 'Above\n\n<div title="unseen">Visible <strong>heading</strong><p hidden>concealed</p></div>\n\nBelow',
  })
  expect(find(sections, 'above visible heading below').hits).toHaveLength(1)
  expect(find(sections, 'unseen').hits).toHaveLength(0)
  expect(find(sections, 'concealed').hits).toHaveLength(0)
})

it('decodes Markdown entities once and preserves literal entities in code and plain text', () => {
  const sections = read(
    { cell_type: 'markdown', source: 'Fish &amp;amp; Chips\n\nCake&nbsp;and&#32;tea\n\n`Fish &amp;amp; Chips`' },
    { cell_type: 'markdown', source: 'x'.repeat(PARSED) + '\nFish &amp;amp; Chips' },
  )
  expect(find(sections, 'Fish &amp; Chips').hits.map(hit => hit.cell)).toEqual([0])
  expect(find(sections, 'Cake and tea').hits.map(hit => hit.cell)).toEqual([0])
  expect(find(sections, 'Fish &amp;amp; Chips').hits.map(hit => hit.cell)).toEqual([0, 1])
})

it('keeps literal addresses in code, raw text and visible autolinks', () => {
  const source = '[docs](word)'
  const sections = read(code(source), raw(source), { cell_type: 'markdown', source: '`[docs](word)` and <https://example.com/word>' })
  expect(find(sections, 'word').hits.map(hit => hit.cell)).toEqual([0, 1, 2, 2])
})

it('keeps array indices unless a reference definition resolves the second label', () => {
  const markdown = (source: string) => read({ cell_type: 'markdown', source })
  for (const [source, query] of [
    ['Use grid[row][column] here.', 'column'],
    ['data["a"][key]', 'key'],
    ['See m[i][j] in the table.', 'j'],
  ] as const) expect(find(markdown(source + '\n\n[other]: /path'), query).hits).toHaveLength(1)
  expect(find(markdown('[docs][Two  Words]\n\n[two words]: /path'), 'words').hits).toHaveLength(0)
})

const prose = (source: string) => read({ cell_type: 'markdown', source })
const count = (sections: ReturnType<typeof read>, query: string) => find(sections, query).hits.length

it('counts only the words that the reader draws', () => {
  for (const [source, query, hits] of [
    ['![word chart](data:image/png;base64,AAAA) then word', 'word', 1],
    ['$\\theta$ and theta', 'theta', 1],
    ['```python\nprint(1)\n```', 'python', 0],
    ['## Title', '#', 0],
    ['```\n' + 'needle\n' + 'x\n'.repeat(49) + 'needle\n' + 'x\n'.repeat(9) + '```', 'needle', 2],
  ] as const) expect(count(prose(source), query), source).toBe(hits)
  const markdown = read(code('', result({ 'text/markdown': '[docs](https://x.test/word) then word' })))
  expect(count(markdown, 'word')).toBe(1)
})

it('finds the words that a person sees through Markdown marks', () => {
  for (const [source, query] of [
    ['**Random** forest', 'random forest'],
    ['the `fit` method', 'fit method'],
    ['snake\\_case', 'snake_case'],
    ['**hel**lo', 'hello'],
    ['> one\n> two', 'one two'],
    ['- [x] done\n\n| left | right |\n|---|---|\n| a | b |', 'left right a b'],
  ] as const) expect(count(prose(source), query), source).toBe(1)
})

it('searches the source of a text that is too large to parse, without the bytes of its pictures', () => {
  const mark = '**Random** forest'
  const filler = '\n\n' + 'x '.repeat(PARSED / 2)
  for (const [source, hits] of [[mark, 1], [mark + filler, 0]] as const) {
    expect(count(prose(source), 'random forest')).toBe(hits)
    expect(count(prose(source), 'random')).toBe(1)
  }
  const picture = prose('**Random** forest ![](data:image/png;base64,' + 'QUJD'.repeat(PARSED) + ')')
  expect(count(picture, 'random forest')).toBe(1)
  expect(count(picture, 'QUJD')).toBe(0)
})
