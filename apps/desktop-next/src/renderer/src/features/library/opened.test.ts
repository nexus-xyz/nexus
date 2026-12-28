import { beforeEach, expect, test } from 'vitest'
import { dropOpened, noteCanvas, noteOpened, useOpened } from './opened'

beforeEach(() => useOpened.setState({}, true))

test('keeps the last hundred, and forgets one that was deleted', () => {
  for (let n = 0; n < 130; n++) noteOpened(`pag_${n}`, n + 1)
  expect(Object.keys(useOpened.getState())).toHaveLength(100)
  expect(useOpened.getState().pag_30).toEqual({ at: 31 })
  expect(useOpened.getState().pag_29).toBeUndefined()
  dropOpened('pag_30')
  expect(useOpened.getState().pag_30).toBeUndefined()
})

test('learns what a page is, and still knows it the next time', () => {
  noteCanvas('pag_1', { kind: 'slides', names: [] })
  expect(useOpened.getState()).toEqual({})
  noteOpened('pag_1', 1)
  noteCanvas('pag_1', { kind: 'slides', names: [] })
  noteOpened('pag_1', 2)
  expect(useOpened.getState().pag_1).toEqual({ at: 2, canvas: 'slides' })
})
