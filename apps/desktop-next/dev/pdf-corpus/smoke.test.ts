import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it, vi } from 'vitest'
import { bookOf } from '../fake/pdf'
import { checkPrintedNumbers, proseBeforeCaption } from './checks-doc'
import { brokenAfter, selectionWordTest, sentences } from './checks-text'
import { readManifest } from './ctx'
import { chosen, FEATURES, jsonOf, NOT_IN_THIS_APP, runPdf, table } from './run'
import { appendWord, expectedLabels, expectedOutline, type Line } from './truth'

// The runner runs on a PDF made up here, so that it cannot rot unseen: every feature must answer with a verdict, and none
// may throw. What the features find on real documents is for a corpus run (corpus.test.ts), not for this test.

vi.mock('../../src/renderer/src/features/pdf/file', async () => ({ openPdf: (await import('./ctx')).openNode }))

it('runs all 16 features on a generated book and every one ends in a verdict', async () => {
  const folder = mkdtempSync(join(tmpdir(), 'pdf-corpus-smoke-'))
  try {
    const path = join(folder, 'fixture.pdf')
    writeFileSync(path, Buffer.from(bookOf(30, true), 'base64'))
    const report = await runPdf({ id: 'fixture', path, kind: 'book', layout: '' }, [])
    expect(report.pages).toBe(30)
    expect(report.results.map(({ feature }) => feature)).toEqual(FEATURES.map(([name]) => name))
    for (const { feature, outcome } of report.results) {
      expect(['pass', 'fail', 'skip'], feature).toContain(outcome.verdict)
      expect(outcome.detail, feature).not.toMatch(/^threw:|took longer/)
    }
    const by = Object.fromEntries(report.results.map(({ feature, outcome }) => [feature, outcome]))
    expect(by.open?.verdict, by.open?.detail).toBe('pass')
    for (const feature of NOT_IN_THIS_APP) expect(by[feature]).toMatchObject({ verdict: 'skip', detail: expect.stringContaining('not in this app') })
    expect(JSON.parse(JSON.stringify(jsonOf(report)))).toMatchObject({ pdf: 'fixture', kind: 'book', pages: 30 })
    expect(table([report]).split('\n')[0]).toMatch(/^pdf +open +text/)
    expect(table([report])).toMatch(/all: \d+ pass, \d+ fail, \d+ skip/)
  } finally {
    rmSync(folder, { recursive: true, force: true })
  }
}, 120_000)

it('a PDF that is not one fails open and skips the rest', async () => {
  const folder = mkdtempSync(join(tmpdir(), 'pdf-corpus-smoke-'))
  try {
    const path = join(folder, 'broken.pdf')
    writeFileSync(path, 'this is not a PDF')
    const report = await runPdf({ id: 'broken', path, kind: 'paper', layout: '' }, ['open', 'text'])
    expect(report.results.map(({ feature, outcome }) => [feature, outcome.verdict])).toEqual([['open', 'fail'], ['text', 'skip']])
  } finally {
    rmSync(folder, { recursive: true, force: true })
  }
})

it('works out the labels and the outline that qpdf says', () => {
  const labels = expectedLabels({ pagelabels: [{ index: 0, label: { '/S': '/r' } }, { index: 3, label: { '/S': '/D', '/St': 5, '/P': 'u:A-' } }, { index: 5, label: { '/S': '/A' } }] }, 7)
  expect(labels).toEqual(['i', 'ii', 'iii', 'A-5', 'A-6', 'A', 'B'])
  expect(expectedLabels({}, 3)).toBeUndefined()
  expect(expectedOutline({ outlines: [{ title: 'One', destpageposfrom1: 2, kids: [{ title: 'One.one', destpageposfrom1: 3 }] }, { title: 'Two' }] })).toEqual([{ title: 'One', page: 2 }, { title: 'One.one', page: 3 }, { title: 'Two', page: undefined }])
})

it('finds a broken word and plain prose sentences', () => {
  expect(brokenAfter('net-', 'works')).toEqual({ stem: 'net', tail: 'works' })
  expect(brokenAfter('pre-', 'and')).toBeUndefined()
  expect(brokenAfter('ab-', 'Works')).toBeUndefined()
  const prose = 'A network learns by small steps and each one looks at a few examples of the data. 2 + 2 = 4 is not prose at all, so it must be left out of the sentences that are chosen.'
  expect(sentences(prose)).toEqual(['A network learns by small steps and each one looks at a few examples of the data'])
})

it('reads a manifest and filters it', () => {
  const folder = mkdtempSync(join(tmpdir(), 'pdf-corpus-smoke-'))
  try {
    writeFileSync(join(folder, 'manifest.json'), JSON.stringify([{ id: 'book-a', path: 'a.pdf', kind: 'book', layout: 'two_column' }, { id: 'paper-b', path: 'papers/b.pdf' }]))
    const entries = readManifest(folder)
    expect(entries.map(({ id, kind }) => [id, kind])).toEqual([['book-a', 'book'], ['paper-b', 'paper']])
    process.env.PDF_KIND = 'paper'
    try {
      expect(chosen(entries).map(({ id }) => id)).toEqual(['paper-b'])
    } finally {
      delete process.env.PDF_KIND
    }
  } finally {
    rmSync(folder, { recursive: true, force: true })
  }
})

it('skips matching file numbers and rejects unsupported labels', () => {
  const same: [number, number][] = [[1, 1], [2, 2], [3, 3], [4, 4]]
  expect(checkPrintedNumbers(same, undefined).verdict).toBe('skip')
  expect(checkPrintedNumbers(same, ['1']).verdict).toBe('skip')
  expect(checkPrintedNumbers(same, ['i']).verdict).toBe('fail')
  expect(checkPrintedNumbers([], ['i']).verdict).toBe('fail')
  expect(checkPrintedNumbers([[1, 3], [2, 5], [3, 8], [4, 9]], undefined).verdict).toBe('skip')
})

it('requires steady printed labels and checks any label shown on an outlier', () => {
  const found: [number, number][] = [[2, 1], [3, 2], [4, 3], [5, 8]]
  expect(checkPrintedNumbers(found, undefined).verdict).toBe('fail')
  expect(checkPrintedNumbers(found, ['', '1', '2', '3']).verdict).toBe('pass')
  expect(checkPrintedNumbers(found, ['', '1', '2', '3', '4']).verdict).toBe('fail')
})

it('joins touching ligature fragments and preserves their full height', () => {
  const line: Line = { rect: [0, 0, 40, 10], words: [] }
  appendWord(line, { text: 'difﬁ', rect: [0, 2, 10, 10] })
  appendWord(line, { text: 'cult', rect: [9.9, 0, 20, 8] })
  appendWord(line, { text: 'ﬁ', rect: [20, 0, 25, 10] })
  appendWord(line, { text: 'next', rect: [26, 0, 40, 10] })
  expect(line.words.map((word) => word.text)).toEqual(['difﬁcult', 'ﬁ', 'next'])
  expect(line.words[0]?.rect).toEqual([0, 0, 20, 10])
})

it('accepts attached scripts and footnotes but detects a missing word space', () => {
  const rect = [0, 0, 100, 10] as const
  const words = 'inf n choose 2 max 1≤i of the'.split(' ').map((text) => ({ text, rect }))
  const known = selectionWordTest({ rect, lines: [{ rect, words }] })
  expect(['infn', 'choose2', 'max1', 'ofthe'].map(known)).toEqual([true, true, true, false])
})

it('distinguishes section prose from text beside a figure', () => {
  const line = (x: number, y: number): Line => ({
    rect: [x, y, x + 100, y + 10],
    words: Array.from({ length: 6 }, () => ({ text: 'word', rect: [x, y, x + 10, y + 10] as const })),
  })
  const caption = line(0, 100)
  expect(proseBeforeCaption([line(0, 20), line(50, 40)], 10, caption)).toBe(true)
  expect(proseBeforeCaption([line(0, 12), line(0, 20), line(51, 40), caption], 10, caption)).toBe(false)
})
