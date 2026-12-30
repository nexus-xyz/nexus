import { execFile, spawn } from 'node:child_process'
import { mkdtemp, readdir, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, vi } from 'vitest'
import type { HostContext } from '../context'
import { installedLatex } from '../latex/installed'
import { latexHandlers as call } from './latex'

vi.mock('node:child_process', () => ({ execFile: vi.fn(), spawn: vi.fn() }))

test.for(['unset', 'missing'])('all eight methods leave the data directory untouched with the compiler path %s', async (pathState, { onTestFinished }) => {
  const data = await mkdtemp(join(tmpdir(), 'without-compiler-'))
  onTestFinished(() => rm(data, { recursive: true, force: true }))
  const fetch = vi.fn()
  vi.stubGlobal('fetch', fetch)
  onTestFinished(() => { vi.unstubAllGlobals() })
  const start = vi.fn(async () => { throw new Error('Started the LaTeX service') })
  vi.stubEnv('NEXUS_ELECTRON_LATEX', pathState === 'unset' ? undefined : join(data, 'missing'))
  onTestFinished(() => { vi.unstubAllEnvs() })
  const latex = installedLatex(join(data, 'latex'), start)
  const context = { latex } as HostContext
  const doc = 'paper'
  const path = 'main.tex'
  await expect(call['latex.open']({ place: 'local', path }, context)).resolves.toEqual({ trouble: 'no-compiler' })
  await expect(call['latex.keep']({ views: ['one', 'two'] }, context)).resolves.toEqual(['one', 'two'])
  await expect(call['latex.close']({ view: 'one' }, context)).resolves.toBeUndefined()
  const error = 'No LaTeX compiler is installed.'
  await expect(call['latex.compile']({ doc }, context)).rejects.toThrow(error)
  await expect(call['latex.cancel']({ doc }, context)).rejects.toThrow(error)
  await expect(call['latex.pdf']({ doc, rev: 1 }, context)).rejects.toThrow(error)
  await expect(call['latex.toPdf']({ doc, path, line: 1 }, context)).rejects.toThrow(error)
  await expect(call['latex.toSource']({ doc, page: 1, x: 0, y: 0 }, context)).rejects.toThrow(error)
  expect(start).not.toHaveBeenCalled()
  expect(spawn).not.toHaveBeenCalled()
  expect(execFile).not.toHaveBeenCalled()
  expect(fetch).not.toHaveBeenCalled()
  expect(await readdir(data)).toEqual([])
})
