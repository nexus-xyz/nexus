import { expect, test } from 'vitest'
import { spawnSync } from 'node:child_process'
import { debIn, nameIn, notOurs, replacesOf, sourceOf } from './updateSource'

const feed = 'https://downloads.nexus.inc/desktop-next'

test('only a released build has updates', () => {
  expect(sourceOf({ version: '0.1.0' }, 'linux')).toBeNull()
  expect(sourceOf(null, 'linux')).toBeNull()
  expect(sourceOf({ nexusUpdates: { feed: '', channels: ['beta'] } }, 'linux')).toBeNull()
  expect(sourceOf({ nexusUpdates: { feed, channels: ['nightly'] } }, 'linux')).toBeNull()
  expect(sourceOf({ nexusUpdates: { feed: `${feed}/`, channels: ['beta'] } }, 'linux')).toEqual({ feed, channels: ['beta'] })
})

test('on Windows never without the name to ask for', () => {
  expect(sourceOf({ nexusUpdates: { feed, channels: ['beta'] } }, 'win32')).toBeNull()
  expect(sourceOf({ nexusUpdates: { feed, channels: ['beta'], publisher: 'Nexus' } }, 'win32')?.publisher).toBe('Nexus')
})

test('a .deb comes from the folder of the feed, or not at all', () => {
  const folder = `${feed}/beta`
  expect(debIn([{ url: '0.1.0-beta.2/a.AppImage' }, { url: '0.1.0-beta.2/a.deb' }], folder)).toBe(`${folder}/0.1.0-beta.2/a.deb`)
  for (const url of ['https://elsewhere.example/a.deb', '../../desktop/a.deb', '//elsewhere.example/a.deb', '/a.deb']) expect(debIn([{ url }], folder)).toBeNull()
  expect(debIn([], folder)).toBeNull()
})

test("a certificate's name, also with a comma in it", () => {
  expect(nameIn('CN="Nexus Laboratories, Inc.", O="Nexus Laboratories, Inc.", C=US')).toBe('Nexus Laboratories, Inc.')
  expect(nameIn('C=US, CN=Nexus, O=Other')).toBe('Nexus')
  expect(nameIn('O="x, CN=Nexus"')).not.toBe('Nexus Laboratories, Inc.')
  expect([nameIn(null), nameIn('O=Nexus')]).toEqual([null, null])
})

test('a download on Windows passes only with a valid signature of ours', async () => {
  const says = (value: unknown) => async () => JSON.stringify(value)
  expect(await notOurs('a.exe', 'Nexus', says({ status: 0, subject: 'CN=Nexus, C=US' }))).toBeNull()
  expect(await notOurs('a.exe', 'Nexus', says({ status: 0, subject: 'CN=Nexus Other' }))).toMatch(/signature of Nexus Other/)
  // 1 is a certificate that nobody here trusts, 2 is no signature.
  for (const status of [1, 2, undefined]) expect(await notOurs('a.exe', 'Nexus', says({ status, subject: 'CN=Nexus' }))).toMatch(/no valid signature/)
  // A system that cannot say is no yes.
  expect(await notOurs('a.exe', 'Nexus', async () => '')).toMatch(/could not be checked/)
  expect(await notOurs('a.exe', 'Nexus', () => Promise.reject(new Error('blocked')))).toMatch(/could not be checked/)
})

test("no build of today says that it takes the installed app's place", () => {
  expect([replacesOf(null), replacesOf({ version: '0.1.0' }), replacesOf({ nexusUpdates: { feed, channels: ['beta'] } }), replacesOf({ nexusUpdates: { replaces: true } })]).toEqual([null, null, null, null])
  expect(replacesOf({ nexusUpdates: { replaces: 'xyz.nexus.desktop' } })).toBe('xyz.nexus.desktop')
  const release = (NEXUS_SIGNING: string) => {
    const { stdout } = spawnSync(process.execPath, ['-p', "JSON.stringify(require('./electron-builder.release.cjs').extraMetadata)"], { encoding: 'utf8', env: { ...process.env, NEXUS_BUILD_VERSION: '0.1.0', NEXUS_SIGNING, NEXUS_FEED: 'http://127.0.0.1:1', NEXUS_PUBLISHER: 'Nexus' } })
    return replacesOf(JSON.parse(stdout))
  }
  for (const signing of ['nexus', 'trial', 'none']) expect(release(signing), signing).toBeNull()
})
