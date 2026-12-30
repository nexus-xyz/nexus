import type { PdfHead } from '@/models/workbench/files'
import { call } from '@/services/platform'
import type { Params } from '@shared/contract'
import { cachedIdentity } from '../read/alias'
import { sourceIdentity } from '../read/key'
import { readingOf } from '../reading'
import { PdfSource } from '../source'
import { borrowNotes, finishNotes, mergeNotes, readSucceeded } from '../noteSaving'
import type { Drafts, Request } from './protocol'

/** Bind every persistent record to the file in this pane, including records addressed by content. */
export function access(source: PdfHead, file: string) {
  let known: ReturnType<typeof sourceIdentity> | undefined
  async function identify() {
    const cached = await cachedIdentity(source.sha256)
    if (cached) return cached
    const bytes = new PdfSource(source)
    try { return await sourceIdentity(bytes) } finally { bytes.close() }
  }
  function lookup() {
    return known ??= identify().catch(error => {
      known = undefined
      throw error
    })
  }
  const identity = async () => ({ ...await lookup(), file })
  let ended = false
  let borrowed: ReturnType<typeof borrowNotes>
  let saving = 0
  const run = async (request: Request) => {
    if (request.kind === 'block') return source.block(request.offset)
    const { method, params } = request
    if (method === 'app.pdf.keepReading') return call(method, { file, reading: readingOf(params.reading) })
    if (params.part === 'alias') {
      if (params.key !== 'sha-' + source.sha256) throw new Error('Wrong PDF')
      if (known && method === 'app.pdf.cacheGet') return new TextEncoder().encode(JSON.stringify(await known))
      if (method === 'app.pdf.cachePut') {
        const identity = await lookup()
        const alias = JSON.parse(new TextDecoder().decode(params.bytes as Uint8Array))
        if (alias.key !== identity.key || alias.id !== identity.id) throw new Error('Wrong PDF')
      }
    } else if ('key' in params) {
      const identity = await lookup()
      if (params.key !== identity.key || ('id' in params && params.id !== identity.id)) throw new Error('Wrong PDF')
    }
    if (method === 'app.pdf.notes') {
      const result = await call(method, { ...params, file } as Params<typeof method>)
      readSucceeded(file)
      if (ended) return result
      borrowed ??= borrowNotes(file, identity)
      return borrowed ? { notes: mergeNotes(result.notes, borrowed.notes), carried: true } : result
    }
    if (method === 'app.pdf.keepNotes') {
      const pending = borrowed
      saving++
      try {
        const answer = await call(method, { ...params, file } as Params<typeof method>)
        pending?.saved()
        if (borrowed === pending) borrowed = undefined
        return answer
      } finally {
        if (!--saving && ended) borrowed?.finish()
      }
    }
    const bound = method === 'app.pdf.reading'
    return call(method, (bound ? { ...params, file } : params) as Params<typeof method>)
  }
  return Object.assign(run, {
    end() {
      ended = true
      if (!saving) borrowed?.finish()
    },
    finish({ notes }: Drafts) {
      finishNotes(file, notes, identity)
    },
  })
}
