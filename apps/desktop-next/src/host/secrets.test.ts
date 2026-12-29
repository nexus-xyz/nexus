import { afterEach, describe, expect, it } from 'vitest'
import WebSocket, { WebSocketServer } from 'ws'
import { activeSecrets, revokeSecrets } from './secrets'

// Against an engine that speaks version 1 as `nexus-host` does (crates/nexus-host/src/server.rs): it lists and revokes
// only for a client that names the feature in its hello.

interface Row {
  id: string
  thread: string
  name: string
  remaining: { secs: number; nanos: number }
  removal_failed: boolean
}
const row = (id: string, thread: string): Row => ({ id, thread, name: `KEY_${id}`, remaining: { secs: 60, nanos: 1 }, removal_failed: false })

let server: WebSocketServer | undefined
afterEach(() => server?.close())

async function engine({ old = false } = {}) {
  let rows = [row('a', 'one'), row('b', 'two')]
  const revoked: unknown[] = []
  const clients = new Set<WebSocket>()
  server = new WebSocketServer({ port: 0 })
  await new Promise((done) => server!.once('listening', done))
  const change = (next: Row[]) => {
    rows = next
    for (const one of clients) one.send(JSON.stringify({ event: 'host:secrets_changed', payload: null }))
  }
  server.on('connection', (socket) => {
    let controls = false
    socket.on('message', (data) => {
      const { hello, id, call, args } = JSON.parse(String(data))
      if (hello) {
        controls = !old && hello.clientFeatures.includes('active-secret-grants')
        clients.add(socket)
        socket.send(JSON.stringify({ hello: { features: controls ? ['active-secret-grants'] : [] } }))
      } else if (!controls) socket.send(JSON.stringify({ id, error: 'Secret controls are unavailable.' }))
      else if (call === 'host_active_secrets') socket.send(JSON.stringify({ id, ok: rows }))
      else {
        revoked.push(args)
        change(rows.filter((one) => !args.ids.includes(one.id)))
        socket.send(JSON.stringify({ id, ok: null }))
      }
    })
  })
  const line = () => ({ socket: new WebSocket(`ws://127.0.0.1:${(server!.address() as { port: number }).port}`), token: 't' })
  return { line, change, revoked }
}

describe("an engine's secret files", () => {
  it("lists a session's own, then answers again only when the list changes", async () => {
    const { line, change } = await engine()
    const first = await activeSecrets(line(), 'one', undefined)
    expect(first.secrets).toEqual([{ id: 'a', thread: 'one', name: 'KEY_a', ms: 60_001, failed: false }])
    let answered = false
    const next = activeSecrets(line(), 'one', first.seen).then((answer) => ((answered = true), answer))
    await new Promise((done) => setTimeout(done, 50))
    // Another session's file is no change of this one's list.
    change([row('a', 'one')])
    await new Promise((done) => setTimeout(done, 50))
    expect(answered).toBe(false)
    change([row('a', 'one'), row('c', 'one')])
    expect((await next).secrets.map((one) => one.id)).toEqual(['a', 'c'])
  })

  it('says nothing to ask again on an engine without the list, and cannot revoke there', async () => {
    const { line } = await engine({ old: true })
    expect(await activeSecrets(line(), 'one', undefined)).toEqual({ secrets: [] })
    await expect(revokeSecrets(line(), [{ id: 'a', thread: 'one' }])).rejects.toThrow()
  })

  it('revokes what each session holds under its own name', async () => {
    const { line, revoked } = await engine()
    await revokeSecrets(line(), [
      { id: 'a', thread: 'one' },
      { id: 'b', thread: 'two' },
    ])
    expect(revoked).toEqual([
      { thread: 'one', ids: ['a'] },
      { thread: 'two', ids: ['b'] },
    ])
  })
})
