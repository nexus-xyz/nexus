import { describe, expect, it, vi } from 'vitest'
import { agentBase, askUrl } from '../agentApi'
import { Gateway } from '../gateway'
import { agentCall } from './call'
import { agentTarget } from './target'

const to = { base: 'https://agents.nexus.inc', token: 'secret', client: 'test' }
const stream = (...parts: string[]) => new Response(new ReadableStream({ start: (out) => (parts.forEach((one) => out.enqueue(new TextEncoder().encode(one))), out.close()) }), { headers: { 'content-type': 'text/event-stream' } })

describe('agentCall', () => {
  it('reads a stream whose events are cut anywhere', async () => {
    const seen: unknown[] = []
    const send = vi.fn(async () => stream('event: started\nda', 'ta: {"conversation":"c"}\n\nevent: text\ndata: {"delta":"é"}\r\n', '\r\nevent: done\ndata: {"messages":[]}'))
    await agentCall(() => to, send as never)('POST', '/agent/ask', {}, { key: 'k', onEvent: (event, data) => seen.push([event, data]) })
    expect(seen).toEqual([['started', { conversation: 'c' }], ['text', { delta: 'é' }], ['done', { messages: [] }]])
    const [url, init] = send.mock.calls[0] as unknown as [string, RequestInit & { headers: Record<string, string> }]
    expect(url).toBe('https://agents.nexus.inc/agent/ask')
    expect(init).toMatchObject({ redirect: 'error', headers: { 'idempotency-key': 'k', authorization: 'Bearer secret' } })
  })

  it('says how far the service’s clock is ahead', async () => {
    vi.useFakeTimers({ now: Date.parse('2026-12-24T10:00:00Z') })
    const call = agentCall(() => to, async () => new Response('{}', { headers: { date: 'Thu, 24 Dec 2026 10:07:00 GMT' } }))
    expect((await call('GET', '/agent/pause')).ahead).toBe(7 * 60_000)
    vi.useRealTimers()
  })

  it('sends nothing when there is no agent service', async () => {
    const send = vi.fn()
    expect((await agentCall(() => undefined, send)('GET', '/agent/pause')).status).toBe(503)
    expect(send).not.toHaveBeenCalled()
  })

  it('no connection is status 0, and never an error of its own', async () => {
    expect(await agentCall(() => to, async () => Promise.reject(new Error('secret in here')))('GET', '/agent/pause')).toEqual({ status: 0, body: null })
  })
})

describe('agentBase', () => {
  it('is what stands before /agent, for each way to reach the service', () => {
    expect(agentBase('https://api.nexus.inc', {})).toBe('https://agents.nexus.inc')
    expect(agentBase('http://127.0.0.1:4100', {})).toBe('http://127.0.0.1:4100/v1')
    expect(agentBase('https://api.elsewhere.test', {})).toBeUndefined()
    expect(askUrl('http://127.0.0.1:4100', {})).toBe('http://127.0.0.1:4100/v1/agent/ask')
  })
})

describe('on the website', () => {
  const gateway = (agent?: string, refused = vi.fn()) => new Gateway({ base: 'https://nexus.test/app/api/gateway/acme', agent, token: null, byCookie: true, named: { 'x-nexus-person': 'p_1' }, client: 'web/1', refused })

  it('asks this origin, says whose page it is, and has no token', async () => {
    const send = vi.fn(async () => new Response('{}'))
    await agentCall(() => agentTarget(gateway('https://nexus.test/app/api/gateway/acme')), send)('GET', '/agent/pause')
    const [url, init] = send.mock.calls[0] as unknown as [string, { headers: Record<string, string> }]
    expect(url).toBe('https://nexus.test/app/api/gateway/acme/agent/pause')
    expect(init.headers).toEqual({ accept: 'application/json', 'x-nexus-person': 'p_1', 'x-nexus-client': 'web/1' })
  })

  it('asks nothing where the website names no agent service', () => expect(agentTarget(gateway())).toBeUndefined())

  it('tells of a page that is another person’s', async () => {
    const refused = vi.fn()
    await agentCall(() => agentTarget(gateway('https://nexus.test/x', refused)), async () => Response.json({ error: { code: 'another_person' } }, { status: 403 }))('GET', '/agent/pause')
    expect(refused).toHaveBeenCalledWith('another_person')
  })
})
