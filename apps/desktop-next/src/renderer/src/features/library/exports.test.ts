import { expect, test } from 'vitest'
import { choicesOf, fileName, savedWords, sourceEnd } from './exports'

const labels = (...of: Parameters<typeof choicesOf>) => choicesOf(...of).map(({ label }) => label)
test('a doc is its source, a sheet is made into files elsewhere, and a whiteboard is shapes', () => {
  expect(labels('md', undefined)).toEqual([])
  expect(labels('sheet', undefined)).toEqual([])
  expect(labels('board', undefined)).toEqual(['SVG', 'Web page (HTML)'])
})
test('a design with several boards asks which one a picture is of', () => {
  const several = choicesOf('html', { kind: 'boards', names: ['Home', 'Pricing'] })
  expect(several.filter(({ each }) => each).map(({ format }) => format)).toEqual(['png', 'png', 'svg'])
  expect(several.find(({ format }) => format === 'pdf')?.detail).toBe('2 pages, one for each board')
  expect(choicesOf('html', { kind: 'boards', names: ['Home'] }).some(({ each }) => each)).toBe(false)
  expect(choicesOf('html', { kind: 'slides', names: ['A', 'B'] })[0]!.detail).toBe('Choose a slide')
})
test('file names are plain, and what is not in a file is said', () => {
  expect(fileName('Plan: Q1/Q2', 'pdf')).toBe('Plan Q1 Q2.pdf')
  expect(fileName('???', 'html')).toBe('artifact.html')
  expect(['md', 'sheet', 'html', 'board'].map(sourceEnd)).toEqual(['md', 'json', 'html', 'html'])
  expect(savedWords('a.pdf', [], undefined)).toBe('Saved a.pdf.')
  expect(savedWords('a.pdf', ['Home', 'Menu'], { kind: 'boards', names: [] })).toBe('Saved a.pdf without these boards: Home, Menu.')
})
