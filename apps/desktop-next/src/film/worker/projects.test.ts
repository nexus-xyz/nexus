import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { findEntry } from './entry'
import { findProjects } from './projects'

let folder: string
beforeEach(() => { folder = mkdtempSync(join(tmpdir(), 'film project ')) })
afterEach(() => rmSync(folder, { recursive: true, force: true }))

function file(path: string, content: string) {
  mkdirSync(dirname(join(folder, path)), { recursive: true })
  writeFileSync(join(folder, path), content)
}

it('finds only real project folders through level six without loading source or config', async () => {
  for (const path of ['first', 'one/two/three/four', 'one/two/three/four/five/six', 'one/two/three/four/five/six/seven', 'dist/demo', 'vendor/node_modules/a', '.hidden']) {
    file(path + '/package.json', '{"devDependencies":{"remotion":"4"}}')
  }
  file('first/remotion.config.js', 'throw Error("Do not evaluate me")')
  file('bad/package.json', '{broken')
  file('else/package.json', '{"description":"remotion"}')
  file('large/package.json', '{"dependencies":{"remotion":"4"}}' + ' '.repeat(600000))
  symlinkSync(join(folder, 'first'), join(folder, 'alias'), 'junction')
  const found = await findProjects(folder)
  expect(found.map(({ name, path }) => ({ name, path }))).toEqual([
    { name: 'first', path: 'first' }, { name: 'four', path: 'one/two/three/four' }, { name: 'six', path: 'one/two/three/four/five/six' },
  ])
  expect(found.every(({ made }) => Math.abs(Date.now() - made!) < 60_000)).toBe(true)
})

it('honors a literal config over the index and uses registration as a last resort', () => {
  file('demo/main.tsx', 'registerRoot(Root)')
  expect(findEntry(folder).entry).toBe('demo/main.tsx')
  file('src/index.ts', '')
  expect(findEntry(folder).entry).toBe('src/index.ts')
  file('remotion.config.mjs', "throw Error('do not run')\nConfig.setEntryPoint('./demo/main.tsx')\nConfig.setPublicDir('media')")
  expect(findEntry(folder)).toMatchObject({ entry: 'demo/main.tsx', assets: 'media' })
})

it.each(['Config.overrideWebpackConfig(fn)', 'Config.setPublicDir("../outside")', 'Config.setEntryPoint(guess())'])('refuses %s', (source) => {
  file('remotion.config.ts', source)
  expect(() => findEntry(folder)).toThrow()
})
