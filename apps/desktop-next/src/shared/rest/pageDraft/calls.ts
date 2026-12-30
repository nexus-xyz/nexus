import { GatewayError } from '../../gateway'
import { defineRest, type Rest } from '../api'
import { parseFrame } from '../board'
import type { DraftEvent, PageNow } from '../pageDraft'
import { num, obj, seg, str, strings } from '../read'

const page = (id: string) => `/v1/pages/${seg(id)}`

/** How long one call waits for news, and how long a stream stays open when nobody asks for more. */
export const EAR = { wait: 20_000, idle: 60_000 }
const SOURCE_TIME = 30_000

function eventOf(block: string): DraftEvent | undefined {
  const { event, data } = parseFrame(block)
  if (!data || !['doc', 'awareness', 'version', 'preview', 'query'].includes(event)) return undefined
  const said = obj(JSON.parse(data))
  if (event === 'doc') return { type: 'doc', seed: num(said.seed) ?? 0, update: str(said.update) }
  if (event === 'awareness') return { type: 'awareness', update: str(said.update) }
  if (event === 'version') return { type: 'version', version: num(said.version) ?? 0, sha: str(said.contentSha256) }
  if (event === 'query') return { type: 'query', name: str(said.name), paramsKey: str(said.paramsKey), readAt: str(said.readAt) }
  return { type: 'preview', version: num(said.version) ?? 0, sha: str(said.contentSha256) }
}

/** One open stream. What comes between two calls waits here, so none of it is lost. */
class Ear {
  #events: DraftEvent[] = []
  #over: { error?: unknown } | undefined
  #wake = () => {}
  readonly #stop = new AbortController()
  #unused: ReturnType<typeof setTimeout> | undefined

  constructor(
    path: string,
    rest: Rest,
    private readonly gone: () => void,
  ) {
    void this.#read(path, rest).then(
      () => (this.#over = {}),
      (error: unknown) => (this.#over = { error }),
    ).finally(() => this.#wake())
  }

  async #read(path: string, rest: Rest) {
    let response: Response
    try {
      response = await fetch(`${rest.base}${path}`, { headers: { ...rest.headers('GET', path), accept: 'text/event-stream' }, signal: this.#stop.signal, cache: 'no-store' })
    } catch {
      throw new GatewayError("Couldn't reach Nexus. Check your internet connection and try again.", 0, null, null)
    }
    if (!response.ok || !response.body) throw new GatewayError(`Nexus answered ${response.status}.`, response.status, str(obj(obj(await response.json().catch(() => null)).error).code) || null, null)
    const reader = response.body.pipeThrough(new TextDecoderStream()).getReader()
    let text = ''
    for (;;) {
      const { done, value } = await reader.read()
      if (done) return
      text += value
      const blocks = text.split(/\r?\n\r?\n/)
      text = blocks.pop()!
      const events = blocks.flatMap((block) => eventOf(block) ?? [])
      if (!events.length) continue
      this.#events.push(...events)
      this.#wake()
    }
  }

  async next(): Promise<{ events: DraftEvent[]; ended: boolean }> {
    clearTimeout(this.#unused)
    if (!this.#events.length && !this.#over)
      await new Promise<void>((go) => {
        const timer = setTimeout(go, EAR.wait)
        this.#wake = () => (clearTimeout(timer), go())
      })
    const events = this.#events
    this.#events = []
    // What came before the end is told first.
    const over = events.length ? undefined : this.#over
    if (over) this.end()
    else this.#unused = setTimeout(() => this.end(), EAR.idle)
    if (over?.error) throw over.error
    return { events, ended: !!over }
  }

  end() {
    clearTimeout(this.#unused)
    this.#stop.abort()
    this.gone()
  }
}
const ears = new Map<string, Ear>()

export default defineRest<'pageDraft'>({
  'pageDraft.read': async ({ id }, rest) => {
    const draft = obj(await rest.get(`${page(id)}/doc`))
    return { seed: num(draft.seed), last: num(draft.last), updates: strings(draft.updates) }
  },
  'pageDraft.post': async ({ id, body }, rest) => void (await rest.post(`${page(id)}/doc`, body)),
  'pageDraft.latest': async ({ id }, rest): Promise<PageNow> => {
    const latest = obj(await rest.get(`${page(id)}/versions/latest`))
    return { version: num(latest.version) ?? 1, sha: str(latest.contentSha256) }
  },
  'pageDraft.source': async ({ id, version }, rest) => {
    // As bytes: read as an answer, a page that is a number or a list would come back written another way.
    const { data } = await rest.file(`${page(id)}/versions/${version}/source`, SOURCE_TIME)
    return new TextDecoder().decode(Uint8Array.from(atob(data), (char) => char.charCodeAt(0)))
  },
  'pageDraft.save': async ({ id, content, base }, rest) => {
    try {
      return num(obj(obj(await rest.post(`${page(id)}/versions`, { content, baseVersion: base })).version).version) ?? base + 1
    } catch (error) {
      if (error instanceof GatewayError && error.code === 'page_version_conflict') return undefined
      throw error
    }
  },
  'pageDraft.preview': async ({ id, content, base }, rest) => void (await rest.put(`${page(id)}/preview`, { baseVersion: base, content })),
  'pageDraft.hear': ({ id, ear }, rest) => {
    let one = ears.get(ear)
    if (!one) ears.set(ear, (one = new Ear(`${page(id)}/events`, rest, () => ears.delete(ear))))
    return one.next()
  },
  'pageDraft.hush': async ({ ear }) => ears.get(ear)?.end(),
})
