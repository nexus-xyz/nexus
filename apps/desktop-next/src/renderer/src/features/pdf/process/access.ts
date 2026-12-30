import type { PdfHead } from '@/models/workbench/files'
import { call } from '@/services/platform'
import type { Params } from '@shared/contract'
import { cachedIdentity } from '../read/alias'
import { sourceIdentity } from '../read/key'
import { readingOf } from '../reading'
import { PdfSource } from '../source'
import { borrowNotes, finishNotes, keepNotes, readSucceeded } from '../noteSaving'
import type { Drafts, Request } from './protocol'

// The next reader can draw while a closing reader hands off its last edit.
let nextReader = 0
const closing = new Map<string, Map<number, Promise<void>>>()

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
  const reader = nextReader++
  const saves = new Set<Promise<unknown>>()
  let ended = false
  let borrowed: ReturnType<typeof borrowNotes>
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
    if (method === 'app.pdf.notes' || method === 'app.pdf.keepNotes') {
      const earlier = [...(closing.get(file) ?? [])].filter(([other]) => other < reader)
      if (earlier.length) await Promise.all(earlier.map(([, handoff]) => handoff))
      if (ended && method === 'app.pdf.notes') return
    }
    if (method === 'app.pdf.notes') {
      const result = await call(method, { ...params, file } as Params<typeof method>)
      readSucceeded(file)
      if (ended) return result
      borrowed ??= borrowNotes(file, result.notes, identity)
      return borrowed ? { ...result, notes: borrowed.notes, carried: true } : result
    }
    if (method === 'app.pdf.keepNotes') {
      const input = { ...params, file } as Params<typeof method>
      const pending = borrowed
      const saved = pending?.sending(input.notes)
      const answer = await keepNotes(input)
      if (saved?.() && borrowed === pending) borrowed = undefined
      return answer
    }
    const bound = method === 'app.pdf.reading'
    return call(method, (bound ? { ...params, file } : params) as Params<typeof method>)
  }
  function request(data: Request) {
    const result = run(data)
    if (data.kind === 'call' && data.method === 'app.pdf.keepNotes') {
      saves.add(result)
      const settled = () => { saves.delete(result) }
      void result.then(settled, settled)
    }
    return result
  }
  return Object.assign(request, {
    end(grace: Promise<void>) {
      ended = true
      let readers = closing.get(file)
      if (!readers) closing.set(file, readers = new Map())
      const handoffs = readers
      const handed = grace.then(async () => {
        await Promise.allSettled(saves)
        borrowed?.finish()
        handoffs.delete(reader)
        if (!handoffs.size) closing.delete(file)
      })
      handoffs.set(reader, handed)
    },
    finish({ notes }: Drafts) {
      finishNotes(file, notes, identity)
    },
  })
}
