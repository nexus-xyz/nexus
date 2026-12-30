import { expect, it } from 'vitest'
import { fromCanvas } from './canvasSays'

const say = (message: object) => fromCanvas({ nexusDesign: 1, ...message })

it('hears a step on the canvas, without the values it cannot have', () => {
  expect(say({ type: 'change', seq: 3, parts: [{ at: 12, tag: 'h1', text: 'Hi', shape: { translate: '8px 4.5px', width: '10em', color: 'red' } }], tweaks: { '--gap': '8px', gap: '1px', '--n': 4 } })).toEqual({
    type: 'change',
    seq: 3,
    parts: [{ at: 12, tag: 'h1', text: 'Hi', shape: { translate: '8px 4.5px' } }],
    tweaks: { '--gap': '8px' },
  })
})

it('hears the edits of a deck, and drops those that are not whole', () => {
  expect(
    say({
      type: 'edits',
      edits: [{ at: 1, tag: 'p', text: { from: 'a', to: 'b' } }, { at: 2, tag: 'p', style: { width: '' } }, { kind: 'moveSlide', at: 3, before: null }, { kind: 'moveSlide', at: 3, before: 'x' }, { at: -1, tag: 'p' }, { at: 4, tag: 'P' }, { at: 5, tag: 'p', text: { from: 'a' } }, null],
    }),
  ).toEqual({ type: 'edits', parts: [{ at: 1, tag: 'p', text: { from: 'a', to: 'b' } }, { at: 2, tag: 'p', shape: { width: '' } }], moves: [{ slide: 3, before: null }] })
  expect(say({ type: 'tweaks', values: { '--a': '1px' } })).toEqual({ type: 'tweaks', tweaks: { '--a': '1px' } })
})

it('does not hear anything else', () => {
  const part = { at: 1, tag: 'p' }
  for (const message of [
    { type: 'change', seq: -1, parts: [], tweaks: {} },
    { type: 'change', seq: 1, parts: [{ at: 1 }], tweaks: {} },
    { type: 'change', seq: 1, parts: Array.from({ length: 201 }, () => part), tweaks: {} },
    { type: 'change', seq: 1, parts: [{ ...part, text: 'x'.repeat(10_001) }], tweaks: {} },
    { type: 'change', seq: 1, parts: [], tweaks: Object.fromEntries(Array.from({ length: 41 }, (_, n) => [`--t${n}`, '1'])) },
    { type: 'edits', edits: 'all' },
    { type: 'tweaks' },
    { type: 'ready' },
  ])
    expect(say(message), message.type).toBeUndefined()
  expect(fromCanvas({ type: 'tweaks', values: {} })).toBeUndefined()
  expect(fromCanvas(null)).toBeUndefined()
})
