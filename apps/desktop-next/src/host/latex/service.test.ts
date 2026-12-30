import { randomUUID } from 'node:crypto'
import { writeFileSync } from 'node:fs'
import { mkdir, mkdtemp, readFile, realpath, rm, utimes, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { expect, test, vi, type TestContext } from 'vitest'
import type { LatexState } from '@shared/contract/latex'
import { LatexService } from './service'

const compiler = `
const fs = require('node:fs')
const path = require('node:path')
const text = fs.readFileSync(process.argv.at(-1), 'utf8')
const out = process.argv[process.argv.indexOf('--outdir') + 1]
const stem = path.parse(process.argv.at(-1)).name
if (text === 'saved auxiliaries') {
  const aux = path.join(path.dirname(process.argv.at(-1)), 'main.aux')
  fs.writeFileSync(path.join(out, stem + '.synctex.gz'), require('node:zlib').gzipSync('Input:1:' + aux))
}
if (text === 'changing inputs') {
  const chapter = path.join(path.dirname(process.argv.at(-1)), process.pid + '.tex')
  fs.writeFileSync(path.join(out, stem + '.synctex.gz'), require('node:zlib').gzipSync('Input:1:' + chapter))
}
if (text === 'dynamic') {
  const chapter = path.join(path.dirname(process.argv.at(-1)), 'extra.tex')
  fs.writeFileSync(path.join(out, stem + '.synctex.gz'), require('node:zlib').gzipSync('Input:1:' + chapter))
  if (fs.readFileSync(chapter, 'utf8') === 'first') fs.writeFileSync(chapter, 'edited')
}
setTimeout(() => {
  if (text === 'broken' || fs.existsSync(path.join(path.dirname(process.argv.at(-1)), stem + '.aux'))) {
    console.error('error: bad input')
  }
  fs.writeFileSync(path.join(out, stem + '.pdf'), text)
  fs.writeFileSync(path.join(out, stem + '.aux'), 'old')
}, 90)
`

async function setup({ onTestFinished }: TestContext, timeoutMs?: number) {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'compiler-')))
  const folder = join(root, 'paper')
  const place = randomUUID()
  const path = 'main.tex'
  const main = join(folder, path)
  await mkdir(folder)
  await writeFile(main, 'first')
  const states: LatexState[] = []
  const wrap = vi.fn((command: string[]) => [process.execPath, '-e', compiler, '--', ...command.slice(1)])
  const ready = vi.fn(async () => {})
  const service = new LatexService({
    timeoutMs, root, shipped: root, push: state => states.push(state),
    engine: { sessionFolder: async () => folder, projectFolders: async () => ({}), trusted: async () => true },
    guard: { needs: 'trust', wrap },
    packages: {
      program: () => process.execPath, env: () => ({}), ready,
      folders: { read: [], write: [] }, recipe: async () => ({ args: [], beside: {} }),
    },
  })
  onTestFinished(async () => {
    service.stopNow()
    await rm(root, { recursive: true, force: true, maxRetries: 3 })
  })
  const open = async () => {
    const result = await service.open({ place, path, main: path })
    if (!result.view) throw new Error('Open failed')
    return result
  }
  const finished = async (n: number) => {
    await vi.waitFor(() => expect(states.filter(s => s.phase === 'idle')).toHaveLength(n), { timeout: 8000 })
    return states.at(-1)!
  }
  return { ready, root, folder, main, service, states, wrap, open, finished }
}

test('two views share one run and the last close releases the document', async context => {
  const { service, open, wrap, finished } = await setup(context)
  const [a, b] = await Promise.all([open(), open()])
  expect(a.state.doc).toBe(b.state.doc)
  await service.close(a)
  expect(await service.keep({ views: [a.view, b.view] })).toEqual([a.view])
  expect((await finished(1)).outcome).toBe('ok')
  expect(wrap).toHaveBeenCalledOnce()
  await service.close(b)
  await expect(service.compile(b.state)).rejects.toThrow('not open')
  const reopened = await open()
  expect(reopened.state.phase).toBe('idle')
  expect(reopened.state.pdf?.rev).toBe(1)
})

test('ten rapid requests finish only the newest run', async context => {
  const { open, service, finished, states } = await setup(context)
  const { state } = await open()
  for (let i = 0; i < 10; i++) {
    await wait(15)
    await service.compile(state)
  }
  const end = await finished(1)
  expect(end.run).toBeGreaterThan(1)
  expect(end.pdf?.rev).toBe(1)
  await wait(150)
  expect(states.filter(s => s.phase === 'idle')).toEqual([end])
})

test('an explicit save compiles once, retries stale auxiliaries and keeps the last good PDF on error', async context => {
  const { open, service, main, finished, wrap } = await setup(context)
  const { state } = await open()
  await finished(1)
  // Request the explicit compile in the same turn, before the watcher can see the save.
  writeFileSync(main, 'second')
  await service.compile(state)
  const next = await finished(2)
  expect(next.run).toBe(2)
  expect(next.pdf?.rev).toBe(2)
  expect(wrap).toHaveBeenCalledTimes(3)
  await writeFile(main, 'broken')
  const failed = await finished(3)
  expect(failed.outcome).toBe('failed')
  expect(failed.pdf).toEqual(next.pdf)
  expect(await service.pdf({ ...state, rev: 1 })).toBeNull()
  expect(String(await service.pdf({ ...state, rev: 2 }))).toBe('second')
})

test('cancel prevents publication even after the process has started', async context => {
  const { open, service, wrap, finished } = await setup(context)
  const { state } = await open()
  await vi.waitFor(() => expect(wrap).toHaveBeenCalledOnce())
  await service.cancel(state)
  expect((await finished(1)).outcome).toBe('stopped')
  await wait(200)
  expect(await service.pdf({ ...state, rev: 1 })).toBeNull()
})

test('a third document waits until one of the two jobs releases a slot', async context => {
  const { folder, open, service, states } = await setup(context)
  const a = await open()
  const place = randomUUID()
  const another = async (path: string) => {
    await writeFile(join(folder, path), 'text')
    const result = await service.open({ place, path, main: path })
    if (!result.view) throw new Error('Open failed')
    return result.state
  }
  const b = await another('second.tex')
  const c = await another('third.tex')
  expect(a.state.phase).toBe('compiling')
  expect(b.phase).toBe('compiling')
  expect(c.phase).toBe('waiting')
  await service.cancel(a.state)
  await vi.waitFor(() => expect(states.some(s => s.doc === c.doc && s.outcome === 'ok')).toBe(true), { timeout: 8000 })
})

test('cancel leaves a queued save stopped until the next save', async context => {
  const { folder, main, open, service, states, ready, finished } = await setup(context)
  const { state } = await open()
  await finished(1)
  ready.mockImplementation(() => new Promise<void>(() => {}))
  for (const path of ['second.tex', 'third.tex']) {
    await writeFile(join(folder, path), 'text')
    await service.open({ place: randomUUID(), path, main: path })
  }
  const latest = () => states.findLast(s => s.doc === state.doc)
  await writeFile(main, 'queued save')
  await vi.waitFor(() => expect(latest()?.phase).toBe('waiting'), { timeout: 8000 })
  await service.cancel(state)
  await wait(250)
  expect(latest()).toMatchObject({ phase: 'idle', outcome: 'stopped' })
  await writeFile(main, 'another save')
  await vi.waitFor(() => expect(latest()?.phase).toBe('waiting'), { timeout: 8000 })
})

test.for(['delete', 'backdate'])('rechecks saved input stamps after a %s while closed', async (change, context) => {
  const { folder, main, open, service, finished } = await setup(context)
  const chapter = join(folder, 'one.tex')
  await writeFile(main, '\\input{one}')
  await writeFile(chapter, 'old')
  const first = await open()
  await finished(1)
  await service.close(first)
  if (change === 'delete') await rm(chapter)
  else {
    await writeFile(chapter, 'new')
    await utimes(chapter, 1, 1)
  }
  const reopened = await open()
  expect(reopened.state.phase).toBe('compiling')
  expect(reopened.state.pdf?.rev).toBe(1)
  expect((await finished(2)).pdf?.rev).toBe(2)
})

test('recompiles a save during the first run of a SyncTeX-only input', async context => {
  const { folder, main, open, finished } = await setup(context)
  await writeFile(join(folder, 'extra.tex'), 'first')
  await writeFile(main, 'dynamic')
  await open()
  expect((await finished(1)).run).toBe(2)
})

test('does not retry a private auxiliary file named only by SyncTeX', async context => {
  const { main, open, finished } = await setup(context)
  await writeFile(main, 'saved auxiliaries')
  await open()
  expect((await finished(1)).run).toBe(1)
})

test('a save still recompiles after cancel during the initial stamp check', async context => {
  const { main, open, service, finished } = await setup(context)
  const { state } = await open()
  await service.cancel(state)
  expect((await finished(1)).outcome).toBe('stopped')
  await writeFile(main, 'next')
  expect((await finished(2)).outcome).toBe('ok')
})

test('reports a timeout and releases the slot when package setup stalls', { timeout: 20_000 }, async context => {
  const { ready, open, finished, service, wrap } = await setup(context, 4000)
  ready.mockImplementationOnce(() => new Promise(() => {}))
  const { state } = await open()
  expect(await finished(1)).toMatchObject({ phase: 'idle', outcome: 'failed', trouble: 'too-long' })
  expect(wrap).not.toHaveBeenCalled()
  await service.compile(state)
  expect((await finished(2)).outcome).toBe('ok')
})

test.for(['recover', 'no list', 'wrong pass', 'retry fails'])('handles a BibTeX panic with %s', async (scenario, context) => {
  const { folder, open, finished, wrap } = await setup(context)
  if (scenario !== 'no list') await writeFile(join(folder, 'main.bbl'), 'saved')
  await writeFile(join(folder, 'refs.bib'), 'database')
  const panic = [
    scenario === 'wrong pass' ? 'note: Running TeX ...' : 'note: Running BibTeX on main.aux ...',
    "thread 'main' panicked at crates/engine_bibtex/src/buffer.rs:140:22:",
  ].join('\n')
  wrap.mockImplementationOnce(() => [process.execPath, '-e', `console.error(${JSON.stringify(panic)}); process.exitCode = 101`])
  if (scenario === 'retry fails') wrap.mockImplementationOnce(() => [process.execPath, '-e', 'console.error("error: bad input")'])
  await open()
  const end = await finished(1)
  if (scenario === 'recover') {
    expect(end.outcome).toBe('ok')
    expect(end.problems).toMatchObject([{ severity: 'warning', message: expect.stringContaining('out of date') }])
  } else expect(end).toMatchObject({ outcome: 'failed', trouble: 'crashed' })
  expect(wrap).toHaveBeenCalledTimes(scenario === 'recover' || scenario === 'retry fails' ? 2 : 1)
  expect(await readFile(join(folder, 'refs.bib'), 'utf8')).toBe('database')
})

test('new SyncTeX inputs on each pass cannot extend the deadline', async context => {
  const { main, open, finished } = await setup(context, 1500)
  await writeFile(main, 'changing inputs')
  await open()
  const state = await finished(1)
  expect(state.run).toBeGreaterThan(1)
  expect(state).toMatchObject({ outcome: 'failed', trouble: 'too-long' })
})

test.for(['changed', 'removed', 'added', 'unchanged'])('checks %s auxiliaries before publishing a successful reuse', async (change, context) => {
  const { service, open, wrap, finished } = await setup(context)
  const { state } = await open()
  await finished(1)
  wrap.mockImplementationOnce(command => [process.execPath, '-e', `
    const fs = require('node:fs')
    const path = require('node:path')
    const out = process.argv[process.argv.indexOf('--outdir') + 1]
    const previous = fs.readFileSync(path.join(path.dirname(process.argv.at(-1)), 'main.aux'), 'utf8')
    const change = ${JSON.stringify(change)}
    fs.writeFileSync(path.join(out, 'main.pdf'), 'reused')
    if (change !== 'removed') fs.writeFileSync(path.join(out, 'main.aux'), change === 'changed' ? 'new' : previous)
    if (change === 'added') fs.writeFileSync(path.join(out, 'main.toc'), 'chapter')
  `, '--', ...command.slice(1)])
  await service.compile(state)
  const result = await finished(2)
  expect(result.pdf?.rev).toBe(2)
  expect(String(await service.pdf({ doc: state.doc, rev: 2 }))).toBe(change === 'unchanged' ? 'reused' : 'first')
  expect(wrap).toHaveBeenCalledTimes(change === 'unchanged' ? 2 : 3)
})
