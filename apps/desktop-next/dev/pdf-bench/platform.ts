import type { PdfCacheEntry } from '@shared/contract/app'

const cache = new Map<string, Uint8Array<ArrayBuffer>>()
const url = (key: string) => 'cache?k=' + encodeURIComponent(key)

export async function prime() {
  const keys: string[] = await (await fetch('cache')).json()
  for (const key of keys) {
    const response = await fetch(url(key))
    if (!response.ok) throw new Error('Cannot load cached PDF data')
    cache.set(key, new Uint8Array(await response.arrayBuffer()))
  }
  return keys.length
}

export async function release(save: boolean) {
  if (save) {
    for (const [key, bytes] of cache) {
      const response = await fetch(url(key), { method: 'POST', body: bytes })
      if (!response.ok) throw new Error('Cannot save cached PDF data')
    }
  }
  cache.clear()
}

export async function call(method: string, params?: PdfCacheEntry & { bytes?: Uint8Array }) {
  if (method === 'app.pdf.picture') return new Uint8Array(await (await fetch('pane.png')).arrayBuffer())
  if (method === 'app.pdf.notes') return { notes: [], carried: false }
  if (method === 'app.pdf.imports') return { imported: [], notNow: false }
  if (method === 'app.pdf.reading') return reading
  if (method === 'app.pdf.keepNotes') return true
  if (!params) return
  const key = JSON.stringify([params.key, params.part, params.version])
  if (method === 'app.pdf.cacheGet') return cache.get(key)?.slice() ?? null
  if (method === 'app.pdf.cachePut' && params.bytes) cache.set(key, params.bytes.slice())
}

let reading: object | null = null
export function setReading(value: object) { reading = value }
export const platform = () => ({ call, os: 'mac' })
