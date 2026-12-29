import { expect, it } from 'vitest'
import type { Glyph } from './glyphs'
import { pageTyped } from './labels'
import { inferLabels, labelsFrom, type Printed, printedOn, roman, sample, type Sampled } from './labelsInfer'

const A = (value: number): Printed => ({ kind: 'arabic', value })
const R = (value: number, lower = true): Printed => ({ kind: 'roman', value, lower })
const samples = (count: number, numbers: (p: number) => Printed[]): Sampled[] => sample(count).map((p) => [p, numbers(p)])

function at(text: string, top: number): Glyph[] {
  const glyphs: Glyph[] = []
  for (const [i, letter] of [...text].entries()) {
    const x = 72 + i * 6
    if (letter !== ' ') glyphs.push({ text: letter, box: [x, top, x + 6, top + 9], em: 9 })
  }
  return glyphs
}

it('a steady offset of eight labels the pages from where one is printed', () => {
  const pages = samples(621, (p) => p > 8 ? [A(p - 8)] : [])
  pages.splice(-1, 0, [620, [A(612), A(486), A(344)]])
  const labels = labelsFrom(621, pages)!
  expect(labels.slice(0, 8)).toEqual(Array(8).fill(''))
  expect(labels[8]).toBe('1')
  expect(labels[25]).toBe('18')
  expect(labels[299]).toBe('292')
  expect(labels[620]).toBe('613')
})

it('roman front matter then arabic', () => {
  const labels = labelsFrom(40, samples(40, (p) => p >= 2 && p <= 6 ? [R(p)] : p >= 8 ? [A(p - 7)] : []))!
  expect(labels.slice(0, 8)).toEqual(['', 'ii', 'iii', 'iv', 'v', 'vi', '', '1'])
  expect(labels[39]).toBe('33')
})

it('offset zero shows nothing', () => {
  expect(labelsFrom(40, samples(40, (p) => [A(p)]))).toBeUndefined()
})

it('chapter numbers beside page numbers do not win', () => {
  expect(labelsFrom(60, samples(60, (p) => [A(Math.ceil(p / 6)), A(p)]))).toBeUndefined()
})

it('scattered numbers show nothing', () => {
  expect(labelsFrom(100, samples(100, (p) => [A((p * 7) % 97 + 1)]))).toBeUndefined()
})

it('a contradiction inside the range shows nothing', () => {
  expect(labelsFrom(111, samples(111, (p) => p <= 8 ? [] : p === 51 ? [A(31)] : [A(p - 8)]))).toBeUndefined()
})

it('fewer than four agreeing pages show nothing', () => {
  expect(labelsFrom(6, samples(6, (p) => p <= 3 ? [A(p + 695), A(p + 695)] : []))).toBeUndefined()
})

it('contradictions bound a reprint', () => {
  const pages = samples(6, (p) => p === 1 || p === 6 ? [A(99)] : [A(p + 695)])
  expect(labelsFrom(6, pages)).toEqual(['', '697', '698', '699', '700', ''])
})

it('a competing offset with half the votes blocks labels', () => {
  expect(labelsFrom(8, samples(8, (p) => p <= 4 ? [A(p + 1), A(p + 2)] : [A(p + 1)]))).toBeUndefined()
})

it('the first or last word of an edge line is its number', () => {
  const read = (text: string, top: number) => printedOn(at(text, top), 792)
  expect(read('18 Chapter 1 | Introduction', 25)).toEqual([A(18)])
  expect(read('Chapter 1 | Introduction to Biology 5', 25)).toEqual([A(5)])
  expect(read('– 7 –', 760)).toEqual([A(7)])
  expect(read('xiv', 760)).toEqual([R(14)])
  expect(read('(IV) text [0696]', 25)).toEqual([R(4, false), A(696)])
  expect(read('page 12 of the text 34', 400)).toEqual([])
  expect(read('Index', 25)).toEqual([])
  expect(read('IIII text 12345', 25)).toEqual([])
})

it('the sample covers the front and spans the document without repeats', () => {
  const pages = sample(621)
  expect(pages.slice(0, 12)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12])
  expect(pages.at(-1)).toBe(621)
  expect(pages.length).toBeLessThanOrEqual(24)
  expect(pages.every((page, i) => page > (pages[i - 1] ?? 0))).toBe(true)
  expect(sample(5)).toEqual([1, 2, 3, 4, 5])
})

it('a book is read through the pages it prints', async () => {
  const read = async (p: number) => ({
    glyphs: [...at('Body text of the page with words', 100), ...at(p === 1 ? '' : p <= 4 ? roman(p).toLowerCase() : String(p - 4), 760)],
    height: 792
  })
  const labels = (await inferLabels(14, read))!
  expect(labels[0]).toBe('')
  expect(labels[1]).toBe('ii')
  expect(labels[3]).toBe('iv')
  expect(labels[4]).toBe('1')
  expect(labels[13]).toBe('10')
  expect(pageTyped(labels, '3')).toBe(7)
  expect(await inferLabels(14, (p) => p === 7 ? Promise.reject(new Error('Unreadable page')) : read(p))).toEqual(labels)
})
