import { expect, test } from 'vitest'
import * as Y from 'yjs'
import { serializeSheet, type Sheet } from '@shared/nexus-kit/sheet'
import { asSheet, change, follow, peersOf, sheetIn } from './doc'
import type { Edits } from './edits'

const plan = (cells: NonNullable<Sheet['tabs'][number]['cells']>, more: object = {}): Sheet => ({ tabs: [{ id: 't1', name: 'Plan', cells, ...more }] })
const docOf = (sheet: Sheet) => {
  const doc = new Y.Doc()
  asSheet.seed(doc, serializeSheet(sheet))
  return doc
}
const both = (a: Y.Doc, b: Y.Doc) => {
  Y.applyUpdate(a, Y.encodeStateAsUpdate(b))
  Y.applyUpdate(b, Y.encodeStateAsUpdate(a))
}
const merge = (...all: [Sheet, Sheet, Sheet]) => JSON.parse(asSheet.merge(...(all.map(serializeSheet) as [string, string, string]))) as Sheet

test('a sheet comes out of the draft as it went in, and what is no sheet is not opened as an empty one', () => {
  const sheet: Sheet = { tabs: [{ id: 'b', name: 'B', cells: { B2: { value: 1, format: { bold: true } }, A1: { formula: '=B2' } }, columns: { C: 50 }, frozen: { rows: 1 }, dropdowns: [{ range: 'A1:A3', options: ['x'] }] }, { id: 'a', name: 'A' }] }
  expect(asSheet.read(docOf(sheet))).toBe(serializeSheet(sheet))
  for (const bad of ['x', '{}', '{"tabs":[]}', '{"tabs":[{"id":"a","name":"A","cells":{"A0":{"value":1}}}]}']) expect(() => asSheet.seed(new Y.Doc(), bad)).toThrow("can't be read")
})
test('two people change two cells, and one of them the tab that the other renames', () => {
  const a = docOf(plan({ A1: { value: 1 }, A2: { value: 2 } }))
  const b = new Y.Doc()
  Y.applyUpdate(b, Y.encodeStateAsUpdate(a))
  change(a, { tabs: { t1: { cells: { A1: { value: 10 } } } } })
  change(b, { tabs: { t1: { name: 'Budget', cells: { A2: undefined, B1: { value: 'b' } } } } })
  both(a, b)
  expect(sheetIn(a)).toEqual({ tabs: [{ id: 't1', name: 'Budget', cells: { A1: { value: 10 }, B1: { value: 'b' } } }] })
  expect(asSheet.read(b)).toBe(asSheet.read(a))
})
test('two tabs that get one name at the same moment are saved with two', () => {
  const a = docOf({ tabs: [{ id: 'x', name: 'X' }, { id: 'y', name: 'Y' }] })
  const b = new Y.Doc()
  Y.applyUpdate(b, Y.encodeStateAsUpdate(a))
  change(a, { tabs: { x: { name: 'Same' } } })
  change(b, { tabs: { y: { name: 'same' } } })
  both(a, b)
  expect(sheetIn(a).tabs.map(({ name }) => name)).toEqual(['Same', 'same (2)'])
})
test('what is followed is always what is there', () => {
  const doc = docOf(plan({ A1: { value: 1 } }))
  let told: Sheet | undefined
  const stop = follow(doc, (sheet) => (told = sheet))
  const steps: Edits[] = [
    { tabs: { t1: { cells: { A1: undefined, C3: { value: 3 } } } } },
    { tabs: { t1: { cells: { C3: undefined } } } },
    { tabs: { t1: { columns: { B: 40 }, frozen: { rows: 2 }, name: 'Next' } } },
    { add: [{ id: 'n', name: 'New', cells: { A1: { value: 'n' } } }] },
    { tabs: { n: { cells: { A2: { value: 2 } } }, t1: { dropdowns: [{ range: 'A1', options: ['x'] }], frozen: undefined } } },
    { drop: ['t1'] },
  ]
  for (const step of steps) {
    change(doc, step)
    expect(told).toEqual(sheetIn(doc))
  }
  stop()
})
test('edits go onto a version from elsewhere: a cell and each part of its look by itself', () => {
  const base = plan({ A1: { value: 1 }, A2: { value: 2, format: { bold: true } }, A3: { value: 3 }, A4: { value: 4 } }, { columns: { A: 50, B: 60 } })
  const ours = plan({ A1: { value: 10 }, A2: { value: 2, format: { bold: true, italic: true } }, A4: { value: 40 } }, { columns: { A: 55, B: 60 } })
  const theirs = plan({ A1: { value: 100 }, A2: { formula: '=A1' }, A3: { value: 3 }, B1: { value: 'new' } }, { columns: { A: 50 }, name: 'Theirs' })
  expect(merge(base, ours, theirs)).toEqual(plan({ A1: { value: 10 }, A2: { formula: '=A1', format: { italic: true } }, A4: { value: 40 }, B1: { value: 'new' } }, { columns: { A: 55 }, name: 'Theirs' }))
})
test('a tab that was deleted on one side stays gone, unless it was changed on the other', () => {
  const tab = (id: string, value = 1) => ({ id, name: id, cells: { A1: { value } } })
  const base = { tabs: [tab('a'), tab('b'), tab('c')] }
  expect(merge(base, { tabs: [tab('b', 2), tab('c')] }, { tabs: [tab('a'), tab('c')] }).tabs.map(({ id }) => id)).toEqual(['c', 'b'])
})
test('a text over the draft changes only what differs', () => {
  const doc = docOf(plan({ A1: { value: 1 }, B1: { value: 2 } }))
  let updates = 0
  doc.on('update', () => updates++)
  asSheet.write(doc, asSheet.read(doc))
  expect(updates).toBe(0)
  const next: Sheet = { tabs: [{ id: 't1', name: 'Plan', cells: { B1: { value: 3 } } }, { id: 't2', name: 'More' }] }
  asSheet.write(doc, serializeSheet(next))
  expect(sheetIn(doc)).toEqual(next)
})
test('what others say of their selection is looked at', () => {
  const user = { name: 'Ana', color: '#a1b2c3' }
  const area = { top: 1, left: 1, bottom: 2, right: 3 }
  const states = new Map<number, Record<string, unknown>>([
    [1, { user, sheet: { tab: 'a', area } }],
    [2, { user, sheet: { tab: 'a', area } }],
    [3, { user, sheet: { tab: 'a', area: { ...area, bottom: 1e9 } } }],
    [4, { user, sheet: { tab: 4, area } }],
    [5, { user }],
    [6, { user, sheet: { tab: 'a', area: { ...area, top: 5 } } }],
  ])
  expect(peersOf(states, new Set([1]))).toEqual([{ id: 2, ...user, tab: 'a', area }])
})
