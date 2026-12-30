import { afterEach, expect, it } from 'vitest'
import * as Y from 'yjs'
import type { DraftBody, DraftEvent } from '@shared/rest/pageDraft'
import { Draft, type DraftServer, fromBase64Url, type Keep, shaOf, startOf, type Times, toBase64Url, type Unsent } from './draft'

const away = () => Object.assign(new Error("Couldn't reach Nexus."), { status: 0 })

/** Gateway in memory: one page's versions, its draft's parts, and the news to every editor in order. */
class Server {
  parts: { id: number; seed: number; update: string }[] = []
  previews: { content: string; base: number }[] = []
  readonly #editors = new Map<Draft, { off: boolean }>()
  #next = 1
  constructor(readonly versions: string[]) {}

  #tell = (event: DraftEvent) => this.#editors.forEach(({ off }, one) => off || one.receive(event))
  async write(text: string): Promise<number> {
    this.versions.push(text)
    const version = this.versions.length
    this.#tell({ type: 'version', version, sha: await shaOf(text) })
    return version
  }
  /** The cable of one editor. */
  cut = (one: Draft, off: boolean) => void (this.#editors.get(one)!.off = off)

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

  async edit({ keep, off = false, ...times }: Partial<Times> & { keep?: Keep; off?: boolean } = {}): Promise<Draft> {
    const line = { off }
    const one = new Draft(this.for(line), { name: 'Ana', color: '#30bced' }, keep, { flush: 0, pause: 0, look: 0, lookBlind: 0, preview: 0, retry: 0, ...times })
    this.#editors.set(one, line)
    open.push(one)
    await one.start()
    return one
  }
}
const open: Draft[] = []
afterEach(async () => void (await Promise.all(open.splice(0).map((one) => one.stop().catch(() => {})))))

const type = (one: Draft, at: number, words: string) => one.doc.getText('source').insert(at, words)
const settled = (...all: Draft[]) => Promise.all(all.map((one) => one.settled()))
/** Until nothing changes any more: a merge is a version, which can be merged onto once more. */
async function quiet(server: Server, ...all: Draft[]) {
  for (let round = 0; round < 20; round++) {
    const now = () => `${server.versions.length} ${all.map((one) => one.text).join('|')}`
    const was = now()
    await settled(...all)
    await new Promise((go) => setTimeout(go, 1))
    await settled(...all)
    if (now() === was && all.every((one) => one.base === server.versions.length)) return
  }
}
/** What a device keeps, also after the window is gone. */
const device = () => {
  const kept: { now?: Unsent } = {}
  return { kept, keep: { read: () => kept.now, write: (unsent) => void (kept.now = unsent) } satisfies Keep }
}

it('has one text for two who type at once, and for one who comes later', async () => {
  const server = new Server(['hello'])
  const [a, b] = [await server.edit(), await server.edit()]
  type(a, 5, ' world')
  type(b, 0, 'Hi, ')
  await Promise.all([a.flush(), b.flush()])
  await settled(a, b)
  expect([a.text, b.text, (await server.edit()).text]).toEqual(['Hi, hello world', 'Hi, hello world', 'Hi, hello world'])
})

it('starts as the page on the website starts it, byte for byte', async () => {
  // Made by the website's own editor (`seedUpdate('<h1>Q3</h1>\n', 4)`).
  expect(toBase64Url(await startOf('<h1>Q3</h1>\n', 4))).toBe(WEBSITE)
  const doc = new Y.Doc()
  Y.applyUpdate(doc, fromBase64Url(WEBSITE))
  expect([doc.getText('source').toString(), doc.getMap('meta').get('base')]).toEqual(['<h1>Q3</h1>\n', 4])
})
const WEBSITE = 'AQMAAAQBBnNvdXJjZQw8aDE-UTM8L2gxPgooAQRtZXRhBGJhc2UBfQQoAQRtZXRhB2Jhc2VTaGEBd0A3M2FhZTM1ODNiYWJkYjdhNDYwNzY3MWVjNzY4NDEyMTE3MzVlZjIzM2JiY2IyYmMxNzM3Y2M2YzBlMmVlNjgzAA'

it('goes on after a save, and starts over from a version that came from elsewhere', async () => {
  const server = new Server(['<h1>Q3</h1>'])
  const [a, b] = [await server.edit(), await server.edit()]
  type(a, 11, '<p>draft</p>')
  expect(await a.save()).toBe('saved')
  await settled(a, b)
  expect([server.versions.length, a.base, b.base, b.text]).toEqual([2, 2, 2, '<h1>Q3</h1><p>draft</p>'])
  expect(await b.save()).toBe('same')
  await server.write('<h1>From Nexus</h1>')
  await settled(a, b)
  expect([a.text, b.text, a.seed, b.seed]).toEqual(['<h1>From Nexus</h1>', '<h1>From Nexus</h1>', 3, 3])
  type(a, 0, '<!-- 1 -->')
  await a.flush()
  await settled(a, b)
  expect([b.text, server.parts.every(({ seed }) => seed === 3)]).toEqual(['<!-- 1 --><h1>From Nexus</h1>', true])
})

it('has both when an agent writes a version beside what a person types', async () => {
  const page = '<h1 class="t">Q3 plan</h1>\n<p>Draft</p>\n'
  const server = new Server([page])
  const [person, other] = [await server.edit(), await server.edit()]
  type(person, page.indexOf('</h1>'), ' for launch')
  await person.flush()
  await settled(person, other)
  // One edit the server knows, and one it does not.
  type(person, person.text.indexOf('Draft'), 'Rough ')
  await server.write('<h1 class="t big">Q3 plan</h1>\n<p>Draft</p>\n<p>More</p>\n')
  await quiet(server, person, other)
  const both = '<h1 class="t big">Q3 plan for launch</h1>\n<p>Rough Draft</p>\n<p>More</p>\n'
  expect([server.versions.at(-1), person.text, other.text, person.dirty]).toEqual([both, both, both, false])
})

it('saves by itself after a pause, and shows readers the text before that', async () => {
  const server = new Server(['hello'])
  const a = await server.edit({ pause: 40, preview: 5 })
  type(a, 5, '!')
  await expect.poll(() => server.previews).toEqual([{ content: 'hello!', base: 1 }])
  await expect.poll(() => server.versions).toEqual(['hello', 'hello!'])
  expect([a.base, a.dirty]).toEqual([2, false])
})

it('two who save at once make no version twice', async () => {
  const server = new Server(['hello'])
  const [a, b] = [await server.edit(), await server.edit()]
  type(a, 5, '!')
  await a.flush()
  await settled(a, b)
  await Promise.all([a.save(), b.save()])
  await quiet(server, a, b)
  await Promise.all([a.save(), b.save()])
  expect(server.versions).toEqual(['hello', 'hello!'])
})

it('keeps typing while the server is away, and sends it all when it is back', async () => {
  const server = new Server(['hello'])
  const { kept, keep } = device()
  const a = await server.edit({ keep, flush: 1, retry: 5, pause: 20, lookBlind: 10 })
  const b = await server.edit({ pause: 20 })
  server.cut(a, true)
  type(a, 5, ' from the train')
  await expect.poll(() => a.offline).toBe(true)
  expect(kept.now?.seed).toBe(1)
  type(b, 0, 'Oh, ')
  await b.flush()
  server.cut(a, false)
  await expect.poll(() => server.versions.at(-1)).toBe('Oh, hello from the train')
  await quiet(server, a, b)
  expect([a.text, b.text, a.offline, kept.now]).toEqual(['Oh, hello from the train', 'Oh, hello from the train', false, undefined])
})

it('has the text after a reload with no connection, also when the page changed since', async () => {
  const server = new Server(['one\ntwo\n'])
  const { kept, keep } = device()
  const first = await server.edit({ keep })
  server.cut(first, true)
  type(first, 3, ', mine')
  // The window goes away with no chance to send.
  first.hold()
  expect(kept.now).toBeDefined()
  const again = await server.edit({ keep })
  expect([again.text, again.dirty]).toEqual(['one, mine\ntwo\n', true])
  expect(await again.save()).toBe('saved')
  expect([server.versions.at(-1), kept.now]).toEqual(['one, mine\ntwo\n', undefined])

  server.cut(again, true)
  type(again, again.text.indexOf('two') + 3, ', mine too')
  again.hold()
  await server.write('one, mine\ntwo\nthree\n')
  await (await server.edit()).flush()
  const late = await server.edit({ keep })
  await quiet(server, late)
  expect([late.text, server.versions.at(-1), kept.now]).toEqual(['one, mine\ntwo, mine too\nthree\n', 'one, mine\ntwo, mine too\nthree\n', undefined])
})

it('does not bring back what this device kept once the page has it', async () => {
  const server = new Server(['one\n'])
  const { kept, keep } = device()
  const a = await server.edit({ keep })
  type(a, 0, 'X')
  a.hold()
  await a.flush()
  expect(kept.now).toBeUndefined()
})

it('saves the last letters when the person is done at once, and says when it could not', async () => {
  const server = new Server(['hello'])
  const a = await server.edit()
  type(a, 5, '!')
  expect(await a.stop()).toBe(true)
  expect(server.versions).toEqual(['hello', 'hello!'])
  const { kept, keep } = device()
  const b = await server.edit({ keep })
  server.cut(b, true)
  type(b, 6, '?')
  expect([await b.stop(), kept.now?.seed]).toEqual([false, 1])
})

it('says why the server refuses a text, and keeps it', async () => {
  const server = new Server(['hello'])
  const line = server.for({ off: false })
  const a = new Draft({ ...line, save: () => Promise.reject(Object.assign(new Error('This page is too large.'), { status: 413 })) }, { name: 'Ana', color: '#30bced' }, undefined, { flush: 1, pause: 5, lookBlind: 0, preview: 0, retry: 0 })
  open.push(a)
  await a.start()
  type(a, 5, '!')
  await expect.poll(() => a.problem).toBe('This page is too large.')
  expect([a.text, a.dirty, a.offline]).toEqual(['hello!', true, false])
})

/** A server that takes no text with "secret" in it. */
const strict = (server: Server) => {
  const all = server.for.bind(server)
  server.for = (line) => ({ ...all(line), save: (content, base) => (content.includes('secret') ? Promise.reject(Object.assign(new Error('It looks like a password.'), { status: 422 })) : all(line).save(content, base)) })
  return server
}

it('keeps edits the server refuses when an agent writes a version, and saves both once they are changed', async () => {
  const server = strict(new Server(['one\ntwo\n']))
  const a = await server.edit()
  type(a, 3, ' secret')
  await a.flush()
  await server.write('one\ntwo\nthree\n')
  await settled(a)
  expect([a.text, a.problem]).toEqual(['one secret\ntwo\n', 'It looks like a password.'])
  a.doc.getText('source').delete(4, 6)
  type(a, 4, 'word')
  a.look()
  await quiet(server, a)
  expect([server.versions.at(-1), a.text, a.problem]).toEqual(['one word\ntwo\nthree\n', 'one word\ntwo\nthree\n', undefined])
})

it('opens with the edits this device kept also when the server refuses them', async () => {
  const server = strict(new Server(['one\ntwo\n']))
  const { keep } = device()
  const a = await server.edit({ keep })
  server.cut(a, true)
  type(a, 3, ' secret')
  a.hold()
  await server.write('one\ntwo\nthree\n')
  await (await server.edit()).flush()
  const again = await server.edit({ keep })
  expect([again.text, again.dirty]).toEqual(['one secret\ntwo\nthree\n', true])
})

it('loses nothing when an agent writes many versions while a person types', async () => {
  const server = new Server(['one\ntwo\n'])
  const a = await server.edit({ pause: 30 })
  for (let n = 1; n <= 6; n++) {
    type(a, a.text.indexOf('\n'), ` ${n}`)
    await server.write(`${server.versions.at(-1)}agent ${n}\n`)
    await settled(a)
  }
  await expect.poll(() => server.versions.at(-1)).toMatch(/^one 1 2 3 4 5 6\ntwo\n/)
  await quiet(server, a)
  expect(a.text).toBe(`one 1 2 3 4 5 6\ntwo\n${[1, 2, 3, 4, 5, 6].map((n) => `agent ${n}\n`).join('')}`)
})
