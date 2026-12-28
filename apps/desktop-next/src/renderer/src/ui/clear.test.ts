import { expect, it } from 'vitest'
import { gapFor, roomFor } from './clear'

it('opens beside its button, and over it in a window with too little room', () => {
  expect(gapFor({ top: 400, below: 380, need: 300 })).toBe(6)
  expect(gapFor({ top: 230, below: 220, need: 300 })).toBe(-82)
  expect(gapFor({ top: 100, below: 100 })).toBe(6)
})

it('is made shorter on the side of its message box, and goes over only with too little room there', () => {
  // As tall as it likes.
  expect(roomFor({ side: 'bottom', top: 100, below: 700 })).toBeUndefined()
  expect(roomFor({ side: 'bottom', top: 600, below: 300 })).toBe(282)
  expect(roomFor({ side: 'top', top: 300, below: 60 })).toBe(282)
  // No use in that little: it is left to go to the other side.
  expect(roomFor({ side: 'bottom', top: 600, below: 150 })).toBeUndefined()
})
