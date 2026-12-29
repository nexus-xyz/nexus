import { expect, it } from 'vitest'
import { pageWindow } from './window'

it('keeps the previous page and draws forward from a spread', () => {
  expect(pageWindow([5, 6], true, 100)).toEqual({ keep: new Set([4, 5, 6]), ahead: [7, 8, 9] })
})

it('draws backward from a spread in nearest-first order', () => {
  expect(pageWindow([5, 6], false, 100)).toEqual({ keep: new Set([5, 6, 7]), ahead: [4, 3, 2] })
})

it('uses page numbers regardless of visible area order', () => {
  expect(pageWindow([6, 5], true, 100)).toEqual(pageWindow([5, 6], true, 100))
})

it('stops at both document boundaries', () => {
  expect(pageWindow([1], true, 3)).toEqual({ keep: new Set([1]), ahead: [2, 3] })
  expect(pageWindow([3], false, 3)).toEqual({ keep: new Set([3]), ahead: [2, 1] })
})

it('keeps only the sole page of a document', () => {
  expect(pageWindow([1], true, 1)).toEqual({ keep: new Set([1]), ahead: [] })
})

it('keeps no page behind in one-page mode', () => {
  expect(pageWindow([5], false, 10, 0)).toEqual({ keep: new Set([5]), ahead: [4, 3, 2] })
})

it('requests nothing without visible pages', () => {
  expect(pageWindow([], true, 100)).toEqual({ keep: new Set(), ahead: [] })
})
