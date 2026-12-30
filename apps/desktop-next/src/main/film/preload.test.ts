import { EventEmitter, once } from 'node:events'
import { MessageChannel, type MessagePort } from 'node:worker_threads'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const ipc = Object.assign(new EventEmitter(), { send: vi.fn() })
vi.mock('electron', () => ({ ipcRenderer: ipc }))

let page: EventTarget
let film: MessagePort
let shell: MessagePort
beforeEach(async () => {
  vi.resetModules()
  page = Object.assign(new EventTarget(), {
    postMessage(_data: unknown, _origin: string, ports: MessagePort[]) { film = ports[0]! },
  })
  vi.stubGlobal('window', page)
  vi.stubGlobal('location', { protocol: 'film:', origin: 'film://stage' })
  vi.stubGlobal('process', Object.assign(Object.create(process), { isMainFrame: true }))
  await import('../../preload/film')
  const { port1, port2 } = new MessageChannel()
  shell = port1
  ipc.emit('film-port', { ports: [port2] }, 'window')
})
afterEach(() => {
  shell.close()
  film.close()
  ipc.removeAllListeners()
  vi.unstubAllGlobals()
})

it.each(['pagehide', 'disconnect'])('closes the actual window end on %s', async (how) => {
  const closed = once(shell, 'close')
  if (how === 'pagehide') page.dispatchEvent(new Event('pagehide'))
  else ipc.emit('film-port', { ports: [] }, 'window')
  await closed
})

it('pauses the film and blocks play under a failed frame until recovery', async () => {
  const receive = async () => (await once(film, 'message'))[0]
  ipc.emit('film-pause', {}, true)
  expect(await receive()).toEqual({ kind: 'pause' })
  shell.postMessage({ kind: 'play' })
  shell.postMessage({ kind: 'pause' })
  expect(await receive()).toEqual({ kind: 'pause' })
  ipc.emit('film-unfreeze')
  shell.postMessage({ kind: 'play' })
  expect(await receive()).toEqual({ kind: 'play' })
})

it('leaves the player paused if the window disconnects before the swap fails', async () => {
  const commands: unknown[] = []
  film.on('message', (data) => commands.push(data))
  const closed = once(film, 'close')
  shell.close()
  await closed
  ipc.emit('film-pause', {}, true)
  expect(commands).toEqual([{ kind: 'pause' }])
})
