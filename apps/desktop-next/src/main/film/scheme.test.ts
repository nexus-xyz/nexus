import { mkdtemp, mkdir, realpath, rm, symlink, writeFile, link } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { answer, type Source } from './scheme'
import { permitted, publicAddress } from './remote'

const folder = await realpath(await mkdtemp(join(tmpdir(), 'video ')))
const origin = 'film://stage'
const part = 'abcdef0123456789.js'
const cache = join(folder, 'cache')
const assets = join(folder, 'public')
const source: Source = {
  folder, origin, cache, script: 'window.loaded = true',
  built: {
    assets: 'public', film: part, vendor: part, css: null, revision: '12345678',
    composition: { id: 'Film', width: 320, height: 180, duration: 120, fps: 30 }, inputs: [], sounds: null, scenes: null,
  },
}
const ask = (path: string, method = 'GET', range?: string, closed = new AbortController(), from = origin) =>
  answer(source, { url: from + '/' + path, method, headers: new Headers(range === undefined ? {} : { range }), signal: new AbortController().signal }, closed.signal)

beforeAll(async () => {
  await mkdir(cache)
  await mkdir(assets)
  await writeFile(join(folder, 'secret'), 'private')
  await writeFile(join(assets, 'clip.mp4'), '0123456789')
  await writeFile(join(assets, 'a b.ttf'), 'font')
  await writeFile(join(assets, 'empty'), '')
  await writeFile(join(assets, 'page.js'), 'other')
  await writeFile(join(cache, part), 'module')
  await writeFile(join(cache, 'invalid.js'), 'bad')
  await symlink(folder, join(assets, 'other'), 'junction')
  await symlink(join(folder, 'secret'), join(assets, 'link'))
  await link(join(folder, 'secret'), join(assets, 'alias'))
  await symlink(join(folder, 'secret'), join(cache, '0123456789abcdef.js'))
})
afterAll(() => rm(folder, { recursive: true, force: true }))

it('reserves the page, script and built parts and serves the actual asset bytes', async () => {
  const page = await ask('')
  expect(page.headers.get('content-security-policy')).toContain("default-src 'none'")
  expect(page.headers.get('content-security-policy')).toContain("script-src 'self'")
  expect(await page.text()).toContain('/page.js')
  expect(await (await ask('page.js')).text()).toBe(source.script)
  expect(await (await ask('parts/' + part)).text()).toBe('module')
  const font = await ask('a%20b.ttf?query')
  expect(font.headers.get('content-type')).toBe('font/ttf')
  expect(await font.text()).toBe('font')
  expect(await (await ask('empty')).text()).toBe('')
})

it.each([
  '../secret', '%2e%2e/secret', '%2E./secret', '%252e%252e/secret', '%2fsecret', '%5csecret', 'other%2Fsecret',
  '/secret', './clip.mp4', 'clip.mp4%00', 'clip.mp4%3Adata', 'clip.mp4.', 'clip.mp4%20', 'C:/secret', 'a\\..\\secret',
  'CON', 'nul.mp4', 'bad%', 'other/secret', 'link', 'alias', 'parts/invalid.js', 'parts/../secret',
  'parts/0123456789abcdef.js', 'parts/' + part + '/file', 'parts/', 'unknown', 'other',
])('refuses %j', async (path) => expect((await ask(path)).status).toBe(404))

it.each(['film://other', 'film://stage.test', 'film://name@stage', 'film://stage:8', 'app://stage', 'https://stage'])('refuses %s', async (from) => {
  expect((await ask('clip.mp4', 'GET', undefined, undefined, from)).status).toBe(403)
})
it.each(['POST', 'PUT', 'DELETE', 'PATCH', 'OPTIONS', 'TRACE'])('refuses %s for the page and assets', async (method) => {
  for (const path of ['', 'page.js', 'parts/' + part, 'clip.mp4']) expect((await ask(path, method)).status).toBe(405)
})

it.each([
  ['bytes=0-0', '0', '0-0'], ['bytes=3-6', '3456', '3-6'], ['bytes=8-99', '89', '8-9'],
  ['bytes=5-', '56789', '5-9'], ['bytes=-2', '89', '8-9'], ['bytes=-99', '0123456789', '0-9'],
])('streams %s with inclusive bounds', async (range, expected, span) => {
  for (const method of ['GET', 'HEAD']) {
    const reply = await ask('clip.mp4', method, range)
    expect(reply.status).toBe(206)
    expect(reply.headers.get('content-range')).toBe('bytes ' + span + '/10')
    expect(reply.headers.get('content-length')).toBe(String(expected.length))
    expect(reply.headers.get('accept-ranges')).toBe('bytes')
    expect(await reply.text()).toBe(method === 'GET' ? expected : '')
  }
})

it.each(['', 'bytes=-', 'bytes=-0', 'bytes=10-', 'bytes=7-1', 'bytes=0-1,3-4', 'bytes=1.5-2', 'items=0-1', 'bytes=9007199254740992-'])('rejects range %j', async (range) => {
  const reply = await ask('clip.mp4', 'GET', range)
  expect(reply.status).toBe(416)
  expect(reply.headers.get('content-range')).toBe('bytes */10')
  expect(reply.body).toBeNull()
})

it('refuses any range of an empty file and stops on close', async () => {
  expect((await ask('empty', 'GET', 'bytes=0-')).status).toBe(416)
  const closed = new AbortController()
  closed.abort()
  expect((await ask('clip.mp4', 'GET', undefined, closed)).status).toBe(403)
})

it('refuses the project root and linked asset directories', async () => {
  for (const assets of ['', '..', 'public/other']) {
    const reply = await answer({ ...source, built: { ...source.built, assets } }, new Request(origin + '/secret'), new AbortController().signal)
    expect(reply.status).toBe(404)
  }
})

it('allows only secure remote media, fonts and pictures', () => {
  for (const type of ['image', 'media', 'font']) {
    expect(permitted(origin, 'GET', 'https://example.org/clip', type)).toBe(true)
    for (const address of ['http://example.org/clip', 'app://stage/', 'file:///clip', 'film://other/', 'https://user@example.org/']) {
      expect(permitted(origin, 'GET', address, type)).toBe(false)
    }
  }
  for (const type of ['script', 'xhr', 'mainFrame', 'subFrame', 'stylesheet', 'webSocket']) {
    expect(permitted(origin, 'GET', 'https://example.org/clip', type)).toBe(false)
  }
  expect(permitted(origin, 'GET', origin + '/', 'subFrame')).toBe(false)
  expect(permitted(origin, 'GET', origin + '/asset.js', 'script')).toBe(false)
  expect(permitted(origin, 'GET', origin + '/page.js', 'script')).toBe(true)
  expect(permitted(origin, 'GET', origin + '/asset.html', 'mainFrame')).toBe(false)
  expect(permitted(origin, 'POST', origin + '/', 'image')).toBe(false)
})

it('rejects loopback, shared, private, mapped, link-local and reserved DNS answers', () => {
  for (const [a, b] of [[0, 0], [10, 2], [100, 64], [127, 0], [169, 254], [172, 31], [192, 168], [198, 18], [224, 0]]) {
    const ip = [a, b, 0, 1].join('.')
    expect(publicAddress(ip)).toBe(false)
    expect(publicAddress('::ffff:' + ip)).toBe(false)
  }
  for (const ip of ['::', '::1', ...[0xfe80, 0xfc00, 0x2002].map((prefix) => prefix.toString(16) + '::1'), '2001:db8::1', 'invalid']) expect(publicAddress(ip)).toBe(false)
  expect(publicAddress('93.184.216.34')).toBe(true)
  expect(publicAddress('2606:2800:220:1::1')).toBe(true)
})

it('serves saved parts and assets by their original names and refuses missing or linked saved assets', async () => {
  const saved = join(folder, 'kept')
  await mkdir(saved)
  await writeFile(join(saved, 'asset'), 'old clip')
  await writeFile(join(saved, 'code'), 'old module')
  const kept = (path: string) => {
    if (path === part) return join(saved, 'code')
    if (path === 'public/clip.mp4') return join(saved, 'asset')
    if (path === 'public/link') return join(assets, 'link')
    return null
  }
  const read = (path: string, headers?: HeadersInit) => answer({ ...source, kept }, new Request(origin + '/' + path, { headers }), new AbortController().signal)
  expect.soft(await (await read('parts/' + part)).text()).toBe('old module')
  const clip = await read('clip.mp4', { Range: 'bytes=0-2' })
  expect.soft(await clip.text()).toBe('old')
  expect.soft((await read('a%20b.ttf')).status).toBe(404)
  expect((await read('link')).status).toBe(404)
})
