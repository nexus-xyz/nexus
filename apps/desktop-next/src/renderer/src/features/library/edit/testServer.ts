import { afterEach } from 'vitest'
import type { DraftBody, DraftEvent } from '@shared/rest/pageDraft'
import type { Content } from './content'
import { Draft, type DraftServer, type Keep, shaOf, type Times } from './draft'

// Gateway in memory, for the tests of what people edit together.

export const away = () => Object.assign(new Error("Couldn't reach Nexus."), { status: 0 })

/** Gateway in memory: one page's versions, its draft's parts, and the news to every editor in order. */
export class Server {
  parts: { id: number; seed: number; update: string }[] = []
  previews: { content: string; base: number }[] = []
  readonly #editors = new Map<Draft, { off: boolean; deaf: boolean }>()
  #next = 1
  constructor(readonly versions: string[]) {}

  #tell = (event: DraftEvent) => this.#editors.forEach(({ off, deaf }, one) => off || deaf || one.receive(event))
  async write(text: string): Promise<number> {
    this.versions.push(text)
    const version = this.versions.length
    this.#tell({ type: 'version', version, sha: await shaOf(text) })
    return version
  }
  /** The cable of one editor. */
  cut = (one: Draft, off: boolean) => void (this.#editors.get(one)!.off = off)

  /** The stream of an editor that began `deaf` opens. */
  opens(one: Draft): void {
    this.#editors.get(one)!.deaf = false
    one.listens(true)
  }

  for(line: { off: boolean }): DraftServer {
    const up = () => {
      if (line.off) throw away()
    }
    return {
      read: async () => (up(), { seed: this.parts[0]?.seed, last: this.parts.at(-1)?.id, updates: this.parts.map((part) => part.update) }),
      post: async (body: DraftBody) => {
        up()
        if ('awareness' in body) return this.#tell({ type: 'awareness', update: body.awareness })
        const seed = this.parts[0]?.seed
        if (seed !== undefined && body.seed < seed) throw Object.assign(new Error('stale'), { status: 409, code: 'page_doc_stale' })
        if (seed !== undefined && body.seed > seed) this.parts = []
        if (body.upTo !== undefined) this.parts = this.parts.filter(({ id }) => id > body.upTo!)
        this.parts.push({ id: this.#next++, seed: body.seed, update: body.update })
        if (!body.snapshot) this.#tell({ type: 'doc', seed: body.seed, update: body.update })
      },
      latest: async () => (up(), { version: this.versions.length, sha: await shaOf(this.versions.at(-1)!) }),
      source: async (version) => (up(), this.versions[version - 1]!),
      save: async (content, base) => (up(), base === this.versions.length ? this.write(content) : undefined),
      preview: async (content, base) => (up(), void this.previews.push({ content, base })),
    }
  }

  async edit({ keep, off = false, deaf = false, content, ...times }: Partial<Times> & { keep?: Keep; off?: boolean; deaf?: boolean; content?: Content } = {}): Promise<Draft> {
    const line = { off, deaf }
    const one = new Draft(this.for(line), { name: 'Ana', color: 'blue' }, keep, { flush: 0, pause: 0, look: 0, lookBlind: 0, preview: 0, retry: 0, ...times }, content)
    this.#editors.set(one, line)
    open.push(one)
    await one.start()
    return one
  }
}
export const open: Draft[] = []
afterEach(async () => void (await Promise.all(open.splice(0).map((one) => one.stop().catch(() => {})))))

export const settled = (...all: Draft[]) => Promise.all(all.map((one) => one.settled()))
/** Until nothing changes any more: a merge is a version, which can be merged onto once more. */
export async function quiet(server: Server, ...all: Draft[]) {
  for (let round = 0; round < 20; round++) {
    const now = () => `${server.versions.length} ${all.map((one) => one.text).join('|')}`
    const was = now()
    await settled(...all)
    await new Promise((go) => setTimeout(go, 1))
    await settled(...all)
    if (now() === was && all.every((one) => one.base === server.versions.length)) return
  }
}
