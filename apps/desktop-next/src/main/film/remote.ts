import { lookup } from 'node:dns/promises'
import type { IncomingMessage } from 'node:http'
import { request as https } from 'node:https'
import { isIP } from 'node:net'
import { Readable } from 'node:stream'

// Only globally routed unicast. Exclude translation, tunnels, shared and reserved networks.
export function publicAddress(ip: string) {
  if (isIP(ip) === 6) {
    const [first, second] = ip.toLowerCase().split(':').map((word) => parseInt(word || '0', 16))
    return first! >= 0x2000 && first! < 0x4000 && first !== 0x2002 && first !== 0x3fff &&
      !(first === 0x2001 && (second! < 0x200 || second === 0xdb8))
  }
  if (isIP(ip) !== 4) return false
  const [a, b, c] = ip.split('.').map(Number)
  return a! > 0 && a! < 224 && a !== 10 && a !== 127 &&
    !(a === 100 && b! >= 64 && b! < 128) && !(a === 169 && b === 254) &&
    !(a === 172 && b! >= 16 && b! < 32) && !(a === 192 && (b === 168 || b === 0 || (b === 88 && c === 99))) &&
    !(a === 198 && (b === 18 || b === 19 || (b === 51 && c === 100))) && !(a === 203 && b === 0 && c === 113)
}

export function permitted(origin: string, method: string, url: string, type: string) {
  if (method !== 'GET' && method !== 'HEAD') return false
  if (url.startsWith(origin + '/')) {
    if (type === 'script') return url === origin + '/page.js' || url.startsWith(origin + '/parts/')
    if (type === 'mainFrame') return url === origin + '/'
    return type !== 'subFrame'
  }
  if (!['image', 'media', 'font'].includes(type)) return false
  if (url.startsWith('data:') || url.startsWith('blob:' + origin + '/')) return true
  if (!URL.canParse(url)) return false
  const address = new URL(url)
  return address.protocol === 'https:' && !address.username && !address.password
}

const refused = () => new Response(null, { status: 403 })

// Pin each checked answer to its connection. Another lookup could allow DNS rebinding.
async function get(url: URL, method: string, headers: Record<string, string>, signal: AbortSignal) {
  if (url.protocol !== 'https:' || url.username || url.password || signal.aborted) return null
  const host = url.hostname.replace(/^\[|\]$/g, '')
  const { address, family } = await lookup(host)
  if (!publicAddress(address) || signal.aborted) return null
  return new Promise<IncomingMessage>((resolve, reject) => {
    const call = https(url, {
      signal, method, headers, agent: false,
      family, lookup: (_name, _options, done) => done(null, address, family),
    }, resolve)
    call.on('error', reject)
    call.end()
  })
}

export async function remote(request: Request, closed: AbortSignal) {
  const { method } = request
  if (method !== 'GET' && method !== 'HEAD') return refused()
  const forward: Record<string, string> = {}
  for (const key of ['range', 'if-range', 'accept']) {
    const value = request.headers.get(key)
    if (value !== null) forward[key] = value
  }
  const signal = AbortSignal.any([closed, request.signal, AbortSignal.timeout(30_000)])
  try {
    let url = new URL(request.url)
    for (let redirects = 0; redirects <= 5; redirects++) {
      const reply = await get(url, method, forward, signal)
      if (!reply) return refused()
      const status = reply.statusCode
      if (status !== 200 && status !== 206 && status !== 416) {
        reply.destroy()
        if (!status || ![301, 302, 303, 307, 308].includes(status) || !reply.headers.location) return refused()
        url = new URL(reply.headers.location, url)
        continue
      }
      const headers = new Headers()
      for (const key of ['content-type', 'content-length', 'content-range', 'accept-ranges', 'access-control-allow-origin']) {
        const value = reply.headers[key]
        if (typeof value === 'string') headers.set(key, value)
      }
      const head = method === 'HEAD'
      if (head) reply.resume()
      return new Response(head ? null : Readable.toWeb(reply) as ReadableStream<Uint8Array>, { headers, status })
    }
  } catch {
    return refused()
  }
  return refused()
}
