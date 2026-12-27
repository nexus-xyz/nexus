import { mkdtempSync, readFileSync, rmSync, truncateSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { check, namesOf } from '../scripts/release/check.mjs'
import { writeFeed } from '../scripts/release/feed.mjs'
import { madeUpKey, signFile, signWith, statement, sum } from '../scripts/release/statement.mjs'
import { writeNext } from '../scripts/release/today.mjs'

// What the publishing job lets through, with made-up files and a made-up key.

const V = '0.16.0-beta.1'
const key = madeUpKey()
let folder: string
beforeEach(() => (folder = mkdtempSync(join(tmpdir(), 'nexus-check-'))))
afterEach(() => rmSync(folder, { recursive: true, force: true }))
const at = (name: string) => join(folder, name)

async function made(place: 'beside' | 'installed', by = key, said?: string) {
  for (const name of namesOf(V, place)) {
    writeFileSync(at(name), `the content of ${name}, and some more of it`)
    if (place === 'installed') writeFileSync(at(`${name}.sig`), await signFile(by.secret, at(name), V, said))
    writeFileSync(at(`${name}.update.sig`), signWith(by.secret, statement(V, name, (await sum(at(name), 'sha512', 'base64')))))
  }
  if (place === 'installed') writeNext(folder, V, `https://downloads.nexus.inc/desktop-oss/beta/${V}`)
  await writeFeed(folder, V)
  for (const name of namesOf(V, place)) rmSync(at(`${name}.update.sig`))
}
const change = (from: string, to: string) => writeFileSync(at('next.json'), readFileSync(at('next.json'), 'utf8').replaceAll(from, to))
const ask = (place: 'beside' | 'installed' = 'installed') => check(folder, V, place, [key.public])

it.each(['beside', 'installed'] as const)('the files that the signing job made pass: %s', async (place) => {
  await made(place)
  expect(await ask(place)).toHaveLength(7)
})
it('nothing of another key passes', async () => {
  await made('installed', madeUpKey())
  await expect(ask()).rejects.toThrow('is not signed with our key')
})
it('a signature that does not say it is for the place of today’s app stops it', async () => {
  await expect(made('installed', key, `timestamp:1\tfile:nexus-desktop-${V}-macos-arm64.dmg\tversion:${V}`)).rejects.toThrow('is of something else')
})
it.each([
  ['a file more', () => writeFileSync(at('latest.json'), 'x'), 'latest.json is too many'],
  ['a file less', () => rmSync(at(`nexus-desktop-${V}-macos-arm64.zip`)), 'is missing'],
  ['a file that today’s app would refuse', () => truncateSync(at(`nexus-desktop-${V}-windows-x86_64.exe`), 512 * 1024 * 1024 + 1), 'is larger than'],
  ['a file that changed after it was signed', () => writeFileSync(at(`nexus-desktop-${V}-windows-x86_64.exe`), 'other'), 'is not what SHA256SUMS says'],
  ['another file for today’s app', () => change('macos-arm64.dmg', 'macos-x86_64.dmg'), 'next.json tells of another'],
  ['another oldest system', () => change('13.0', '11.0'), 'next.json tells of another'],
  ['a system less for today’s app', () => change('linux-x86_64-tarball', 'linux-other'), 'next.json tells of another'],
])('%s stops it', async (_name, change, why) => {
  await made('installed')
  change()
  await expect(ask()).rejects.toThrow(why)
})
