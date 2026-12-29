import type { PdfHead } from '@/models/workbench/files'
import { call } from '@/services/platform'
import type { Params } from '@shared/contract'
import { cachedIdentity } from '../read/alias'
import { sourceIdentity } from '../read/key'
import { readingOf } from '../reading'
import { PdfSource } from '../source'
import type { Request } from './protocol'

/** Bind every persistent record to the file in this pane, including records addressed by content. */
export function access(source: PdfHead, file: string) {
  let known: ReturnType<typeof sourceIdentity> | undefined
  async function identify() {
    const cached = await cachedIdentity(source.sha256)
    if (cached) return cached
    const bytes = new PdfSource(source)
    try { return await sourceIdentity(bytes) } finally { bytes.close() }
  }
  return async (request: Request) => {
    if (request.kind === 'block') return source.block(request.offset)
    const { method, params } = request
    if (method === 'app.pdf.keepReading') return call(method, { file, reading: readingOf(params.reading) })
    if (params.part === 'alias') {
      if (params.key !== 'sha-' + source.sha256) throw new Error('Wrong PDF')
      if (known && method === 'app.pdf.cacheGet') return new TextEncoder().encode(JSON.stringify(await known))
      if (method === 'app.pdf.cachePut') {
        const identity = await (known ??= identify())
        const alias = JSON.parse(new TextDecoder().decode(params.bytes as Uint8Array))
        if (alias.key !== identity.key || alias.id !== identity.id) throw new Error('Wrong PDF')
      }
    } else if ('key' in params) {
      const identity = await (known ??= identify())
      if (params.key !== identity.key || ('id' in params && params.id !== identity.id)) throw new Error('Wrong PDF')
    }
    const bound = ['app.pdf.notes', 'app.pdf.keepNotes', 'app.pdf.reading'].includes(method)
    return call(method, (bound ? { ...params, file } : params) as Params<typeof method>)
  }
}
