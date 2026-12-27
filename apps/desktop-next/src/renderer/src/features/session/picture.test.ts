import { expect, it } from 'vitest'
import { named } from './picture'

it('calls only a known picture a picture', () => {
  expect(named({ type: 'image/png' }, 0)).toBe('Picture 1')
  expect(named({ type: '' }, 0)).toBe('File 1')
  expect(named({ type: 'application/pdf' }, 1)).toBe('File 2')
  expect(named({ type: '', name: 'notes.txt' }, 0)).toBe('notes.txt')
})
