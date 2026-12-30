import { EventEmitter } from 'node:events'
import { Readable } from 'node:stream'
import { beforeEach, expect, it, vi } from 'vitest'
import { remote } from './remote'

const calls: { url: string; headers: Headers; method: string }[] = []
const dns = vi.fn(async (_host: string) => ({ address: '93.184.216.34', family: 4 }))
const replies: { status: number; location?: string }[] = []
vi.mock('node:dns/promises', () => ({ lookup: (host: string) => dns(host) }))
vi.mock('node:https', () => ({
  request(url: URL, options: { headers: HeadersInit; method: string }, answer: (reply: Readable) => void) {
    calls.push({ url: url.href, headers: new Headers(options.headers), method: options.method })
    return Object.assign(new EventEmitter(), {
      end() {
        const { status, location } = replies.shift() ?? { status: 206 }
        answer(Object.assign(Readable.from([Buffer.from('clip')]), { statusCode: status, headers: { location } }))
      },
    })
  },
}))

const url = 'https://example.org/media/clip'
const ask = (method = 'GET') => remote(new Request(url, {
  method, headers: { Range: 'bytes=1-4', 'If-Range': '"old"', Accept: 'video/mp4', Cookie: 'omit', Authorization: 'omit' },
}), new AbortController().signal)

beforeEach(() => {
  calls.length = replies.length = 0
  dns.mockClear()
})

it('follows five secure redirects, resolves each hop and forwards only the three media headers', async () => {
  replies.push({ status: 301, location: '/start' }, { status: 302, location: 'https://example.net/a' },
    { status: 303, location: 'b' }, { status: 307, location: '/c' }, { status: 308, location: 'd' })
  const reply = await ask()
  expect(reply.status).toBe(206)
  expect(await reply.text()).toBe('clip')
  expect(calls.map(({ url }) => url)).toEqual([url, 'https://example.org/start', ...['a', 'b', 'c', 'd'].map((name) => 'https://example.net/' + name)])
  expect(dns.mock.calls.map(([host]) => host)).toEqual(calls.map((call) => new URL(call.url).hostname))
  for (const call of calls) {
    expect(call.headers.get('range')).toBe('bytes=1-4')
    expect(call.headers.get('if-range')).toBe('"old"')
    expect(call.headers.get('accept')).toBe('video/mp4')
    expect(call.headers.get('cookie')).toBeNull()
    expect(call.headers.get('authorization')).toBeNull()
  }
})

it.each(['http://example.org', 'https://user@example.org/', 'file:///clip', 'https://[invalid', undefined])('refuses a redirect to %s before opening another socket', async (location) => {
  replies.push({ status: 302, location })
  expect((await ask()).status).toBe(403)
  expect(calls).toHaveLength(1)
})

it('stops before the sixth redirect', async () => {
  for (let i = 0; i < 6; i++) replies.push({ status: 307, location: '/again' })
  expect((await ask()).status).toBe(403)
  expect(calls).toHaveLength(6)
})

it('rejects a host that resolves to a private address on the second hop', async () => {
  replies.push({ status: 302, location: '/again' })
  dns.mockResolvedValueOnce({ address: '93.184.216.34', family: 4 })
    .mockResolvedValueOnce({ address: [10, 0, 0, 1].join('.'), family: 4 })
  expect((await ask()).status).toBe(403)
  expect(calls).toHaveLength(1)
})

it('keeps HEAD on a redirect and sends no body', async () => {
  replies.push({ status: 303, location: '/metadata' })
  const reply = await ask('HEAD')
  expect(reply.body).toBeNull()
  expect(calls.map((call) => call.method)).toEqual(['HEAD', 'HEAD'])
})
