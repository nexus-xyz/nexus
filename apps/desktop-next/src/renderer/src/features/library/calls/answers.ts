import { call } from '@/services/platform'
import { listen } from '../edit/server'
import { callOf, fileOf, MOST, No, questionOf, queryOf, type Stored, storedOf, whyOf } from './words'

/** What a person is asked, once for a page: to pay for its AI, and to let it save what others see. */
export type Permission = 'ai' | 'shared'

export interface CallingPage {
  id: string
  /** The one on the screen, for its files. Undefined: the newest that the reader may open. */
  version?: number
  /** It has changes that are not saved. It loads again as somebody types, so it must not pay or save each time. */
  preview?: boolean
  /** Its window, and no other. */
  say(message: object): void
  /** Whether the person lets it. It waits for them. */
  may(what: Permission): Promise<boolean>
}

/** How many calls of one page may be open. */
const OPEN = { ai: 2, rest: 16 }
const WRITES = ['set', 'delete']

/** Answers what the code of one page in one frame asks. */
export class PageAnswers {
  #ai = 0
  #rest = 0
  readonly #over = new AbortController()
  #follows = false

  constructor(private readonly page: CallingPage) {}

  /** False: this is no call of a page. */
  hear(said: unknown): boolean {
    const asked = callOf(said)
    if (!asked) return false
    void this.#answer(asked.method, asked.params).then(
      (result) => this.#say({ id: asked.id, result }),
      (error: unknown) => {
        const { code, message } = whyOf(error, asked.method === 'complete' ? 'ai' : asked.method.startsWith('query') ? 'query' : 'storage')
        this.#say({ id: asked.id, error: { code, message } })
      },
    )
    return true
  }
  end() {
    this.#over.abort()
  }

  #say(message: object) {
    if (!this.#over.signal.aborted) this.page.say({ nexus: 1, ...message })
  }

  async #answer(method: string, params: unknown): Promise<unknown> {
    const { id, version, preview } = this.page
    if (method === 'complete') {
      const question = questionOf(params)
      if (preview) throw new No('preview')
      return this.#one('ai', async () => {
        if (!(await this.page.may('ai'))) throw new No('denied')
        // They left while it asked: nobody pays for an answer that no page gets.
        if (this.#over.signal.aborted) throw new No('failed')
        return call('pageCalls.complete', question)
      })
    }
    if (method === 'storage.get' || method === 'storage.set' || method === 'storage.delete' || method === 'storage.list') {
      const asked = storedOf(method.slice(8) as Stored['does'], params)
      if (preview && WRITES.includes(asked.does)) throw new No('preview')
      return this.#one('rest', async () => {
        if (asked.shared && WRITES.includes(asked.does) && !(await this.page.may('shared'))) throw new No('cancelled')
        return this.#storage(asked)
      })
    }
    if (method === 'fs.readFile') {
      const { name, text } = fileOf(params)
      return this.#one('rest', async () => {
        const { type, data } = await call('pageCalls.file', { id, name, version })
        const bytes = Uint8Array.from(atob(data), (letter) => letter.charCodeAt(0))
        // A workbook is the one kind that is no text.
        return text || !type.endsWith('.sheet') ? new TextDecoder().decode(bytes) : bytes
      })
    }
    if (method === 'query') {
      const { name, values } = queryOf(params)
      return this.#one('rest', () =>
        call('pageCalls.run', { id, name, values }).catch((error: unknown) => {
          // No error: the page shows itself without rows until its owner approves the query, and then hears of them.
          if (whyOf(error, 'query').code === 'page_query_pending') return { columns: [], rows: [], truncated: false, readAt: null, pending: true }
          throw error
        }),
      )
    }
    if (method === 'query.subscribe') {
      this.#follow()
      return true
    }
    throw new No('unknown_method')
  }

  async #one<T>(kind: 'ai' | 'rest', run: () => Promise<T>): Promise<T> {
    const count = (by: number) => (kind === 'ai' ? (this.#ai += by) : (this.#rest += by))
    if (count(1) > OPEN[kind]) {
      count(-1)
      throw new No('busy')
    }
    try {
      return await run()
    } finally {
      count(-1)
    }
  }

  async #storage(asked: Stored): Promise<unknown> {
    const { shared } = asked
    const at = { id: this.page.id, scope: shared ? ('shared' as const) : ('personal' as const) }
    if (asked.does === 'list') {
      const { prefix } = asked
      const keys: string[] = []
      let cursor: string | undefined
      do {
        const more = await call('pageCalls.list', { ...at, prefix, cursor })
        keys.push(...more.keys)
        cursor = more.next
      } while (cursor && keys.length < MOST.keys && !this.#over.signal.aborted)
      return { keys: keys.slice(0, MOST.keys), prefix, shared }
    }
    const { key } = asked
    if (asked.does === 'set') {
      await call('pageCalls.set', { ...at, key, value: asked.value })
      return { key, value: asked.value, shared }
    }
    if (asked.does === 'delete') return { key, deleted: await call('pageCalls.delete', { ...at, key }), shared }
    const value = await call('pageCalls.get', { ...at, key })
    return value === null ? null : { key, value, shared }
  }

  /** From now on the page hears when one of its queries has new rows. */
  #follow() {
    if (this.#follows) return
    this.#follows = true
    void listen(
      this.page.id,
      {
        hears: () => {},
        events: (events) => {
          for (const event of events) if (event.type === 'query') this.#say({ event: 'query', data: { name: event.name, paramsKey: event.paramsKey, readAt: event.readAt } })
        },
      },
      this.#over.signal,
    )
  }
}
