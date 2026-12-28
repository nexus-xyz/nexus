import { expect, test } from 'vitest'
import { boardOf, docOf, sheetOf } from './preview'

test('a doc gives its first blocks, as words only', () => {
  expect(docOf('---\ntitle: x\n---\n# Launch *plan*\n\nWe open on **3 March**,\nand [Ana](https://a.example) leads.\n\n- [x] One\n2. Two\n\n| Who | When |\n| --- | --- |\n| Ana | May |\n\n```ts\nlet a = 1\n```\n---\n<img src=x onerror=alert(1)>')).toEqual({
    kind: 'doc',
    blocks: [
      { is: 'h1', text: 'Launch plan' },
      { is: 'p', text: 'We open on 3 March, and Ana leads.' },
      { is: 'li', text: 'One' },
      { is: 'li', text: 'Two' },
      { is: 'row', text: 'Who  |  When' },
      { is: 'row', text: 'Ana  |  May' },
      { is: 'code', text: 'let a = 1' },
      { is: 'line', text: '' },
    ],
  })
  expect(docOf('\n\n')).toBeNull()
  const long = docOf(`${'word '.repeat(400)}\n\n${'- one\n'.repeat(90)}`)
  expect(long?.kind === 'doc' && [long.blocks.length, long.blocks[0]!.text.length]).toEqual([16, 261])
})

test('names with an underscore or a star in them stay whole', () => {
  expect(docOf('Read snake_case_name and 2 * 3 * 4')).toEqual({ kind: 'doc', blocks: [{ is: 'p', text: 'Read snake_case_name and 2 * 3 * 4' }] })
})

test('a sheet gives a corner, and says which cells it cannot work out', () => {
  const sheet = sheetOf({ tabs: [{ cells: {} }, { cells: { A1: { value: 'Team', format: { bold: true } }, B2: { value: 1200.5, format: { number: 'currency' } }, B3: { formula: '=SUM(B2:B2)' }, C2: { value: 0.12, format: { number: 'percent' } } } }] })
  expect(sheet?.kind === 'sheet' && [sheet.rows.length, sheet.rows[0]!.length, sheet.rows[0]![0], sheet.rows[1]!.slice(1, 3), sheet.rows[2]![1]]).toEqual([10, 4, { text: 'Team', bold: true }, [{ text: '$1,200.50', number: true }, { text: '12%', number: true }], { text: '', formula: true }])
  expect(sheetOf({ tabs: [] })).toBeNull()
  expect(sheetOf('nonsense')).toBeNull()
})

test('a whiteboard gives its shapes in their order, with connectors from edge to edge', () => {
  const board = boardOf({ shapes: { b: { type: 'rect', x: 200, y: 0, w: 100, h: 50, z: 'b', color: 'ice', text: 'B' }, a: { type: 'sticky', x: 0, y: 0, w: 100, h: 50, z: 'a', color: 'mint' }, c: { type: 'connector', from: { shape: 'a' }, to: { shape: 'b' }, z: 'c', color: 'ink' }, lost: { type: 'connector', from: { shape: 'toString' }, to: { shape: 'b' }, z: 'd', color: 'ink' } } })
  expect(board?.kind === 'board' && [board.box, board.shapes.map(({ is }) => is), board.shapes[2]!.line, board.shapes[2]!.arrow]).toEqual([[0, 0, 300, 50], ['sticky', 'rect', 'line'], [[100, 25], [200, 25]], true])
  expect(boardOf(null)).toBeNull()
})
