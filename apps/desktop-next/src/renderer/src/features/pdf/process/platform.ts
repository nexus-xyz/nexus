import { setPlatform, type Platform } from '@/services/platform'
import { accepts, validAnswer, type ToPane, type ToReader } from './protocol'

export function connect(os: Platform['os'], send: (message: ToPane) => void) {
  let id = 0
  const pending = new Map<number, { method: string; resolve(value: unknown): void; reject(error: Error): void }>()
  function request(method: string, args: Record<string, unknown>) {
    return new Promise((resolve, reject) => {
      pending.set(++id, { method, resolve, reject })
      if (method === 'block') send({ kind: 'block', id, offset: Number(args.offset) })
      else {
        const params = { ...args }
        delete params.file
        if (!accepts(method, params)) {
          pending.delete(id)
          return reject(new Error('Unavailable in the reader'))
        }
        send({ kind: 'call', id, method, params })
      }
    })
  }
  const denied = () => { throw new Error('Unavailable in the reader') }
  setPlatform({
    os, kind: 'electron', has: {
      localEngine: false, folderPicker: false, revealInFolder: false, newWindow: false, ownTitleBar: false, glass: false,
      signIn: false, withoutAccount: false, nexus: false, allowLogins: false, pointing: false, desktop: false, film: false,
    },
    on: denied, onConnected: denied, core: denied, speech: denied, setZoom: denied, film: denied,
    call: ((method: string, params: Record<string, unknown>) => {
      if (method === 'app.saveText' && typeof params.text === 'string') {
        const bytes = new TextEncoder().encode(params.text)
        let data = ''
        for (let i = 0; i < bytes.length; i += 32768) data += String.fromCharCode(...bytes.subarray(i, i + 32768))
        return request('app.saveFile', { name: params.name, data: btoa(data) })
      }
      return request(method, params)
    }) as Platform['call'],
  })
  return {
    block: (offset: number) => request('block', { offset }) as Promise<Uint8Array>,
    busy: () => [...pending.values()].some(({ method }) => method.includes('keep') || method === 'app.pdf.ocr' || method === 'app.saveFile' || method === 'app.pdf.cachePut'),
    answer({ id, ok, value }: Extract<ToReader, { kind: 'answer' }>) {
      const task = pending.get(id)
      if (!task) return
      pending.delete(id)
      if (ok && validAnswer(task.method, value)) task.resolve(value)
      else task.reject(new Error('PDF request failed'))
    },
  }
}
