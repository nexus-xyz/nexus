import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { Client } from '@shared/nexus-kit/protocol/client'

beforeEach(() => void vi.stubGlobal('__APP_VERSION__', '1'))
afterEach(() => vi.unstubAllGlobals())
const connect = (transport: ConstructorParameters<typeof Client>[1]) => {
  const client = new Client({ client: { name: 'test', version: '1' } }, transport)
  client.statusChanges(() => {})
  return client
}

it('a browser never looks for an engine', async () => {
  const dialed: string[] = []
  vi.stubGlobal('WebSocket', class {
    constructor(url: string) {
      dialed.push(url)
    }
    addEventListener() {}
    close() {}
  })
  vi.stubGlobal('location', { origin: 'https://nexus.test', search: '', pathname: '/', hash: '' })
  vi.stubGlobal('navigator', { userAgent: '' })
  const { browserPlatform } = await import('./browser')
  const platform = browserPlatform()
  expect(platform.has.localEngine).toBe(false)
  const client = connect(platform.core('local'))
  client.reconnect()
  await new Promise((done) => setTimeout(done, 50))
  expect(dialed).toEqual([])
  // Nexus's cloud is reached as before.
  connect(platform.core('cloud'))
  await vi.waitFor(() => expect(dialed).toHaveLength(1))
})

it('the app connects to its engine again each time that the engine goes away', async () => {
  const ports: MessagePort[] = []
  vi.stubGlobal('window', {
    location: { origin: 'app://nexus' },
    nexus: { platform: 'linux', glass: false, onConnected: () => () => {} },
    postMessage: ({ kind, server }: { kind: string; server: string }, _origin: string, [port]: MessagePort[]) => {
      expect([kind, server]).toEqual(['nexus:core-connect', 'local'])
      ports.push(port!)
    },
  })
  const { electronPlatform } = await import('./electron')
  connect(electronPlatform().core('local'))
  for (const times of [1, 2, 3]) {
    await vi.waitFor(() => expect(ports.length).toBe(times), { timeout: 10_000 })
    ports.at(-1)!.close()
  }
}, 30_000)
