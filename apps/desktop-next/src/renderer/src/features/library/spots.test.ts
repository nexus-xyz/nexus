import { expect, test } from 'vitest'
import { fromFrame, pinOf, pinsFor } from './spots'

const say = (more: object) => fromFrame({ nexusDesign: 1, ...more })
const pin = { board: 'Welcome', x: 12, y: 40 }

test('a marked passage comes with the words around it and its place', () => {
  expect(say({ type: 'select', quote: 'by team', prefix: 'Spend ', suffix: ' this month', rect: { x: 1, y: 2, w: 3, h: 4 } })).toEqual({
    type: 'passage',
    anchor: { quote: 'by team', prefix: 'Spend ', suffix: ' this month' },
    box: { x: 1, y: 2, w: 3, h: 4 },
  })
})

test('no passage, one that is too long or a blank one is none', () => {
  for (const quote of [undefined, '', '  ', 7, 'a'.repeat(2001)]) expect(say({ type: 'select', quote })).toEqual({ type: 'passage' })
})

test('too many words around it are cut, and a broken place drops only the place', () => {
  const said = say({ type: 'select', quote: 'x', prefix: `${'a'.repeat(90)}Z`, suffix: `Y${'b'.repeat(90)}`, rect: { x: Infinity, y: 0, w: 0, h: 0 } })
  if (said?.type !== 'passage') throw new Error('no passage')
  expect(said.anchor?.prefix).toHaveLength(64)
  expect(said.anchor?.prefix?.endsWith('Z')).toBe(true)
  expect(said.anchor?.suffix?.startsWith('Y')).toBe(true)
  expect(said.box).toBeUndefined()
})

test('a pin with one field that Gateway would refuse is refused whole', () => {
  expect(pinOf(pin)).toEqual(pin)
  expect(pinOf({ ...pin, at: 0, tag: 'nx-card', layer: 'Title', path: '0.2.1', px: 0, py: 1 })).toBeTruthy()
  const bad = [{ board: ' ' }, { board: 'a'.repeat(201) }, { x: -1 }, { y: 100_001 }, { x: NaN }, { at: 1.5 }, { at: 2 ** 31 }, { tag: 'DIV' }, { layer: '' }, { path: '0..1' }, { px: 0.5 }, { px: 0.5, py: 2 }, { note: 'x' }]
  for (const more of bad) expect(pinOf({ ...pin, ...more })).toBeUndefined()
})

test('anything else a page says is nothing', () => {
  for (const data of [null, 'pin', [], {}, { type: 'pin', pin }, { nexusDesign: 2, type: 'ready' }]) expect(fromFrame(data)).toBeUndefined()
  for (const more of [{ type: 'send', body: 'hi' }, { type: 'pin', pin: { x: 1 } }, { type: 'pin-open', id: '../x' }, { type: 'pin-open' }]) expect(say(more)).toBeUndefined()
  expect(say({ type: 'pin-open', id: 'pcm_1' })).toEqual({ type: 'pin-open', thread: 'pcm_1' })
})

test('pins are numbered by age, say whether they are of this version, and carry no words', () => {
  const threads = [{ id: 'a', pin, version: 1, body: 'secret' }, { id: 'b', pin, version: 2 }]
  const said = pinsFor(threads, 2, 'b')
  expect(said.pins.map(({ id, n, exact }) => [id, n, exact])).toEqual([['a', 1, false], ['b', 2, true]])
  expect(said.active).toBe('b')
  expect(JSON.stringify(said)).not.toContain('secret')
})

test('a canvas names its boards or slides, and asks only for what the app knows', () => {
  expect(say({ type: 'ready', artboards: ['Home', 'Pricing'] })).toEqual({ type: 'ready', units: { kind: 'boards', names: ['Home', 'Pricing'] } })
  expect(say({ type: 'ready', slides: ['Title', 7] })).toEqual({ type: 'ready', units: { kind: 'slides', names: [] } })
  expect(say({ type: 'ready' })).toEqual({ type: 'ready' })
  for (const type of ['fullscreen', 'present', 'escape']) expect(say({ type })).toEqual({ type })
  expect(say({ type: 'board', ask: 'variants', board: 'web:home.v2_b-1' })).toEqual({ type: 'board', ask: 'variants', board: 'web:home.v2_b-1' })
  for (const more of [{ ask: 'delete', board: 'a' }, { ask: 'keep', board: '' }, { ask: 'keep', board: 'a b' }, { ask: 'keep' }]) expect(say({ type: 'board', ...more })).toBeUndefined()
})
