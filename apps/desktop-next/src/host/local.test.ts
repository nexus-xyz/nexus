import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it, vi } from 'vitest'
import WebSocket, { WebSocketServer } from 'ws'
import { LocalService, lockHeld, mayName, olderThan, openService, wsTransport } from './local'
import { serviceAddress, servicePaths, socketPath } from './paths'

const folder = () => {
  const data = mkdtempSync(join(tmpdir(), 'nexus-local-'))
  mkdirSync(join(data, 'run'))
  return servicePaths(data)
}
const refuses = (code: string) => () => {
  throw Object.assign(new Error(code), { code })
}

it('reaches the service on Windows by the port it wrote', () => {
  const p = folder()
  expect(serviceAddress(p, 'win32')).toBeNull()
  writeFileSync(p.port, '49731\n')
  expect(serviceAddress(p, 'win32')).toEqual({ url: 'ws://127.0.0.1:49731/' })
  for (const wrong of ['', 'soon', '0', '70000']) {
    writeFileSync(p.port, wrong)
    expect(serviceAddress(p, 'win32')).toBeNull()
  }
})

it.skipIf(process.platform === 'win32')('reaches the service through a folder with a space, as "Application Support" on a Mac', async () => {
  const p = servicePaths(join(mkdtempSync(join(tmpdir(), 'nx-')), 'Application Support'))
  const socket = join(p.data, 'run', 'service.sock')
  mkdirSync(join(p.data, 'run'), { recursive: true })
  const server = createServer()
  const sockets = new WebSocketServer({ server })
  await new Promise<void>((ready) => server.listen(socket, ready))
  const mine = openService(serviceAddress({ ...p, socket }, 'darwin')!)
  await new Promise((open, fail) => mine.once('open', open).once('error', fail))
  mine.terminate()
  sockets.close()
  server.close()
})

it.skipIf(process.platform === 'win32')('gives the socket a short place when the home has a long name', () => {
  vi.spyOn(process, 'platform', 'get').mockReturnValue('darwin')
  const data = (name: string) => join('/Users', name, 'Library', 'Application Support', 'xyz.nexus.desktop-electron.engine')
  expect(socketPath(data('ada'))).toBe(join(data('ada'), 'run', 'service.sock'))
  const long = [data('ada.of.the.long.names'), data('ada.of.the.other.long.names')].map((one) => socketPath(one))
  expect(new Set(long).size).toBe(2)
  // Bytes, not letters.
  for (const path of [...long, socketPath(data('Žofie Dvořáková'))]) expect(Buffer.byteLength(path)).toBeLessThanOrEqual(103)
  vi.restoreAllMocks()
})

it('knows on Windows that a lock it may not read is held', () => {
  expect(lockHeld('host.lock', 'win32', refuses('EBUSY'))).toBe(true)
  expect(lockHeld('host.lock', 'win32', refuses('ENOENT'))).toBe(false)
  // Readable: the service that wrote it is gone.
  expect(lockHeld('host.lock', 'win32', () => '4242')).toBe(false)
})

it('does not turn Windows away', async () => {
  const was = Object.getOwnPropertyDescriptor(process, 'platform')!
  Object.defineProperty(process, 'platform', { value: 'win32' })
  try {
    const service = new LocalService({ engineSignIn: vi.fn() } as never, null, { version: '1', packaged: true })
    await service.start()
    // Nobody is signed in, which is the same answer as on every other system.
    expect(service.view.state).toBe('signed-out')
  } finally {
    Object.defineProperty(process, 'platform', was)
  }
})

it('knows an engine that is too old', () => {
  for (const [old, now] of [['0.15.1+031d23a', '0.15.3-beta.5'], ['0.15.3-beta.4+d572c4c', '0.15.3-beta.5'], ['0.9.0', '0.15.3-beta.5'], ['0.15.3-beta.5', '0.15.3']]) expect(olderThan(old!, now!), old).toBe(true)
  for (const good of ['0.15.3-beta.5+x', '0.15.3-beta.11', '0.15.3', '0.16.0-beta.1', 'dev']) expect(olderThan(good, '0.15.3-beta.5'), good).toBe(false)
})

it('a connection given up before it is there ends quietly', async () => {
  const server = createServer()
  const sockets = new WebSocketServer({ server })
  await new Promise<void>((ready) => server.listen(0, '127.0.0.1', ready))
  const mine = new WebSocket(`ws://127.0.0.1:${(server.address() as { port: number }).port}/`)
  let found = (_: WebSocket) => {}
  const socket = wsTransport(() => new Promise((give) => (found = give))).open({ open() {}, text() {}, closed() {} })
  socket.close()
  found(mine)
  // With nobody to take its error, this test run itself would end.
  await new Promise((closed) => mine.once('close', closed))
  sockets.close()
  server.close()
})

it('names to the engine only an address that it takes: with another it would not start', () => {
  for (const good of ['https://gateway.example', 'https://gateway.example/nexus', 'http://127.0.0.1:9', 'http://localhost:3100', 'http://[::1]:3100']) expect(mayName(good), good).toBe(true)
  for (const bad of ['http://gateway.example', 'http://192.168.0.1', 'http://127.0.0.1.example', 'https://a:b@gateway.example', 'https://gateway.example?next=x', 'https://gateway.example/#x', 'gateway.example', '']) expect(mayName(bad), bad).toBe(false)
})

it('starts nothing and writes nothing where no session may be on this computer, whoever asks', async () => {
  const data = join(mkdtempSync(join(tmpdir(), 'nexus-not-allowed-')), 'home')
  vi.stubEnv('NEXUS_DESKTOP_DATA_DIR', data)
  let say = (_: boolean) => {}
  const allowed = new Promise<boolean>((resolve) => (say = resolve))
  const auth = { engineSignIn: () => ({ gateway: 'https://gateway.example', token: 'made-up', org: 'org' }), goesWithout: false }
  const service = new LocalService(auth as never, process.execPath, { version: '1', packaged: true, allowed })
  const before = vi.fn(async () => {})
  service.before = before
  const [start, open, token] = [service.start(), Promise.resolve(service.core().open()), service.core().token()]
  open.catch(() => {})
  // Not known yet: it waits, and has started nothing.
  await new Promise((done) => setTimeout(done, 20))
  expect(service.view.state).toBe('starting')
  say(false)
  await start
  expect(service.view).toEqual({ state: 'not-allowed', error: null })
  // The windows' connection ends for good, and is not tried again.
  expect(await token).toBeNull()
  await expect(open).rejects.toThrow("Your organization doesn't allow sessions on this computer.")
  await service.start()
  expect(service.view).toEqual({ state: 'not-allowed', error: null })
  expect(before).not.toHaveBeenCalled()
  expect(existsSync(data)).toBe(false)
  vi.unstubAllEnvs()
})
