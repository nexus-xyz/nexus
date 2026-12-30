import { EventEmitter } from 'node:events'
import { afterEach, expect, test, vi } from 'vitest'
import type { NexusBridge } from './api'

const ipc = Object.assign(new EventEmitter(), { send: vi.fn() })
const expose = vi.fn()
vi.mock('electron', () => ({ ipcRenderer: ipc, contextBridge: { exposeInMainWorld: expose }, webFrame: {} }))
vi.mock('./stoodStill', () => ({ watchPage: vi.fn() }))

afterEach(() => { vi.unstubAllGlobals() })

test('only the app bridge can send LaTeX requests on the host port', async () => {
  const page = new EventTarget()
  vi.stubGlobal('window', page)
  vi.stubGlobal('process', Object.assign(Object.create(process), { getSystemVersion: () => '0' }))
  await import('./index')
  const postMessage = vi.fn()
  const port = Object.assign(new EventTarget(), { start: vi.fn(), postMessage, onmessage: (_event: unknown) => {} })
  ipc.emit('host-port', { ports: [port] })
  const params = { place: 'local', path: 'paper.tex' }
  const request = { kind: 'req', method: 'latex.open', id: 1, params }
  const core = { kind: 'nexus:core-connect', server: 'local' }
  const send = (source: EventTarget, data: object) => page.dispatchEvent(Object.assign(new Event('message'), { source, data, ports: [{}] }))
  const frame = new EventTarget()
  send(frame, core)
  send(frame, request)
  send(page, request)
  expect(postMessage).not.toHaveBeenCalled()
  send(page, core)
  expect(postMessage).toHaveBeenCalledWith({ kind: 'core', server: 'local' }, [{}])
  const bridge: NexusBridge = expose.mock.calls[0]![1]
  const pending = bridge.call('latex.open', params)
  expect(postMessage).toHaveBeenLastCalledWith(request)
  expect(postMessage).toHaveBeenCalledTimes(2)
  port.onmessage({ data: { kind: 'res', id: 1, ok: true, value: { trouble: 'no-compiler' } } })
  await expect(pending).resolves.toEqual({ trouble: 'no-compiler' })
})
