import { spawnSync } from 'node:child_process'
import { mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type TestContext } from 'vitest'
import { idOf, Store } from './store'

async function setup({ onTestFinished }: TestContext) {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'outputs-')))
  onTestFinished(() => rm(root, { recursive: true, force: true }))
  const folder = join(root, 'paper')
  return { root, folder, main: join(folder, 'main.tex') }
}

test('restart sees a complete PDF on either side of publication, even with a writing orphan', async context => {
  const { root, folder, main } = await setup(context)
  const cache = join(root, 'independent')
  const store = new Store(cache)
  await store.clean()
  await store.load(folder, main)
  const doc = idOf(folder, main)
  const tree = { folder, inside: folder, main }
  const publish = async (rev: number, current: boolean) => {
    const cwd = await store.begin(doc)
    await writeFile(join(cwd, 'out/main.pdf'), String(rev))
    await store.publish(cwd, tree, main, Date.now(), rev, () => current)
    return cwd
  }
  await publish(1, true)
  const orphan = await publish(2, false)
  expect((await new Store(cache).load(folder, main))?.pdf.rev).toBe(1)
  await publish(3, true)
  await writeFile(join(orphan, 'out/main.pdf'), 'late')
  const reopened = new Store(cache)
  await reopened.clean()
  const restored = await reopened.load(folder, main)
  expect(restored?.started).toBe(0)
  expect(await readFile(restored!.file, 'utf8')).toBe('3')
})

test.skipIf(process.platform === 'win32')('a crash immediately before or after rename leaves one complete revision', async context => {
  const { root, folder, main } = await setup(context)
  const cache = join(root, 'crash')
  const store = new Store(cache)
  await store.clean()
  await store.load(folder, main)
  const doc = idOf(folder, main)
  const tree = { folder, inside: folder, main }
  const cwd = await store.begin(doc)
  await writeFile(join(cwd, 'out/main.pdf'), 'old')
  await store.publish(cwd, tree, main, Date.now(), 1, () => true)
  for (const when of ['before', 'after']) {
    const next = await store.begin(doc)
    await writeFile(join(next, 'out/main.pdf'), 'new')
    const script = `
      const fs = require('node:fs')
      const rename = fs.renameSync
      const [cache, next, tree, main, when] = JSON.parse(process.argv[1])
      fs.renameSync = (from, to) => {
        if (when === 'after') rename(from, to)
        process.kill(process.pid, 'SIGKILL')
      }
      require('node:module').syncBuiltinESMExports()
      const { Store } = require('./src/host/latex/store.ts')
      new Store(cache).publish(next, tree, main, Date.now(), 2, () => true)
    `
    const result = spawnSync(process.execPath, ['--import', 'tsx', '-e', script, JSON.stringify([cache, next, tree, main, when])], { timeout: 10000 })
    expect(result.signal, result.stderr.toString()).toBe('SIGKILL')
    await store.clean()
    const good = await store.load(folder, main)
    expect(await readFile(good!.file, 'utf8')).toBe(when === 'before' ? 'old' : 'new')
  }
})
