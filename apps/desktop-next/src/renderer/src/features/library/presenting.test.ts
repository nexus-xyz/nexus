import { expect, it } from 'vitest'
import { elapsed, slideFor, slideUrl } from './presenting'

it('says the time as a speaker reads it', () => {
  expect([-5, 0, 247_900, 3_723_000].map(elapsed)).toEqual(['00:00', '00:00', '04:07', '1:02:03'])
})

it('steps with the keys of a clicker, and stays in the deck', () => {
  const at = (key: string, shift = false) => slideFor(key, shift, 1, 3)
  expect([at('PageDown'), at(' '), at(' ', true), at('ArrowLeft'), at('Home'), at('End'), at('a')]).toEqual([2, 2, 0, 0, 0, 2, undefined])
  expect([slideFor('ArrowRight', false, 2, 3), slideFor('ArrowLeft', false, 0, 3)]).toEqual([2, 0])
})

it('names one slide, whatever place the address had', () => {
  expect(slideUrl('https://pages.example/v/1?sig=a#nx-slide=4', 0)).toBe('https://pages.example/v/1?sig=a#nx-slide=1&nx-bare')
})
