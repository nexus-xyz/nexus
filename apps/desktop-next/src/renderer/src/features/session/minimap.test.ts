import { expect, test } from 'vitest'
import { marksOf } from './minimap'

test('pairs each message with the first line of its answer', () => {
  expect(
    marksOf([
      { kind: 'user', key: 'a', text: 'Fix it\nplease', images: [] },
      { kind: 'text', key: 'b', text: 'Done.' },
      { kind: 'user', key: 'c', text: '', images: [{ type: 'image/png' }] },
      { kind: 'user', key: 'd', text: 'from a child', images: [], from: 'Other' },
    ]),
  ).toEqual([
    { key: 'a', you: 'Fix it', answer: 'Done.' },
    { key: 'c', you: 'Attachment', answer: 'No text' },
  ])
})
