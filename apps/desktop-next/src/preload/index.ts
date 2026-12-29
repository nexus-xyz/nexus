import { contextBridge, ipcRenderer, webFrame } from 'electron'
import { isAppMethod, type AppEventName, type HostMethod } from '@shared/contract'
import { canBlur } from '@shared/blur'
import { isCoreConnect } from '@shared/core'
import type { FilmPort } from '@shared/film/port'
import type { FromHost, Refusal, RpcCore, RpcRequest, RpcSpeech } from '@shared/ipc'
import { isSpeechConnect } from '@shared/speech'
import type { NexusBridge } from './api'
import { watchPage } from './stoodStill'

// The preload keeps the MessagePort to the host process and exposes one small typed surface. The page never sees
// ipcRenderer, Node or that port. `app.*` calls go to main over ipc; the rest go to the host over the port.

let port: MessagePort | null = null
let nextId = 1
const pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error | Refusal) => void }>()
const listeners = new Map<string, Set<(payload: unknown) => void>>()
const queued: RpcRequest[] = []
const connected = new Set<() => void>()
/** Connections the page asked for before the host process was there. */
const queuedPorts: (() => void)[] = []

function emit(event: string, payload: unknown) {
  listeners.get(event)?.forEach((fn) => fn(payload))
}

ipcRenderer.on('host-port', (event) => {
  const [p] = event.ports
  if (!p) return
  port?.close()
  port = p
  port.onmessage = (e: MessageEvent<FromHost>) => {
    const msg = e.data
    if (msg.kind === 'res') {
      const waiter = pending.get(msg.id)
      if (!waiter) return
      pending.delete(msg.id)
      if (msg.ok) waiter.resolve(msg.value)
      // Plain data: the context bridge would drop an Error's code and status.
      else waiter.reject(msg.error)
    } else if (msg.kind === 'push') {
      emit(msg.event, msg.payload)
    }
  }
  // The host process ended. What was asked of it gets no answer, and what comes next waits for the new one.
  p.addEventListener('close', () => {
    if (port !== p) return
    port = null
    for (const waiter of pending.values()) waiter.reject(new Error('The connection restarted.'))
    pending.clear()
  })
  port.start()
  // A restarted host drops in-flight requests; fail them so callers retry instead of hanging.
  for (const [id, waiter] of pending) {
    if (!queued.some((q) => q.id === id)) {
      waiter.reject(new Error('The connection restarted.'))
      pending.delete(id)
    }
  }
  for (const msg of queued.splice(0)) port.postMessage(msg)
  for (const send of queuedPorts.splice(0)) send()
  connected.forEach((fn) => fn())
})
ipcRenderer.send('host-port')

// The context bridge cannot carry a port, so the page posts one end to this window, and it goes on to the host process.
window.addEventListener('message', (event) => {
  const { data, ports } = event
  const [end] = ports
  if (event.source !== window || !end) return
  const what: RpcCore | RpcSpeech | null = isCoreConnect(data) ? { kind: 'core', server: data.server } : isSpeechConnect(data) ? { kind: 'speech' } : null
  if (!what) return
  const send = () => port?.postMessage(what, [end])
  if (port) send()
  else queuedPorts.push(send)
})

ipcRenderer.on('film-port', (event, session: string) => {
  const [end] = event.ports
  if (end) window.postMessage({ kind: 'nexus:film-port', session } satisfies FilmPort, window.location.origin, [end])
})

ipcRenderer.on('app:event', (_e, event: AppEventName, payload: unknown) => emit(event, payload))

function callHost(method: HostMethod, params: unknown): Promise<unknown> {
  const id = nextId++
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject })
    const msg: RpcRequest = { kind: 'req', id, method, params }
    if (port) port.postMessage(msg)
    else queued.push(msg)
  })
}

const bridge: NexusBridge = {
  call(method, ...args) {
    const params = args[0]
    return (isAppMethod(method) ? ipcRenderer.invoke(method, params) : callHost(method, params)) as never
  },
  on(event, fn) {
    let set = listeners.get(event)
    if (!set) listeners.set(event, (set = new Set()))
    const f = fn as (payload: unknown) => void
    set.add(f)
    return () => void set.delete(f)
  },
  onConnected(fn) {
    connected.add(fn)
    if (port) fn()
    return () => void connected.delete(fn)
  },
  setZoom(factor) {
    if (!Number.isFinite(factor)) return
    const zoom = Math.min(2, Math.max(0.5, factor))
    webFrame.setZoomFactor(zoom)
    ipcRenderer.send('zoom', zoom)
  },
  platform: process.platform,
  glass: canBlur(process.platform, process.getSystemVersion()),
}

contextBridge.exposeInMainWorld('nexus', bridge)
watchPage()
