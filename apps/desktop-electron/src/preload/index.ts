import { contextBridge, ipcRenderer } from 'electron'
import type { RpcMessage } from '@shared/rpc'
import type { NexusBridge } from './api'

// The preload keeps the MessagePort to the host process and exposes a small typed surface. The page never sees
// ipcRenderer, Node or the port itself.

let port: MessagePort | null = null
let nextId = 1
const pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>()
const listeners = new Map<string, Set<(payload: unknown) => void>>()
const queued: RpcMessage[] = []
const connected = new Set<() => void>()

ipcRenderer.on('host-port', (event) => {
  const [p] = event.ports
  if (!p) return
  port?.close()
  port = p
  port.onmessage = (e: MessageEvent<RpcMessage>) => {
    const msg = e.data
    if (msg.kind === 'res') {
      const waiter = pending.get(msg.id)
      if (!waiter) return
      pending.delete(msg.id)
      if (msg.ok) waiter.resolve(msg.value)
      else waiter.reject(new Error(msg.error))
    } else if (msg.kind === 'push') {
      listeners.get(msg.event)?.forEach((fn) => fn(msg.payload))
      listeners.get('*')?.forEach((fn) => fn({ event: msg.event, payload: msg.payload }))
    }
  }
  port.start()
  // A restarted host drops in-flight requests; fail them so callers retry instead of hanging.
  for (const [id, waiter] of pending) {
    if (!queued.some((q) => q.kind === 'req' && q.id === id)) {
      waiter.reject(new Error('The connection restarted.'))
      pending.delete(id)
    }
  }
  for (const msg of queued.splice(0)) port.postMessage(msg)
  connected.forEach((fn) => fn())
})

const bridge: NexusBridge = {
  call<T>(method: string, params?: unknown): Promise<T> {
    const id = nextId++
    return new Promise<T>((resolve, reject) => {
      pending.set(id, { resolve: resolve as (v: unknown) => void, reject })
      const msg: RpcMessage = { kind: 'req', id, method, params }
      if (port) port.postMessage(msg)
      else queued.push(msg)
    })
  },
  on(event, fn) {
    let set = listeners.get(event)
    if (!set) listeners.set(event, (set = new Set()))
    set.add(fn)
    return () => set!.delete(fn)
  },
  onConnected(fn) {
    connected.add(fn)
    if (port) fn()
    return () => connected.delete(fn)
  },
  onMenu(fn) {
    const handler = (_e: unknown, channel: string) => fn(channel)
    ipcRenderer.on('menu', handler)
    return () => ipcRenderer.off('menu', handler)
  },
  pickFolder: () => ipcRenderer.invoke('app:pick-folder'),
  openExternal: (url) => ipcRenderer.invoke('app:open-external', url),
  showInFolder: (path) => ipcRenderer.invoke('app:show-in-folder', path),
  newWindow: () => ipcRenderer.invoke('app:new-window'),
  setTheme: (theme) => ipcRenderer.send('app:theme', theme),
  platform: process.platform,
}

contextBridge.exposeInMainWorld('nexus', bridge)
