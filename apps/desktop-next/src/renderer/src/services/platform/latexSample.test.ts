import { afterEach, expect, test, vi } from 'vitest'
import * as latex from './latexSample'

afterEach(() => {
  vi.unstubAllEnvs()
  vi.unstubAllGlobals()
})

test('a browser without the picture runner cannot compile or return sample locations', async () => {
  vi.stubEnv('VITE_NEXUS_FAKE', '')
  const fetch = vi.fn()
  vi.stubGlobal('fetch', fetch)
  const push = vi.fn()
  const doc = 'paper'
  const path = 'main.tex'
  await expect(latex.open({ place: 'local', path }, push)).resolves.toEqual({ trouble: 'no-compiler' })
  await expect(latex.keep({ views: ['one', 'two'] }, push)).resolves.toEqual(['one', 'two'])
  await expect(latex.close({ view: 'one' }, push)).resolves.toBeUndefined()
  const error = 'No LaTeX compiler is installed.'
  await expect(latex.compile({ doc }, push)).rejects.toThrow(error)
  await expect(latex.cancel({ doc }, push)).rejects.toThrow(error)
  await expect(latex.pdf({ doc, rev: 1 }, push)).rejects.toThrow(error)
  await expect(latex.toPdf({ doc, path, line: 1 }, push)).rejects.toThrow(error)
  await expect(latex.toSource({ doc, page: 1, x: 0, y: 0 }, push)).rejects.toThrow(error)
  expect(fetch).not.toHaveBeenCalled()
  expect(push).not.toHaveBeenCalled()
})
