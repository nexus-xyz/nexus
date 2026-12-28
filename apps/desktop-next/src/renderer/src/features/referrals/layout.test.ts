import { expect, it } from 'vitest'
import { figureEdges } from './layout'

it('rules figures between two columns when narrow and between one row when wide', () => {
  expect([0, 1, 2, 3].map(figureEdges)).toEqual([
    { left: false, top: false, wideLeft: false },
    { left: true, top: false, wideLeft: true },
    { left: false, top: true, wideLeft: true },
    { left: true, top: true, wideLeft: true },
  ])
})
