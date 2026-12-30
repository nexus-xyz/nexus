import { expect, it } from 'vitest'
import { openNotebook } from './read'

function read(cells: unknown[]) {
  const opened = openNotebook(JSON.stringify({ nbformat: 4, metadata: { kernelspec: { language: 'Julia' } }, cells }))
  if (opened.kind !== 'notebook') throw new Error(opened.kind)
  return opened.notebook
}

function outputs(...items: unknown[]) {
  const [cell] = read([{ cell_type: 'code', source: [], outputs: items }]).cells
  if (cell?.kind !== 'code') throw new Error('No code cell')
  return cell.outputs
}

it('distinguishes a truncated file, other JSON and a legacy notebook', () => {
  expect(openNotebook('{')).toEqual({ kind: 'unreadable', why: 'not-json' })
  expect(openNotebook('{"nbformat":4,"cells":null}')).toEqual({ kind: 'unreadable', why: 'not-a-notebook' })
  expect(openNotebook('{"nbformat":3,"worksheets":[]}')).toEqual({ kind: 'old-format', version: 3 })
})

it('keeps the cells on either side of damaged data, including attachments and execution numbers', () => {
  const book = read([
    { cell_type: 'markdown', source: ['One\n', 'two'], attachments: { photo: { 'image/png': ['a', 'b'] } } },
    null,
    { cell_type: 'raw', source: [{}] },
    { cell_type: 'code', execution_count: 0, source: 'x', outputs: [null] },
  ])
  expect(book.language).toBe('julia')
  expect(book.cells).toMatchObject([
    { kind: 'markdown', at: 1, source: 'One\ntwo', attachments: new Map([['photo', { type: 'image/png', data: 'ab' }]]) },
    { kind: 'broken', at: 2 },
    { kind: 'broken', at: 3 },
    { kind: 'code', at: 4, count: 0, source: 'x', outputs: [{ kind: 'unsupported' }] },
  ])
})

it('retains cell identities across insertions and distinguishes duplicates', () => {
  const cell = { cell_type: 'raw', source: 'a' }
  const before = read([cell, cell, { ...cell, id: 'abc' }]).cells.map((c) => c.key)
  const after = read([{ ...cell, source: '' }, cell, cell, { ...cell, source: 'edited', id: 'abc' }]).cells
  expect(new Set(before).size).toBe(3)
  expect(after.slice(1).map((c) => c.key)).toEqual(before)
})

it('joins only adjacent chunks of the same stream and preserves trace lines', () => {
  const log = { output_type: 'stream', text: ['a', 'b'] }
  expect(outputs(log, { ...log, text: 'c' }, { ...log, name: 'stderr' }, log, { output_type: 'error', ename: 'Oops', evalue: 'bad', traceback: ['x', 'y'] })).toEqual([
    { kind: 'text', from: 'stdout', text: 'abc' },
    { kind: 'text', from: 'stderr', text: 'ab' },
    { kind: 'text', from: 'stdout', text: 'ab' },
    { kind: 'error', name: 'Oops', message: 'bad', trace: 'x\ny' },
  ])
})

it('picks rich forms in order and substitutes a static image for scripted HTML', () => {
  const result = (data: object) => ({ output_type: 'execute_result', data: { ...data, 'text/plain': ['alt'] } })
  const image = { 'image/svg+xml': ['<svg/>'], 'image/png': 'a' }
  const latex = { ...image, 'text/latex': 'x' }
  const md = { ...latex, 'text/markdown': '# Hi' }
  const script = '<SCRIPT src=x></SCRIPT>'
  expect(outputs(result({ ...md, 'text/html': ['<table>', '<td>set one = 1</td></table>'] }), result({ ...md, 'text/html': script }), result({ 'text/html': script }), result(md), result(latex), result({}))).toEqual([
    { kind: 'html', html: '<table><td>set one = 1</td></table>', scripts: false, plain: 'alt' },
    { kind: 'picture', picture: { type: 'image/svg+xml', data: '<svg/>' }, plain: 'alt' },
    { kind: 'html', html: script, scripts: true, plain: 'alt' },
    { kind: 'markdown', text: '# Hi' },
    { kind: 'latex', tex: 'x', plain: 'alt' },
    { kind: 'text', from: 'result', text: 'alt' },
  ])
})

it('marks a JavaScript output as interactive, keeping words for a person but not the script', () => {
  const result = (data: object) => ({ output_type: 'display_data', data: { 'application/javascript': 'go()', ...data } })
  expect(outputs(
    result({ 'text/plain': '<demo.Script object>' }),
    result({ 'application/example': 'x', 'text/plain': 'A chart of sales' }),
    result({ 'image/png': 'YQ==' }),
  )).toEqual([
    { kind: 'unsupported', type: 'application/javascript' },
    { kind: 'unsupported', type: 'application/javascript', plain: 'A chart of sales' },
    { kind: 'picture', picture: { type: 'image/png', data: 'YQ==' } },
  ])
})

it('drops Python object descriptions only when another format is present', () => {
  const result = (plain: string, rest = {}) => ({ output_type: 'execute_result', data: { 'text/plain': plain, ...rest } })
  const plot = '<Figure size 200x100 with 2 Axes>'
  const image = { 'image/png': 'YQ==' }
  const html = { 'text/html': '<b>Hi</b>' }
  expect(outputs(
    result(plot),
    result(plot, image),
    result('<demo.Panel object>', html),
    result("<class 'demo.Row'>", html),
    result('<demo.Map at 0x1234>', { 'application/example': '{}' }),
    result('<demo.Panel object>\nNotes', html),
    result('<title>', html),
  )).toEqual([
    { kind: 'text', from: 'result', text: plot },
    { kind: 'picture', picture: { type: 'image/png', data: 'YQ==' } },
    { kind: 'html', html: '<b>Hi</b>', scripts: false },
    { kind: 'html', html: '<b>Hi</b>', scripts: false },
    { kind: 'unsupported', type: 'application/example' },
    { kind: 'html', html: '<b>Hi</b>', scripts: false, plain: '<demo.Panel object>\nNotes' },
    { kind: 'html', html: '<b>Hi</b>', scripts: false, plain: '<title>' },
  ])
})

it('omits empty HTML displays without hiding another nonempty format', () => {
  const empty = { 'text/html': '', 'text/plain': '<demo.Empty object>' }
  expect(outputs(
    { output_type: 'display_data', data: empty },
    { output_type: 'display_data', data: { 'text/html': [] } },
    { output_type: 'display_data', data: { 'text/html': '', 'text/plain': '' } },
    { output_type: 'display_data', data: { ...empty, 'text/markdown': 'Next' } },
    { output_type: 'display_data', data: { 'text/html': '', 'text/plain': '42' } },
  )).toEqual([{ kind: 'markdown', text: 'Next' }, { kind: 'text', from: 'result', text: '42' }])
})

it('shows nothing for a display without data, and keeps the notice for data it cannot draw', () => {
  const display = (data: object) => ({ output_type: 'display_data', data })
  expect(outputs(display({}), display({ 'application/example': {} }))).toEqual([{ kind: 'unsupported', type: 'application/example' }])
})
