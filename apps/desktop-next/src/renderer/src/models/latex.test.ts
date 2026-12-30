import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { LatexOpened, LatexState } from '@shared/contract'
import { resetScope } from './scope'
import { chooseMain, closePreview, compile, followFile, isLatex, latexState, leaveFiles, markFix, previewOf, showProblems, showSource } from './latex'

const rpc = vi.hoisted(() => vi.fn())
let connect: () => void
let push: (state: LatexState) => void
const off = vi.fn()
vi.mock('@/services/platform', () => ({
  call: rpc,
  on: (_: string, listener: typeof push) => {
    push = listener
    return off
  },
  platform: () => ({ onConnected: (listener: typeof connect) => {
    connect = listener
    listener()
    return off
  } }),
}))

const state: LatexState = { doc: 'paper', main: 'main.tex', phase: 'compiling', run: 3, problems: [], pdf: { rev: 2, made: 10, size: 40 } }
const idle: LatexState = { ...state, phase: 'idle', outcome: 'ok' }
beforeEach(() => {
  vi.stubGlobal('window', new EventTarget())
  vi.useFakeTimers()
  rpc.mockReset().mockResolvedValue(undefined)
  off.mockClear()
})
afterEach(() => {
  closePreview('s')
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

test('opening source or refusing a save never asks the host', async () => {
  expect(['a.TeX', 'book.ltx', 'a.cls', 'b.tex.bak'].map(isLatex)).toEqual([true, true, false, false])
  followFile('s', 'main.tex')
  await compile('s', 'main.tex', async () => false)
  expect(previewOf('s').open).toBe(false)
  expect(rpc).not.toHaveBeenCalled()
})

test('save before opening, avoid a duplicate start and keep the last good PDF', async () => {
  rpc.mockResolvedValueOnce({ view: 'v', state })
  await compile('s', 'main.tex', async () => {
    expect(rpc).not.toHaveBeenCalled()
    return true
  })
  expect(rpc).toHaveBeenCalledTimes(1)
  push({ ...idle, outcome: 'failed' })
  push({ ...state, run: 2 })
  expect(latexState('s')).toMatchObject({ outcome: 'failed', pdf: state.pdf })
  await compile('s', 'main.tex')
  expect(rpc).toHaveBeenLastCalledWith('latex.compile', { doc: 'paper' })
})

test('a main file choice survives opening a chapter, and the new lease comes first', async () => {
  rpc.mockResolvedValueOnce({ trouble: 'choose-main', mains: ['a.tex', 'b.tex'] }).mockResolvedValueOnce({ view: 'v', state })
  await compile('s', 'one.tex')
  await chooseMain('s', 'one.tex', 'a.tex')
  expect(previewOf('s').mains).toHaveLength(2)
  followFile('s', 'refs.bib')
  followFile('s', 'paper.cls')
  expect(rpc).toHaveBeenCalledTimes(2)
  rpc.mockResolvedValueOnce({ view: 'w', state })
  followFile('s', 'two.tex')
  await vi.advanceTimersByTimeAsync(0)
  expect(rpc.mock.calls.slice(2).map(([name]) => name)).toEqual(['latex.open', 'latex.close'])
  expect(previewOf('s').view).toBe('w')
  for (const path of ['photo.png', 'notes.md', 'paper.pdf', 'refs.bib', 'paper.sty']) {
    showSource('s', false)
    followFile('s', path)
    expect(previewOf('s').source).toBe(true)
    expect(previewOf('s').view).toBe('w')
  }
  rpc.mockResolvedValueOnce({ view: 'other', state: { ...idle, doc: 'second' } })
  followFile('s', 'other.tex')
  await vi.advanceTimersByTimeAsync(0)
  expect(latexState('s')?.doc).toBe('second')
})

test('close releases a late open and stops renewal', async () => {
  const answer = Promise.withResolvers<LatexOpened>()
  rpc.mockReturnValueOnce(answer.promise)
  const opened = compile('s', 'a.tex')
  closePreview('s')
  answer.resolve({ view: 'late', state })
  await opened
  await vi.advanceTimersByTimeAsync(60_000)
  expect(rpc).toHaveBeenLastCalledWith('latex.close', { view: 'late' })
  expect(off).toHaveBeenCalledTimes(2)
  expect(previewOf('s').open).toBe(false)
})

test('a restart keeps the PDF, accepts a reset run number and repeats a lost compile once', async () => {
  rpc.mockResolvedValueOnce({ view: 'first', state })
  await compile('s', 'main.tex')
  rpc.mockResolvedValueOnce({ view: 'second', state: { ...idle, run: 0 } })
  connect()
  expect(latexState('s')?.pdf).toEqual(state.pdf)
  await vi.advanceTimersByTimeAsync(0)
  expect(rpc.mock.calls.map(([name]) => name)).toEqual(['latex.open', 'latex.open', 'latex.compile'])
  push({ ...state, run: 1 })
  expect(latexState('s')?.run).toBe(1)
  rpc.mockResolvedValueOnce(['second']).mockResolvedValueOnce({ view: 'third', state })
  await vi.advanceTimersByTimeAsync(60_000)
  expect(previewOf('s').view).toBe('third')
  resetScope()
  expect(rpc).toHaveBeenLastCalledWith('latex.close', { view: 'third' })
  expect(previewOf('s').open).toBe(false)
})

const failed: LatexState = { ...idle, outcome: 'failed', problems: [{ severity: 'error', message: 'Unknown command' }] }

test('a failed compile leaves the last good PDF unobstructed', async () => {
  rpc.mockResolvedValueOnce({ view: 'v', state: idle })
  await compile('s', 'main.tex')
  push(failed)
  expect(previewOf('s')).toMatchObject({ listOpen: false, state: { pdf: idle.pdf } })
})

test('a first failure shows the problems until there is a PDF', async () => {
  rpc.mockResolvedValueOnce({ view: 'v', state: { ...failed, pdf: undefined } })
  await compile('s', 'main.tex')
  expect(previewOf('s').listOpen).toBe(true)
  push({ ...idle, run: 4 })
  push({ ...failed, run: 5 })
  expect(previewOf('s').listOpen).toBe(false)
})

test('keeps a list opened by the reader through success, but resets it for a new document', async () => {
  rpc.mockResolvedValueOnce({ view: 'v', state: failed })
  await compile('s', 'main.tex')
  showProblems('s', true)
  push({ ...idle, run: 4 })
  push({ ...failed, run: 5, problems: [{ severity: 'error', message: 'Another error' }] })
  expect(previewOf('s')).toMatchObject({ listOpen: true, state: { problems: [{ message: 'Another error' }] } })
  rpc.mockResolvedValueOnce({ view: 'second', state: { ...failed, doc: 'other' } })
  followFile('s', 'other.tex')
  await vi.advanceTimersByTimeAsync(0)
  expect(previewOf('s')).toMatchObject({ listOpen: false, state: { doc: 'other' } })
})

test('keeps dismissed errors closed after a repair, but clears the sent request', async () => {
  rpc.mockResolvedValueOnce({ view: 'v', state: failed })
  await compile('s', 'main.tex')
  showProblems('s', true)
  showProblems('s', false)
  markFix('s', failed, 'request')
  push({ ...state, run: 4 })
  push({ ...failed, run: 4 })
  expect(previewOf('s')).toMatchObject({ listOpen: false, sent: 'request' })
  push({ ...idle, run: 5 })
  expect(previewOf('s').sent).toBeUndefined()
  push({ ...failed, run: 6 })
  expect(previewOf('s').listOpen).toBe(false)
  markFix('s', failed, 'late')
  expect(previewOf('s').sent).toBeUndefined()
})

test('leaving Files keeps a run alive and restores the preview after the idle watch ends', async () => {
  rpc.mockResolvedValueOnce({ view: 'v', state })
  await compile('s', 'main.tex')
  leaveFiles('s')
  rpc.mockResolvedValueOnce([])
  await vi.advanceTimersByTimeAsync(60_000)
  expect(rpc).toHaveBeenLastCalledWith('latex.keep', { views: ['v'] })
  followFile('s', 'figure.png')
  expect(rpc).toHaveBeenCalledTimes(2)
  leaveFiles('s')
  push(idle)
  await vi.advanceTimersByTimeAsync(4999)
  expect(previewOf('s').view).toBe('v')
  await vi.advanceTimersByTimeAsync(1)
  expect(vi.getTimerCount()).toBe(0)
  expect(rpc).toHaveBeenLastCalledWith('latex.close', { view: 'v' })
  expect(previewOf('s')).toMatchObject({ open: true, state: idle })
  rpc.mockResolvedValueOnce({ view: 'back', state: idle })
  followFile('s', 'figure.png')
  await vi.advanceTimersByTimeAsync(0)
  expect(rpc).toHaveBeenLastCalledWith('latex.open', { place: 's', path: 'main.tex' })
  expect(previewOf('s').view).toBe('back')
})

test('returning cancels release and a long hidden run releases on completion', async () => {
  rpc.mockResolvedValueOnce({ view: 'v', state })
  await compile('s', 'main.tex')
  push(idle)
  leaveFiles('s')
  await vi.advanceTimersByTimeAsync(4000)
  followFile('s', 'main.tex')
  await vi.advanceTimersByTimeAsync(2000)
  expect(previewOf('s').view).toBe('v')
  leaveFiles('s')
  push(state)
  await vi.advanceTimersByTimeAsync(6000)
  expect(previewOf('s').view).toBe('v')
  push(idle)
  expect(rpc).toHaveBeenLastCalledWith('latex.close', { view: 'v' })
  expect(vi.getTimerCount()).toBe(0)
})

test('returning to a figure at the deadline keeps the view before a delayed timer runs', async () => {
  rpc.mockResolvedValueOnce({ view: 'v', state })
  await compile('s', 'main.tex')
  push(idle)
  leaveFiles('s')
  vi.setSystemTime(Date.now() + 5000)
  followFile('s', 'figure.png')
  await vi.advanceTimersByTimeAsync(5000)
  expect(previewOf('s')).toMatchObject({ view: 'v', source: true })
  expect(rpc).toHaveBeenCalledTimes(1)
})

test('an unavailable host can reconnect without a renewal timer', async () => {
  rpc.mockRejectedValueOnce(new Error('disconnected'))
  await compile('s', 'main.tex')
  expect(vi.getTimerCount()).toBe(0)
  rpc.mockResolvedValueOnce({ view: 'v', state })
  connect()
  await vi.advanceTimersByTimeAsync(0)
  expect(previewOf('s').view).toBe('v')
  expect(vi.getTimerCount()).toBe(1)
})

test('a rejected open clears the PDF and lease from the previous file', async () => {
  rpc.mockResolvedValueOnce({ view: 'old', state: idle })
  await compile('s', 'main.tex')
  rpc.mockRejectedValueOnce(new Error('Open failed'))
  followFile('s', 'other.tex')
  await vi.advanceTimersByTimeAsync(0)
  expect(previewOf('s')).toMatchObject({ path: 'other.tex', trouble: 'crashed', state: undefined, view: undefined })
  expect(rpc).toHaveBeenCalledWith('latex.close', { view: 'old' })
})

test('a rejected retry for a pending file clears the previous PDF', async () => {
  rpc.mockResolvedValueOnce({ view: 'old', state: idle })
  await compile('s', 'main.tex')
  const pending = Promise.withResolvers<LatexOpened>()
  rpc.mockReturnValueOnce(pending.promise)
  followFile('s', 'other.tex')
  expect(previewOf('s').state?.pdf).toEqual(idle.pdf)
  rpc.mockRejectedValueOnce(new Error('Open failed'))
  await compile('s', 'other.tex')
  expect(previewOf('s')).toMatchObject({ path: 'other.tex', trouble: 'crashed', state: undefined, view: undefined })
  pending.resolve({ view: 'late', state: { ...idle, doc: 'other' } })
  await vi.advanceTimersByTimeAsync(0)
  expect(rpc).toHaveBeenLastCalledWith('latex.close', { view: 'late' })
})

test('a late push from the previous file does not hide the new file’s error', async () => {
  rpc.mockResolvedValueOnce({ view: 'old', state: idle })
  await compile('s', 'main.tex')
  rpc.mockRejectedValueOnce(new Error('Open failed'))
  followFile('s', 'other.tex')
  await vi.advanceTimersByTimeAsync(0)
  push({ ...state, run: 9 })
  expect(previewOf('s')).toMatchObject({ path: 'other.tex', trouble: 'crashed', state: undefined })
})
