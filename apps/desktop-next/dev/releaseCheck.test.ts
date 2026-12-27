import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { check, namesOf } from '../scripts/release/check.mjs'
import { writeFeed } from '../scripts/release/feed.mjs'
import { madeUpKey, signWith, statement, sum } from '../scripts/release/statement.mjs'

// What the publishing job lets through, with made-up files and a made-up key.

const V = '0.1.0-beta.1'
const key = madeUpKey()
let folder: string
beforeEach(() => (folder = mkdtempSync(join(tmpdir(), 'nexus-check-'))))
afterEach(() => rmSync(folder, { recursive: true, force: true }))
const at = (name: string) => join(folder, name)

async function made(by = key) {
  for (const name of namesOf(V)) {
    writeFileSync(at(name), `the content of ${name}, and some more of it`)
    writeFileSync(at(`${name}.update.sig`), signWith(by.secret, statement(V, name, await sum(at(name), 'sha512', 'base64'))))
  }
  await writeFeed(folder, V)
  for (const name of namesOf(V)) rmSync(at(`${name}.update.sig`))
}
const ask = () => check(folder, V, [key.public])

it('the files that the signing job made pass', async () => {
  await made()
  expect(await ask()).toHaveLength(7)
})
it('nothing of another key passes', async () => {
  await made(madeUpKey())
  await expect(ask()).rejects.toThrow('is not signed with our key')
})
it.each([
  ['a file more', () => writeFileSync(at('latest.json'), 'x'), 'latest.json is too many'],
  ['a file less', () => rmSync(at(`nexus-electron-${V}-macos-arm64.zip`)), 'is missing'],
  ['a file that changed after it was signed', () => writeFileSync(at(`nexus-electron-${V}-win-x64.exe`), 'other'), 'is not what SHA256SUMS says'],
])('%s stops it', async (_name, change, why) => {
  await made()
  change()
  await expect(ask()).rejects.toThrow(why)
})
