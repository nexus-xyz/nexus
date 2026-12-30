import { randomBytes } from 'node:crypto'
import { basename, dirname, extname } from 'node:path'
import { Readable } from 'node:stream'
import { isPart, type FilmBuilt } from '@shared/film/messages'
import type { Files } from './partition'
import { regularFile, safePath } from './paths'

const types: Record<string, string> = {
  js: 'text/javascript', css: 'text/css', json: 'application/json', txt: 'text/plain', vtt: 'text/vtt',
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', webp: 'image/webp', gif: 'image/gif', avif: 'image/avif', svg: 'image/svg+xml',
  woff: 'font/woff', woff2: 'font/woff2', ttf: 'font/ttf', otf: 'font/otf',
  wav: 'audio/wav', mp3: 'audio/mpeg', m4a: 'audio/mp4', aac: 'audio/aac', ogg: 'audio/ogg', flac: 'audio/flac',
  mp4: 'video/mp4', webm: 'video/webm', mov: 'video/quicktime', m4v: 'video/mp4',
}

const policy = (nonce: string) => [
  "default-src 'none'", "script-src 'self'" + (nonce ? " 'nonce-" + nonce + "'" : ''), "style-src 'self' 'unsafe-inline'", "connect-src 'self'",
  ...['img', 'media', 'font'].map((kind) => kind + "-src 'self' data: blob: https:"),
  "frame-ancestors 'none'", "form-action 'none'", "base-uri 'none'", "object-src 'none'",
].join('; ')

export interface Source extends Omit<Files, 'preload'> {
  origin: string
  built: FilmBuilt
}

function html({ vendor, css }: FilmBuilt, nonce: string) {
  const style = css && isPart(css) ? '<link rel="stylesheet" href="/parts/' + css + '">' : ''
  const module = isPart(vendor) ? '/parts/' + vendor : ''
  return '<!doctype html><meta charset="utf-8"><meta name="film-vendor" content="' + module + '">' + style +
    '<style>html,body,main,#root{margin:0;width:100%;height:100%;overflow:hidden}</style>' +
    '<main><div id="root"></div></main><script src="/page.js" nonce="' + nonce + '" data-vendor="' + module + '"></script>'
}

/** One inclusive range. Malformed and multipart ranges are refused too. */
export function byteRange(value: string, size: number) {
  const match = /^bytes=(\d*)-(\d*)$/i.exec(value)
  if (!match || (!match[1] && !match[2]) || size === 0) return null
  const a = Number(match[1])
  const b = Number(match[2])
  if (!Number.isSafeInteger(a) || !Number.isSafeInteger(b)) return null
  const start = match[1] ? a : Math.max(0, size - b)
  const end = match[1] && match[2] ? Math.min(b, size - 1) : size - 1
  return start <= end ? { start, end } : null
}

type Ask = Pick<Request, 'method' | 'url' | 'headers' | 'signal'>
const refuse = (status = 404) => new Response(null, { status })

export async function answer(source: Source, request: Ask, closed: AbortSignal) {
  const { method, url } = request
  if (method !== 'GET' && method !== 'HEAD') return new Response(null, { status: 405, headers: { Allow: 'GET, HEAD' } })
  if (closed.aborted || !url.startsWith(source.origin + '/')) return refuse(403)
  const raw = url.slice(source.origin.length + 1).split(/[?#]/, 1)[0]!
  if (/%(?:2f|5c)/i.test(raw)) return refuse()
  try {
    const path = decodeURIComponent(raw)
    if (!safePath(path)) return refuse()
    // The page can reuse this nonce for the project's import map.
    const nonce = path === '' ? randomBytes(18).toString('base64') : ''
    const headers = new Headers({
      'Content-Security-Policy': policy(nonce), 'X-Content-Type-Options': 'nosniff', 'Cache-Control': 'no-store', 'Referrer-Policy': 'no-referrer',
    })
    const head = method === 'HEAD'
    if (path === '' || path === 'page.js') {
      const page = path === ''
      const body = page ? html(source.built, nonce) : source.script
      headers.set('Content-Type', page ? 'text/html; charset=utf-8' : types.js!)
      headers.set('Content-Length', String(Buffer.byteLength(body)))
      return new Response(head ? null : body, { headers })
    }
    const part = path.startsWith('parts/')
    const { assets } = source.built
    if (part ? !isPart(path.slice(6)) : !assets || !safePath(assets)) return refuse()
    const name = part ? path.slice(6) : assets + '/' + path
    const saved = source.kept?.(name)
    // Only content-addressed parts may fall back to the build cache.
    if (source.kept && !part && !saved) return refuse()
    const file = await (saved ? regularFile(dirname(saved), basename(saved)) : regularFile(part ? source.cache : source.folder, name))
    if (!file) return refuse()
    if (!part) source.used?.(source.built.revision, name)
    const { handle, size } = file
    const range = request.headers.get('range')
    const span = range === null ? { start: 0, end: size - 1 } : byteRange(range, size)
    headers.set('Accept-Ranges', 'bytes')
    headers.set('Content-Type', types[extname(path).slice(1).toLowerCase()] ?? 'application/octet-stream')
    if (!span) {
      await handle.close()
      headers.set('Content-Range', 'bytes */' + size)
      return new Response(null, { status: 416, headers })
    }
    const { start, end } = span
    if (range) headers.set('Content-Range', 'bytes ' + start + '-' + end + '/' + size)
    headers.set('Content-Length', String(end - start + 1))
    const options = { headers, status: range ? 206 : 200 }
    if (head || !size || closed.aborted || request.signal.aborted) {
      await handle.close()
      return closed.aborted || request.signal.aborted ? refuse() : new Response(null, options)
    }
    const signal = AbortSignal.any([request.signal, closed])
    const stream = handle.createReadStream({ start, end, signal })
    return new Response(Readable.toWeb(stream) as ReadableStream<Uint8Array>, options)
  } catch {
    return refuse()
  }
}
