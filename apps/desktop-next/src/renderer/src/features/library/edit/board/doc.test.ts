import { expect, test } from 'vitest'
import * as Y from 'yjs'
import { isShape, keys, parse, type Shape, sourceOf, whole } from './board'
import { asBoard, boardIn, change, peersOf } from './doc'

const rect = (more: Partial<Shape> = {}): Shape => ({ type: 'rect', x: 0, y: 0, w: 10, h: 10, z: 'V', color: 'ink', ...more })
const text = (shapes: Record<string, Shape>, layout?: unknown) => sourceOf({ shapes, layout })
const docOf = (source: string) => {
  const doc = new Y.Doc()
  asBoard.seed(doc, source)
  return doc
}

test('the source is written as Gateway writes it: names in order, a shape on a line, hundredths', () => {
  expect(text({ b: rect({ x: 1.005, y: -0.001 }), a: rect() }, { b: 1, a: 2 })).toBe(
    '{\n  "kind": "board",\n  "layout": {"a":2,"b":1},\n  "shapes": {\n    "a": {"color":"ink","h":10,"type":"rect","w":10,"x":0,"y":0,"z":"V"},\n    "b": {"color":"ink","h":10,"type":"rect","w":10,"x":1,"y":0,"z":"V"}\n  },\n  "version": 1\n}\n',
  )
  expect(asBoard.read(docOf(text({ a: rect() }, { a: 1 })))).toBe(text({ a: rect() }, { a: 1 }))
})
test('what is no board is not opened as an empty one', () => {
  for (const bad of ['{}', '[]', '{"kind":"board","version":2,"shapes":{}}', '{"kind":"board","version":1,"shapes":{"a":1}}', 'x']) expect(() => parse(bad)).toThrow()
})
test('two people change one shape and one of them deletes what the other ties a connector to', () => {
  const [a, b] = [docOf(text({ a: rect(), b: rect() })), new Y.Doc()]
  Y.applyUpdate(b, Y.encodeStateAsUpdate(a))
  change(a, { patch: { a: { x: 50 } }, add: { c: { type: 'connector', color: 'ink', z: 'W', from: { shape: 'a' }, to: { shape: 'b' } } } })
  change(b, { patch: { a: { color: 'red' } }, drop: ['b'] })
  Y.applyUpdate(a, Y.encodeStateAsUpdate(b))
  Y.applyUpdate(b, Y.encodeStateAsUpdate(a))
  expect(asBoard.read(a)).toBe(asBoard.read(b))
  expect(parse(asBoard.read(a)).shapes).toEqual({ a: rect({ x: 50, color: 'red' }) })
})
test('edits go onto a version from elsewhere, field by field', () => {
  const base = text({ a: rect(), b: rect(), c: rect(), d: rect() })
  const ours = text({ a: rect({ x: 5 }), b: rect(), d: rect({ x: 9 }), e: rect() })
  const theirs = text({ a: rect({ x: 7, y: 7 }), c: rect(), f: rect() }, { plan: 1 })
  // c went here, b there. d went there, and was moved here since.
  expect(parse(asBoard.merge(base, ours, theirs))).toEqual({ shapes: { a: rect({ x: 5, y: 7 }), d: rect({ x: 9 }), e: rect(), f: rect() }, layout: { plan: 1 } })
})
test('a text that is written over the draft changes only what differs', () => {
  const doc = docOf(text({ a: rect({ text: 'Hi', fill: 'solid' }), b: rect() }))
  let updates = 0
  doc.on('update', () => updates++)
  asBoard.write(doc, text({ a: rect({ text: 'Hi', fill: 'solid' }), b: rect() }))
  expect(updates).toBe(0)
  asBoard.write(doc, text({ a: rect({ text: 'Hi' }), c: rect() }))
  expect(boardIn(doc).shapes).toEqual({ a: rect({ text: 'Hi' }), c: rect() })
})
test('a frame that is gone holds nothing', () => {
  expect(whole({ shapes: { a: rect({ parent: 'gone' }), b: rect({ parent: 'a' }) } }).shapes).toEqual({ a: rect(), b: rect() })
})
test('shapes that Gateway would refuse are known', () => {
  const bad: unknown[] = [null, {}, rect({ z: '' }), rect({ z: 'é' }), rect({ w: -1 }), rect({ x: NaN }), { ...rect(), color: 'teal' }, { ...rect(), type: 'connector' }, { ...rect(), type: 'stroke', points: [1] }, rect({ text: 'x'.repeat(4001) })]
  expect(bad.filter(isShape)).toEqual([])
  expect(isShape(rect({ rotation: 30, text: '😀'.repeat(4000) }))).toBe(true)
})
test('there is always a place over and under all others', () => {
  const shapes: Record<string, Shape> = { a: rect({ z: 'zzzz' }), b: rect({ z: '0001' }) }
  for (let n = 0; n < 200; n++) {
    const [front] = keys(shapes, 1)
    const [back] = keys(shapes, 1, 'back')
    expect(Object.values(shapes).every(({ z }) => z < front! && z > back!)).toBe(true)
    shapes[`f${n}`] = rect({ z: front })
    shapes[`b${n}`] = rect({ z: back })
  }
})
test('what others say of themselves is looked at', () => {
  const states = new Map<number, Record<string, unknown>>([
    [1, { user: { name: 'Me', color: '#ffffff' } }],
    [2, { user: { name: 'Ana', color: '#A1b2c3' }, cursor: { x: 1, y: 2 }, selection: ['a', 3] }],
    [3, { user: { name: 'Bad', color: 'url(x)' } }],
    [4, { user: { color: '#000000' }, cursor: { x: 'left', y: 2 }, selection: 'all' }],
  ])
  expect(peersOf(states, new Set([1]))).toEqual([
    { id: 2, name: 'Ana', color: '#A1b2c3', at: { x: 1, y: 2 }, selected: ['a'] },
    { id: 4, name: 'Someone', color: '#000000', selected: [] },
  ])
})
