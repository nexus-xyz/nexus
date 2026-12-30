import { expect, it } from 'vitest'
import { find, indexText, LIMIT, parts } from './find'
import { openNotebook } from './read'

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

it('searches a long paste without exceeding the regular expression limit', () => {
  const paste = 'a'.repeat(50000)
  expect(find(read(raw('abc')), paste).hits).toEqual([])
  expect(find(read(raw('x' + paste)), paste).hits).toMatchObject([{ start: 1, end: 50001 }])
})

it('retries overlapping starts and keeps offsets across a long phrase', () => {
  const prefix = '𐐀'.repeat(1024)
  const query = prefix + ' name'
  const text = '𐐀' + prefix + '\n  NAME'
  expect(find(read(raw(text)), query).hits).toMatchObject([{ start: 2, end: text.length }])
})
