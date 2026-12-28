import { expect, it } from 'vitest'
import { place } from './Tooltip'

const view = { width: 1000, height: 600 }
const box = (left: number, top: number) => ({ left, top, right: left + 20, bottom: top + 20 })

it('puts a label under its button, in the middle', () => {
  expect(place(box(500, 100), { width: 60, height: 24 }, 'bottom', view)).toEqual({ side: 'bottom', left: 480, top: 126 })
})

it('goes across when there is no room, and stays in the window', () => {
  expect(place(box(980, 575), { width: 60, height: 24 }, 'bottom', view)).toEqual({ side: 'top', left: 932, top: 545 })
  expect(place(box(0, 100), { width: 60, height: 24 }, 'left', view)).toMatchObject({ side: 'right', left: 26 })
})
