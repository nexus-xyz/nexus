import { afterEach, expect, test, vi } from 'vitest'
// eslint-disable-next-line no-restricted-imports -- our own module of this name, not the Electron package
import { electronPlatform, openEnds } from './electron'

afterEach(() => vi.unstubAllGlobals())

/** The page with a preload script that keeps the other end of each connection. */
function page() {
  const others: MessagePort[] = []
  vi.stubGlobal('window', {
    nexus: { platform: 'linux', onConnected: () => () => {} },
    location: { origin: 'app://nexus' },
    postMessage: (_message: unknown, _origin: string, [end]: MessagePort[]) => others.push(end!),
  })
  return { platform: electronPlatform(), others }
}

const turn = () => new Promise((done) => setTimeout(done, 20))

test('a connection the page closes, or the other end closes, is not held', async () => {
  const { platform, others } = page()
  const before = openEnds()
  const ends: number[] = []
  const events = { open: () => {}, text: () => {}, closed: () => void ends.push(1) }

  const sockets = Array.from({ length: 5 }, () => platform.core('nexus').open(events))
  await turn()
  expect(openEnds()).toBe(before + 5)
  for (const socket of sockets) socket.close()
  expect(openEnds()).toBe(before)

  for (let i = 0; i < 5; i++) platform.core('nexus').open(events)
  await turn()
  for (const other of others.slice(5)) other.close()
  await turn()
  expect(openEnds()).toBe(before)
  expect(ends).toHaveLength(5)
})

test('the desktop reports film playback and its clock port as unavailable', async () => {
  const { platform } = page()

  expect(platform.has.film).toBe(false)
  await expect(platform.film('s')).resolves.toBeNull()
})
