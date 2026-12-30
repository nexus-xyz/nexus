import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { afterEach, beforeEach, describe, expect, test } from 'vitest'
import { writeFeed } from '../scripts/release/feed.mjs'
import { madeUpKey, signFile, signWith, statement } from '../scripts/release/statement.mjs'
import { SYSTEMS } from '../scripts/release/systems.mjs'
import { type Today, writeNext } from '../scripts/release/today.mjs'
import { newer, nextBeta, nextStable } from '../scripts/release/versions.mjs'

const { load } = createRequire(import.meta.url)('js-yaml') as { load(text: string): unknown }

// How a release gets its number and reaches the apps, with a bucket that is a folder.

describe('the version', () => {
  test('of the app that takes the place of today’s comes after every version of it', () => {
    expect(nextBeta('0.16.0', ['0.15.1', '0.15.3-beta.7'])).toBe('0.16.0-beta.1')
    expect(nextStable('0.16.0', ['0.15.1', '0.16.0-beta.4'])).toBe('0.16.0')
    for (const out of ['0.16.0', '0.16.1-beta.1']) expect(() => nextStable('0.16.0', [out])).toThrow(/is out already/)
  })
  test('is the next beta of what package.json works on', () => {
    expect(nextBeta('0.1.0', [])).toBe('0.1.0-beta.1')
    expect(nextBeta('0.1.0', ['v0.1.0-beta.2', 'v0.1.0-beta.10', 'other'])).toBe('0.1.0-beta.11')
    expect(nextBeta('0.2.0', ['v0.1.0-beta.10', 'v0.1.0'])).toBe('0.2.0-beta.1')
  })
  test('always comes after what is out', () => {
    expect(() => nextBeta('0.1.0', ['v0.1.0'])).toThrow(/0\.1\.0 is out/)
    expect(() => nextBeta('0.1.0', ['v0.1.0-beta.5'], '0.1.0-beta.5')).toThrow(/is out/)
    expect(nextBeta('0.1.0', ['v0.1.0-beta.5'], '0.1.0-beta.9')).toBe('0.1.0-beta.9')
    for (const wrong of ['0.1.0', '1', '0.1.0-beta', '0.1.0-beta.0', '0.1.0-rc.1']) expect(() => nextBeta('0.1.0', [], wrong)).toThrow()
    expect([newer('0.1.0-beta.10', '0.1.0-beta.9'), newer('0.1.0', '0.1.0-beta.10'), newer('0.1.0', '0.1.0')]).toEqual([true, true, false])
  })
})

let home: string
const SCHEME = 'gs:' + '//'
const FOLDER = `${SCHEME}bucket/desktop-oss/beta`
const FEED = '0.0.0-beta.1'
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'nexus-release-'))
  mkdirSync(join(home, 'bin'))
  // The few words of `gcloud storage` that the script uses. An object has a file, one for its generation, and its cache words.
  writeFileSync(join(home, 'bin', 'gcloud'), `#!${process.execPath}
const { existsSync, mkdirSync, readFileSync, writeFileSync, appendFileSync } = require('node:fs')
const { dirname, join } = require('node:path')
const [, what, ...rest] = process.argv.slice(2)
const at = (object) => join(${JSON.stringify(home)}, object.replace(/^gs:\\/\\//, '').split('#')[0])
const gen = (path) => (existsSync(path) ? readFileSync(path + '@', 'utf8') : '0')
const stop = (text) => { console.error(text); process.exit(1) }
if (what === 'objects') { const g = gen(at(rest[1])); g === '0' ? stop('ERROR: not found: 404') : console.log(g) }
else if (what === 'cat') { if (rest[0].split('#')[1] !== gen(at(rest[0]))) stop('gone'); process.stdout.write(readFileSync(at(rest[0]))) }
else {
  const [match, cache, , from, to] = rest
  if (process.env.STOP_AT && to.endsWith(process.env.STOP_AT)) stop('the line broke')
  if (match.split('=')[1] !== gen(at(to))) stop('HTTPError 412: conditionNotMet')
  mkdirSync(dirname(at(to)), { recursive: true })
  const next = String(Number(gen(at(to))) + 1)
  writeFileSync(at(to), readFileSync(from)); writeFileSync(at(to) + '@', next)
  appendFileSync(join(${JSON.stringify(home)}, 'order'), to.replace('${FOLDER}/', '') + ' ' + cache.slice(16) + '\\n')
}
`)
  chmodSync(join(home, 'bin', 'gcloud'), 0o755)
})
afterEach(() => rmSync(home, { recursive: true, force: true }))

const ALL = ['mac-arm64.zip', 'mac-x64.zip', 'mac-arm64.dmg', 'win-x64.exe', 'linux-x86_64.AppImage', 'linux-amd64.deb']
async function made(version: string, names = ALL, words = version) {
  const folder = join(home, `files-${version}-${words}`)
  mkdirSync(folder)
  for (const name of names) writeFileSync(join(folder, `nexus-electron-${version}-${name}`), `${words} ${name}`)
  await writeFeed(folder, version, '## New\n\n- "Quotes": and more')
  return folder
}
function run(words: string[], env = {}) {
  const { status, stdout } = spawnSync(process.execPath, [resolve('scripts/release/bucket.mjs'), ...words], { encoding: 'utf8', env: { ...process.env, PATH: `${join(home, 'bin')}:${process.env.PATH}`, ...env } })
  return { ok: status === 0, said: stdout }
}
const there = (path: string) => join(home, 'bucket/desktop-oss/beta', path)
const at = (feed: string) => /^version: (.*)$/m.exec(readFileSync(there(`${FEED}/${feed}`), 'utf8'))?.[1]
const order = () => readFileSync(join(home, 'order'), 'utf8').trim().split('\n')

test('the feed names the files of each system, and nothing for a system that has none', async () => {
  const folder = await made('0.1.0-beta.1')
  const feed = (name: string) => load(readFileSync(join(folder, name), 'utf8')) as { version: string; releaseNotes: string; path: string; files: { url: string; size: number; sha512: string }[] }
  expect(feed('latest-mac.yml').files.map(({ url }) => url)).toEqual(['../0.1.0-beta.1/nexus-electron-0.1.0-beta.1-mac-x64.zip', '../0.1.0-beta.1/nexus-electron-0.1.0-beta.1-mac-arm64.zip'])
  expect(feed('latest-linux.yml').path).toMatch(/AppImage$/)
  expect(feed('latest.yml')).toMatchObject({ version: '0.1.0-beta.1', releaseNotes: '## New\n\n- "Quotes": and more' })
  expect(readdirSync(await made('0.1.0-beta.2', ALL.slice(4))).filter((name) => name.endsWith('.yml'))).toEqual(['latest-linux.yml'])
  await expect(writeFeed(folder, '0.1.0-beta.3')).rejects.toThrow(/Not of 0\.1\.0-beta\.3/)
})

// The made-up gcloud is a script that Windows does not start.
describe.skipIf(process.platform === 'win32')('the bucket', () => {
  test('all files first, the sums after them, the feeds last', async () => {
    expect(run(['publish', FOLDER, FEED, '0.1.0-beta.1', await made('0.1.0-beta.1')])).toMatchObject({ ok: true })
    const names = order()
    expect(names.slice(-4)).toEqual(['0.1.0-beta.1/SHA256SUMS public, max-age=31536000, immutable', `${FEED}/latest-mac.yml private, no-store, max-age=0`, `${FEED}/latest.yml private, no-store, max-age=0`, `${FEED}/latest-linux.yml private, no-store, max-age=0`])
    expect(names.slice(0, -3).every((name) => name.startsWith('0.1.0-beta.1/') && name.endsWith('immutable'))).toBe(true)
    // Each file that a feed names is there.
    for (const [, url] of readFileSync(there(`${FEED}/latest-mac.yml`), 'utf8').matchAll(/url: (\S+)/g)) expect(existsSync(there(`${FEED}/${url}`))).toBe(true)
  })
  test('a line that breaks before the end leaves the feed where it was, and a version never changes', async () => {
    run(['publish', FOLDER, FEED, '0.1.0-beta.1', await made('0.1.0-beta.1')])
    const next = await made('0.1.0-beta.2')
    expect(run(['publish', FOLDER, FEED, '0.1.0-beta.2', next], { STOP_AT: 'SHA256SUMS' }).ok).toBe(false)
    expect(at('latest.yml')).toBe('0.1.0-beta.1')
    const other = run(['publish', FOLDER, FEED, '0.1.0-beta.1', await made('0.1.0-beta.1', ALL, 'changed')])
    expect(other).toMatchObject({ ok: false, said: expect.stringMatching(/never changes/) })
  })
  test('a run that stopped between two feeds goes on where it was', async () => {
    const files = await made('0.1.0-beta.1')
    expect(run(['publish', FOLDER, FEED, '0.1.0-beta.1', files], { STOP_AT: `${FEED}/latest.yml` }).ok).toBe(false)
    expect([existsSync(there(`${FEED}/latest-mac.yml`)), existsSync(there(`${FEED}/latest.yml`))]).toEqual([true, false])
    expect(run(['publish', FOLDER, FEED, '0.1.0-beta.1', files]).ok).toBe(true)
    expect(at('latest-linux.yml')).toBe('0.1.0-beta.1')
  })
  test('the feed never goes back by a release, only by a way back', async () => {
    for (const version of ['0.1.0-beta.1', '0.1.0-beta.3']) run(['publish', FOLDER, FEED, version, await made(version)])
    expect(run(['publish', FOLDER, FEED, '0.1.0-beta.2', await made('0.1.0-beta.2')])).toMatchObject({ ok: false, said: expect.stringMatching(/Nothing was uploaded/) })
    expect(existsSync(there('0.1.0-beta.2'))).toBe(false)
    expect(run(['back', FOLDER, FEED, '0.1.0-beta.2']).ok).toBe(false)
    expect(run(['back', FOLDER, FEED, '0.1.0-beta.1']).ok).toBe(true)
    expect(['latest-mac.yml', 'latest.yml', 'latest-linux.yml'].map(at)).toEqual(Array(3).fill('0.1.0-beta.1'))
    expect(run(['back', FOLDER, FEED, '0.1.0-beta.1'])).toMatchObject({ ok: false, said: expect.stringMatching(/Nothing moved/) })
    // The next release goes on from there.
    expect(run(['publish', FOLDER, FEED, '0.1.0-beta.4', await made('0.1.0-beta.4')]).ok).toBe(true)
    expect(at('latest.yml')).toBe('0.1.0-beta.4')
  })
  test('without Windows only its feed stays, and the way back says so', async () => {
    run(['publish', FOLDER, FEED, '0.1.0-beta.1', await made('0.1.0-beta.1', ALL.filter((name) => !name.endsWith('.exe')))])
    expect(existsSync(there(`${FEED}/latest.yml`))).toBe(false)
    run(['publish', FOLDER, FEED, '0.1.0-beta.2', await made('0.1.0-beta.2')])
    expect(run(['back', FOLDER, FEED, '0.1.0-beta.1'])).toMatchObject({ ok: false, said: expect.stringMatching(/Windows: 0\.1\.0-beta\.1 has nothing for it/) })
    expect([at('latest-mac.yml'), at('latest.yml')]).toEqual(['0.1.0-beta.1', '0.1.0-beta.2'])
  })
  test("today's app hears of a version only by the switch, for the systems that are named, and never before it looks at the system", async () => {
    const version = '0.16.0-beta.1'
    const folder = join(home, 'installed')
    mkdirSync(folder)
    const key = madeUpKey()
    const files = Object.values(SYSTEMS).map(([, end]) => `nexus-desktop-${version}-${end}`)
    for (const file of [...files, `nexus-desktop-${version}-linux-x86_64.AppImage`, `nexus-desktop-${version}-macos-arm64.zip`]) {
      writeFileSync(join(folder, file), file)
      writeFileSync(join(folder, `${file}.sig`), await signFile(key.secret, join(folder, file), version))
      writeFileSync(join(folder, `${file}.update.sig`), signWith(key.secret, statement(version, file, 'x')))
    }
    const base = `https://downloads.nexus.inc/desktop-oss/beta/${version}`
    expect(() => writeNext(folder, version, 'https://downloads.nexus.inc/desktop/stable/0.16.0-beta.1')).toThrow(/is not the folder/)
    writeNext(folder, version, base)
    await writeFeed(folder, version)

    const platforms = Object.fromEntries(Object.values(SYSTEMS).map(([one]) => [one, { url: 'old', signature: 's' }]))
    const todays = { version: '0.15.4-beta.1', readsNext: true, platforms, thin: { some: 'thing' }, downloads: { 'linux-x86_64-tarball': { url: 'old linux' }, 'linux-x86_64-nexus-host': { url: 'host' } } }
    const feed = () => JSON.parse(readFileSync(there('latest.json'), 'utf8')) as Today
    const put = (content: object) => writeFileSync(there('latest.json'), JSON.stringify(content))
    mkdirSync(join(home, 'bucket/desktop-oss/beta'), { recursive: true })
    put(todays)
    writeFileSync(there('latest.json@'), '7')
    expect(run(['offer', FOLDER, version, 'mac-arm64']).ok).toBe(false)
    expect(run(['publish', FOLDER, FEED, version, folder])).toMatchObject({ ok: true })
    // Published for whoever has the new app already. The older one still knows nothing of it.
    expect(feed()).toEqual(todays)
    expect(at('latest-linux.yml')).toBe(version)
    expect(existsSync(there(`${version}/${files[0]}.sig`))).toBe(true)
    // Nor can the move back of today's feed, which copies this file of a version, ever bring it.
    expect(existsSync(there(`${version}/latest.json`))).toBe(false)
    expect(order().some((line) => /update\.sig|statement/.test(line))).toBe(false)

    for (const wrong of ['', 'linux,amiga']) expect(run(['offer', FOLDER, version, wrong]).ok).toBe(false)
    for (const [now, why] of [
      [{ ...todays, readsNext: undefined }, /does not look at the system first/],
      [{ ...todays, version: '0.16.0' }, /does not come after it/],
      [{ ...todays, platforms: {} }, /nobody there would get it first/],
    ] as const) {
      put(now)
      expect(run(['offer', FOLDER, version, 'linux'])).toMatchObject({ ok: false, said: expect.stringMatching(why) })
      expect(feed()).toEqual(JSON.parse(JSON.stringify(now)))
    }
    put(todays)
    expect(run(['off', FOLDER])).toMatchObject({ ok: false, said: expect.stringMatching(/offered nothing/) })

    expect(run(['offer', FOLDER, version, 'mac-arm64, windows'])).toMatchObject({ ok: true })
    const { next, ...rest } = feed()
    expect(rest).toEqual(todays)
    expect(Object.keys(next!)).toEqual(['darwin-aarch64-dmg', 'windows-x86_64-exe'])
    expect(next!['darwin-aarch64-dmg']).toMatchObject({ version, url: `${base}/nexus-desktop-${version}-macos-arm64.dmg`, minimumSystem: '13.0', size: files[0]!.length, sha256: expect.stringMatching(/^[0-9a-f]{64}$/) })
    expect(order().at(-1)).toBe('latest.json private, no-store, max-age=0')
    // Only the systems of the last time.
    expect(run(['offer', FOLDER, version, 'linux']).ok).toBe(true)
    expect(Object.keys(feed().next!)).toEqual(['linux-x86_64-tarball'])
    expect(run(['off', FOLDER])).toMatchObject({ ok: true })
    expect(feed()).toEqual(todays)
    // A version that is beside today's app has no such entries.
    run(['publish', FOLDER, FEED, '0.16.0-beta.2', await made('0.16.0-beta.2')])
    expect(run(['offer', FOLDER, '0.16.0-beta.2', 'linux'])).toMatchObject({ ok: false, said: expect.stringMatching(/not made for the place/) })
  })
  test('a feed has a folder of its own, and never the one of a version', async () => {
    for (const wrong of ['0.1.0-beta.1', 'feed', '.']) expect(run(['publish', FOLDER, wrong, '0.1.0-beta.1', await made('0.1.0-beta.1', ALL, wrong.length.toString())]).ok).toBe(false)
  })
})
