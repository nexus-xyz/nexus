import { createElement, Fragment } from 'react'
import { expect, test, vi } from 'vitest'
import { getParts } from './Comes'

const partOf = (load: () => Promise<unknown>) => Object.assign(() => null, { load })

test('what a box will show is got before it opens, wherever it is written in it', () => {
  const [one, two] = [vi.fn(() => Promise.resolve()), vi.fn(() => Promise.reject(new Error('No line.')))]
  getParts(createElement(Fragment, null, 'words', createElement(partOf(one)), createElement('div', null, createElement(partOf(two)))))
  expect(one).toHaveBeenCalledOnce()
  expect(two).toHaveBeenCalledOnce()
})
