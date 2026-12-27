import { expect, test } from 'vitest'
import { spawnSync } from 'node:child_process'
import { madeUpKey } from '../../scripts/release/statement.mjs'
import { debIn, nameIn, notOurs, replacesOf, sourceOf } from './updateSource'

const feed = 'https://downloads.nexus.inc/desktop-oss/beta/0.0.0-beta.1'
const key = madeUpKey().public
const beta = (more = {}) => ({ nexusUpdates: { channels: { beta: { feed, keys: [key], ...more } } } })

test('only a released build has updates', () => {
  for (const none of [{ version: '0.1.0' }, null, beta({ feed: '' }), beta({ feed: 'file:///x' }), { nexusUpdates: { channels: { nightly: { feed, keys: [key] } } } }]) expect(sourceOf(none, 'linux')).toBeNull()
  expect(sourceOf(beta({ feed: `${feed}/` }), 'linux')).toEqual({ channels: { beta: { feed, keys: [key] } } })
})

test('on Windows and Linux never without a key that reads', () => {
  for (const system of ['win32', 'linux'] as const) {
    for (const keys of [[], undefined, ['x'], [Buffer.from('untrusted comment: x\nRWQ=\n').toString('base64')]]) expect(sourceOf(beta({ keys }), system)).toBeNull()
    expect(sourceOf(beta({ keys: ['x', key] }), system)?.channels.beta?.keys).toEqual([key])
  }
  // The system itself asks whose it is.
  expect(sourceOf(beta({ keys: [] }), 'darwin')?.channels.beta?.feed).toBe(feed)
})

test('a .deb comes from the folder of the feed, or not at all', () => {
  const folder = feed
  const root = 'https://downloads.nexus.inc/desktop-oss/beta'
  expect(debIn([{ url: '../0.1.0-beta.2/a.AppImage' }, { url: '../0.1.0-beta.2/a.deb' }], folder)).toBe(`${root}/0.1.0-beta.2/a.deb`)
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

test("a release beside the installed app takes nobody's place, and reads a feed of its own", () => {
  expect([replacesOf(null), replacesOf({ version: '0.1.0' }), replacesOf(beta()), replacesOf({ nexusUpdates: { replaces: true } })]).toEqual([null, null, null, null])
  const release = (more: Record<string, string>) => {
    const { stdout, stderr } = spawnSync(process.execPath, ['-p', "const c = require('./electron-builder.release.cjs'); JSON.stringify([c.appId, c.extraMetadata])"], { encoding: 'utf8', env: { ...process.env, NEXUS_BUILD_VERSION: '0.1.0-beta.1', NEXUS_SIGNING: 'later', ...more } })
    if (!stdout) throw new Error(stderr)
    const [id, pack] = JSON.parse(stdout) as [string, unknown]
    return { id, replaces: replacesOf(pack), source: sourceOf(pack, 'linux') }
  }
  const beside = release({})
  expect([beside.id, beside.replaces]).toEqual(['xyz.nexus.desktop-electron', null])
  expect(Object.keys(beside.source!.channels)).toEqual(['beta'])
  // The downloads server serves the folders of versions, and nothing else.
  expect(beside.source!.channels.beta!.feed).toMatch(/\/desktop-oss\/beta\/0\.0\.0-beta\.1$/)
  expect(beside.source!.channels.beta!.keys).toHaveLength(2)
  expect(release({ NEXUS_SIGNING: 'none' }).source).toBeNull()
  expect(() => release({ NEXUS_BUILD_VERSION: '0.1.0' })).toThrow(/beta/)
})
