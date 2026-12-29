import { expect, test } from 'vitest'
import { spawnSync } from 'node:child_process'
import { madeUpKey } from '../../scripts/release/statement.mjs'
import { debIn, nameIn, newerFeed, notOurs, replacesOf, sourceOf } from './updateSource'

const feed = 'https://downloads.nexus.inc/desktop-oss/beta/0.0.0-beta.2'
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

test('Beta takes the newer release of both feeds, and one that does not answer hides nothing', () => {
  const at = (version: string) => `version: ${version}\nfiles:\n  - url: ../${version}/a.zip\n`
  expect(newerFeed(at('0.16.0'), at('0.16.0-beta.9'))).toBe('stable')
  expect(newerFeed(at('0.16.0'), at('0.16.1-beta.1'))).toBe('beta')
  expect(newerFeed(at('0.16.10'), at('0.16.9-beta.1'))).toBe('stable')
  expect(newerFeed(at('0.16.0'), null)).toBe('stable')
  expect([newerFeed(null, at('0.16.0-beta.9')), newerFeed(null, null)]).toEqual(['beta', 'beta'])
  // A feed offers only versions of its own channel.
  expect(newerFeed(at('0.17.0-beta.1'), at('0.16.0-beta.9'))).toBe('beta')
  expect(newerFeed(at('0.16.0'), at('0.17.0'))).toBe('stable')
})

test('only a build for the place of the installed app says so, and each channel has its own feed and keys', () => {
  expect([replacesOf(null), replacesOf({ version: '0.1.0' }), replacesOf(beta()), replacesOf({ nexusUpdates: { replaces: true } })]).toEqual([null, null, null, null])
  const release = (more: Record<string, string>) => {
    const { stdout, stderr } = spawnSync(process.execPath, ['-p', "const c = require('./electron-builder.release.cjs'); JSON.stringify([c.appId, c.extraMetadata])"], { encoding: 'utf8', env: { ...process.env, NEXUS_BUILD_VERSION: '0.1.0-beta.1', NEXUS_SIGNING: 'nexus', NEXUS_PLACE: 'beside', ...more } })
    if (!stdout) throw new Error(stderr)
    const [id, pack] = JSON.parse(stdout) as [string, unknown]
    return { id, replaces: replacesOf(pack), source: sourceOf(pack, 'linux') }
  }
  const beside = release({})
  const installed = release({ NEXUS_PLACE: 'installed', NEXUS_BUILD_VERSION: '0.16.0-beta.1' })
  const stable = release({ NEXUS_PLACE: 'installed', NEXUS_BUILD_VERSION: '0.16.0' })
  expect([beside.replaces, installed.replaces, stable.replaces]).toEqual([null, 'xyz.nexus.desktop', 'xyz.nexus.desktop'])
  expect([beside.id, installed.id]).toEqual(['xyz.nexus.desktop-electron', 'xyz.nexus.desktop-gpui'])
  // The team's has no stable one. Every other build has both, for whoever chose Beta before the switch, or does later.
  expect([beside, installed, stable].map(({ source }) => Object.keys(source!.channels))).toEqual([['beta'], ['stable', 'beta'], ['stable', 'beta']])
  expect(stable.source).toEqual(installed.source)
  const feeds = [beside.source!.channels.beta!, installed.source!.channels.beta!, stable.source!.channels.stable!]
  expect(new Set(feeds.map((one) => one.feed)).size).toBe(3)
  // The downloads server serves a version's folder and nothing else.
  for (const one of feeds) expect(one.feed).toMatch(/\/(desktop-oss\/beta\/0\.0\.0-beta\.\d|desktop\/stable\/0\.0\.0)$/)
  expect(feeds[2]!.keys).not.toEqual(feeds[1]!.keys)
  expect(release({ NEXUS_SIGNING: 'none' }).source).toBeNull()
  // The one beside is only for the team.
  expect(() => release({ NEXUS_BUILD_VERSION: '0.1.0' })).toThrow(/beta/)
})
