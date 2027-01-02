import { applyAwarenessUpdate, Awareness, encodeAwarenessUpdate, removeAwarenessStates } from 'y-protocols/awareness'
import * as Y from 'yjs'
import type { DraftBody, DraftEvent, PageNow, StoredDraft } from '@shared/rest/pageDraft'
import { asText, type Content } from './content'

// One person's copy of a page's shared draft. Everybody who edits the page has the same Yjs document: it holds the page
// as its format does (./content.ts), and `meta` says which version it is built on. The page on the website speaks the same, so what stands in the
// document, and how it starts, are a contract.
//
// - It starts from a version's source, and every editor makes that start byte for byte the same (as Yjs client 0), so
//   two who begin at once do not have the text twice.
// - What is typed goes out in small parts, and the others' parts come on the page's stream. Now and then the whole
//   draft is read again, for what the stream missed.
// - A pause saves it as the page's next version. Before that the editor notes the text's hash in the draft
//   (`claim:<sha>`), so that the others know the new version as their own draft and go on.
// - A version that nobody claimed came from elsewhere: an agent, or somebody who restored one. The draft starts over
//   from it. Edits that no version holds are first merged onto it and saved as the version after it.
// - What could not go out is also kept on this device, and goes out when the page is edited again.

export interface DraftServer {
  read(): Promise<StoredDraft>
  post(body: DraftBody): Promise<void>
  latest(): Promise<PageNow>
  source(version: number): Promise<string>
  /** The number of the new version, or undefined: another one came first. */
  save(content: string, base: number): Promise<number | undefined>
  preview(content: string, base: number): Promise<void>
}
/** Edits that have not reached the server: the whole document, and the version it started from. */
export interface Unsent {
  seed: number
  state: string
}
/** Where this device keeps them. */
export interface Keep {
  read(): Unsent | undefined
  write(unsent: Unsent | undefined): void
}
export interface Times {
  /** How long typed letters gather. */
  flush: number
  /** From the last letter to a new version. */
  pause: number
  /** Between two looks at the whole draft, when the stream tells of changes and when it does not. */
  look: number
  lookBlind: number
  preview: number
  retry: number
}
const TIMES: Times = { flush: 300, pause: 5_000, look: 20_000, lookBlind: 3_000, preview: 1_000, retry: 2_000 }

/** Gateway takes no larger update; a larger one goes as the whole draft. */
const MAX_UPDATE = 256 * 1024
/** A draft of more parts than this is stored again as one. */
const MANY_PARTS = 100
/** How often one draft merges itself onto versions from elsewhere before it waits a pause: two that merge must not chase each other. */
const MAX_CARRIES = 3

/** What came from the server is not sent back. */
const REMOTE = Symbol('remote')

export const toBase64Url = (bytes: Uint8Array): string => {
  let text = ''
  for (let at = 0; at < bytes.length; at += 0x8000) text += String.fromCharCode(...bytes.subarray(at, at + 0x8000))
  return btoa(text).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}
export const fromBase64Url = (text: string) => Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/')), (char) => char.charCodeAt(0))
export const shaOf = async (text: string) => Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text))), (byte) => byte.toString(16).padStart(2, '0')).join('')

/** The start of a draft: the same bytes in every editor. */
export async function startOf(source: string, version: number, content: Content = asText): Promise<Uint8Array> {
  const sha = await shaOf(source)
  const doc = new Y.Doc()
  doc.clientID = 0
  doc.transact(() => {
    content.seed(doc, source)
    const meta = doc.getMap('meta')
    meta.set('base', version)
    meta.set('baseSha', sha)
  })
  const start = Y.encodeStateAsUpdate(doc)
  doc.destroy()
  return start
}

/** `status` 0: the server was not reached. Those, and a busy server, pass by themselves. */
const passes = (error: unknown) => {
  const { status } = (error ?? {}) as { status?: unknown }
  return typeof status !== 'number' || status === 0 || status === 408 || status === 429 || status >= 500
}
const codeOf = (error: unknown) => (error as { code?: unknown } | null)?.code

export type Saved = 'saved' | 'same' | 'conflict' | 'offline'

export class Draft {
  /** Another one after the draft started over: `subscribe` tells. */
  doc = new Y.Doc()
  awareness = new Awareness(this.doc)
  /** The version it started from. */
  seed = 0
  /** This person has edits that no version holds. */
  dirty = false
  saving = false
  /** The server is out of reach. The edits wait here. */
  offline = false
  /** Why the server refused the edits, until it takes them. */
  problem?: string
  /** The stream tells of changes. */
  hears = false
  #last: number | undefined
  #pending: Uint8Array[] = []
  #work: Promise<void> = Promise.resolve()
  #posting: Promise<boolean> = Promise.resolve(true)
  readonly #timers = new Map<string, ReturnType<typeof setTimeout>>()
  #looks: ReturnType<typeof setInterval> | undefined
  #looked = 0
  readonly #listeners = new Set<() => void>()
  #stopped = false
  /** The merge this editor saved last, and the draft it was made of: only what came after that is new. */
  #carried: { sha: string; from: string } | undefined
  #carries = 0
  #kept = false
  readonly #times: Times

  constructor(
    private readonly server: DraftServer,
    private readonly user: { name: string; color: string },
    private readonly keep: Keep = { read: () => undefined, write: () => {} },
    times: Partial<Times> = {},
    private readonly content: Content = asText,
  ) {
    this.#times = { ...TIMES, ...times }
  }

  get text(): string {
    return this.content.read(this.doc)
  }
  /** The version the text is built on. */
  get base(): number {
    return this.#meta.get('base') as number
  }
  get #meta(): Y.Map<unknown> {
    return this.doc.getMap('meta')
  }

  /** Whether a version holds the text as it is. */
  async saved(): Promise<boolean> {
    return !this.dirty && !this.saving && (await shaOf(this.text)) === this.#meta.get('baseSha')
  }
  /** Whether the text says more than the version it is built on. That one can say the same in other letters. */
  async #edited(): Promise<boolean> {
    const { content, text } = this
    if ((await shaOf(text)) === this.#meta.get('baseSha')) return false
    return !content.tidy || content.tidy(await this.server.source(this.base)) !== text
  }
  #tidy = (source: string) => this.content.tidy?.(source) ?? source
  /** Shows the text to readers now, and not in a moment. */
  show = () => this.server.preview(this.text, this.base)

  /** Resolves once the text is there. */
  start(): Promise<void> {
    const { look, lookBlind } = this.#times
    if (lookBlind) this.#looks = setInterval(() => (!this.hears || Date.now() - this.#looked >= look) && this.look(), lookBlind)
    return this.#next(() => this.#join())
  }

  /** `yes`: the stream tells of changes from now on. What was said before that is read. Nobody keeps who is here, so that is told again. */
  listens(yes: boolean): void {
    const begins = yes && !this.hears
    this.hears = yes
    if (!begins) return
    this.look()
    // One that is not open yet tells it as it opens.
    if (this.seed) void this.#tellCursor()
  }

  /** Reads the whole draft again, for what the stream missed. */
  look(): void {
    this.#looked = Date.now()
    void this.#next(() => this.#read()).catch(() => {})
  }

  receive(event: DraftEvent): void {
    void this.#next(async () => {
      if (event.type === 'doc') {
        if (event.seed === this.seed) Y.applyUpdate(this.doc, fromBase64Url(event.update), REMOTE)
        else if (event.seed > this.seed) await this.#rejoin(event.seed)
      } else if (event.type === 'awareness') applyAwarenessUpdate(this.awareness, fromBase64Url(event.update), REMOTE)
      else if (event.type === 'version') await this.#version(event)
    }).catch(() => {})
  }

  /** Sends what was typed, in order. False: some of it still waits. */
  flush(): Promise<boolean> {
    return (this.#posting = this.#posting.then(() => this.#send()))
  }

  /** Writes the text as the next version. Throws when the server refuses the text. */
  save(): Promise<Saved> {
    const run = this.#save()
    this.#saves = run.catch(() => {})
    return run
  }
  #saves: Promise<unknown> = Promise.resolve()
  async #save(): Promise<Saved> {
    const { doc, text } = this
    const sha = await shaOf(text)
    if (doc !== this.doc) return 'conflict'
    if (sha === this.#meta.get('baseSha')) {
      this.#set({ dirty: false })
      return 'same'
    }
    const { base } = this
    this.#set({ saving: true, dirty: false })
    try {
      this.#meta.set(`claim:${sha}`, base + 1)
      // The others know of the claim before they hear of the version.
      if (!(await this.flush())) {
        this.dirty = true
        this.#again('pause', this.#times.pause, this.#pause)
        return 'offline'
      }
      const version = await this.server.save(text, base)
      if (version === undefined) {
        // By the next pause the news of the other version has come, and the draft goes on from there.
        this.dirty = true
        this.#again('pause', this.#times.pause, this.#pause)
        return 'conflict'
      }
      if (doc === this.doc) this.#settle({ version, sha })
      this.problem = undefined
      return 'saved'
    } catch (error) {
      this.dirty = true
      if (!passes(error)) {
        this.problem = (error as Error).message
        throw error
      }
      this.offline = true
      this.#again('pause', this.#times.pause, this.#pause)
      return 'offline'
    } finally {
      this.#set({ saving: false })
    }
  }

  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener)
    return () => this.#listeners.delete(listener)
  }

  /** All that came and went so far is dealt with. */
  async settled(): Promise<void> {
    await this.#work
    await this.#posting
  }

  /** The window goes away now: what is still on its way stays on this device. */
  hold(): void {
    if (this.#pending.length || this.#sending) this.#store()
  }

  /** Leaves. The last edits are saved first; false: they are kept on this device. */
  async stop(): Promise<boolean> {
    this.#stopped = true
    clearInterval(this.#looks)
    this.#timers.forEach(clearTimeout)
    this.#timers.clear()
    this.#listeners.clear()
    this.hold()
    await this.#work
    await this.#saves
    const saved = this.dirty ? await this.save().catch(() => 'offline' as const) : undefined
    const sent = await this.flush()
    removeAwarenessStates(this.awareness, [this.doc.clientID], 'leave')
    if (this.seed) await this.#tellCursor()
    this.awareness.destroy()
    this.doc.destroy()
    return sent && saved !== 'offline'
  }

  #next(work: () => Promise<void>): Promise<void> {
    const next = this.#work.then(work)
    this.#work = next.catch(() => {})
    return next
  }
  #set(now: Partial<Pick<Draft, 'dirty' | 'saving' | 'offline' | 'problem'>>) {
    Object.assign(this, now)
    this.#listeners.forEach((tell) => tell())
  }
  #later(name: string, ms: number, work: () => void): void {
    if (ms <= 0 || this.#stopped || this.#timers.has(name)) return
    this.#timers.set(
      name,
      setTimeout(() => (this.#timers.delete(name), work()), ms),
    )
  }
  #again(name: string, ms: number, work: () => void): void {
    clearTimeout(this.#timers.get(name))
    this.#timers.delete(name)
    this.#later(name, ms, work)
  }

  /** Opens the stored draft, or starts one from the latest version. `least`: an older draft than that is over. */
  async #join(least = 0): Promise<void> {
    // One that starts over has its edits in a version by now.
    this.#forget()
    const unsent = this.keep.read()
    const [stored, latest] = await Promise.all([this.server.read(), this.server.latest()])
    const goesOn = stored.seed !== undefined && stored.seed >= least
    const seed = goesOn ? stored.seed! : Math.max(least, latest.version)
    let refused: { onto: string; text: string } | undefined
    if (unsent && unsent.seed < seed) {
      const brought = await this.#bring(unsent)
      if (brought === true) return this.#join()
      this.#kept = true
      if (brought) refused = brought
      else this.#forget()
    }
    await this.#open(seed, goesOn ? stored.updates : [])
    this.#last = goesOn ? stored.last : undefined
    if (unsent?.seed === seed) {
      this.#kept = true
      // As if typed now, so it goes out. What the server has of it already changes nothing.
      Y.applyUpdate(this.doc, fromBase64Url(unsent.state))
      if (!this.#pending.length) this.#forget()
    }
    await this.#version(latest)
    // The person sees what the server does not take, and can change it.
    if (refused) this.type(this.content.merge(refused.onto, refused.text, this.text))
    // A draft can hold edits of somebody who closed before a pause. Whoever comes next saves them.
    const { doc } = this
    const dirty = await this.#edited()
    if (doc !== this.doc || dirty === this.dirty) return
    this.#set({ dirty })
    if (dirty) this.#again('pause', this.#times.pause, this.#pause)
  }

  /** Edits typed in a draft that is over since go onto the page's latest version. False: that version has them already. A text: the server refused it. */
  async #bring({ seed, state }: Unsent): Promise<boolean | { onto: string; text: string }> {
    const was = new Y.Doc()
    for (const update of [await startOf(await this.server.source(seed), seed, this.content), fromBase64Url(state)]) Y.applyUpdate(was, update)
    const ours = this.content.read(was)
    const before = await this.server.source(was.getMap('meta').get('base') as number)
    was.destroy()
    // Somebody who writes at the same moment can come first.
    for (let tries = 0; ; tries++) {
      const { version } = await this.server.latest()
      const theirs = await this.server.source(version)
      const merged = this.content.merge(before, ours, theirs)
      if (merged === this.#tidy(theirs)) return false
      try {
        if ((await this.server.save(merged, version)) !== undefined) return true
      } catch (error) {
        if (passes(error)) throw error
        return { onto: theirs, text: merged }
      }
      if (tries > 4) throw new Error("Couldn't add the edits this device kept. Try again.")
    }
  }

  /** Makes the text this one, as if typed. */
  type = (next: string): void => this.content.write(this.doc, next)

  async #open(seed: number, updates: readonly string[]): Promise<void> {
    const start = await startOf(await this.server.source(seed), seed, this.content)
    this.awareness.destroy()
    this.doc.destroy()
    this.#pending = []
    this.#carried = undefined
    this.#carries = 0
    const doc = new Y.Doc()
    for (const update of [start, ...updates.map(fromBase64Url)]) Y.applyUpdate(doc, update, REMOTE)
    doc.on('update', (update: Uint8Array, origin: unknown) => {
      if (origin === REMOTE) return
      this.#pending.push(update)
      this.#later('flush', this.#times.flush, () => void this.flush())
    })
    const meta = doc.getMap('meta')
    doc.on('afterTransaction', ({ origin, changed }: Y.Transaction) => {
      if (origin === REMOTE || ![...changed.keys()].some((type) => (type as unknown) !== meta)) return
      if (!this.dirty) this.#set({ dirty: true })
      this.#again('pause', this.#times.pause, this.#pause)
      this.#later('preview', this.#times.preview, () => void this.server.preview(this.text, this.base).catch(() => {}))
    })
    meta.observe(() => this.#set({}))
    const awareness = new Awareness(doc)
    awareness.setLocalStateField('user', this.user)
    // Somebody new has heard of nobody yet: they get an answer.
    awareness.on('update', ({ added }: { added: number[] }, origin: unknown) => (origin !== REMOTE || added.length > 0) && this.#later('cursor', this.#times.flush, () => void this.#tellCursor()))
    this.doc = doc
    this.awareness = awareness
    this.seed = seed
    this.#set({ dirty: false })
    void this.#tellCursor()
  }

  /** The page has a new version: this draft's own, or one from elsewhere. */
  async #version(now: PageNow): Promise<void> {
    if (now.version <= this.base) return
    // The claim can be in a part that the stream missed.
    if (!this.#claimed(now.sha)) await this.#read(false)
    if (now.version <= this.base) return
    if (this.#claimed(now.sha)) this.#settle(now)
    else if (!(await this.#carry(now))) await this.#join(now.version)
  }

  /** The draft started over elsewhere. */
  async #rejoin(seed = 0): Promise<void> {
    await this.#version(await this.server.latest())
    if (seed === 0 || seed > this.seed) await this.#join(seed)
  }

  /** Saves this draft's edits merged onto a version from elsewhere. False: there are none, or it already has them. */
  async #carry({ version, sha }: PageNow): Promise<boolean> {
    const { doc } = this
    if (!(await this.#edited())) return false
    const before = this.#carried?.sha === sha ? this.#carried.from : await this.server.source(this.base)
    const theirs = await this.server.source(version)
    if (doc !== this.doc) return true
    const ours = this.text
    const merged = this.content.merge(before, ours, theirs)
    if (merged === this.#tidy(theirs)) return false
    if (this.#carries >= MAX_CARRIES) {
      this.#later('carry', this.#times.pause, () => ((this.#carries = 0), this.look()))
      return true
    }
    this.#carries++
    const was = this.#carried
    this.#carried = { sha: await shaOf(merged), from: ours }
    try {
      await this.server.save(merged, version)
      this.#set({ problem: undefined })
    } catch (error) {
      // Not taken: the edits stay on screen, and a look or the next pause tries again.
      this.#carried = was
      if (passes(error)) throw error
      this.#set({ problem: (error as Error).message })
    }
    return true
  }

  #claimed = (sha: string) => this.#meta.has(`claim:${sha}`) || this.#meta.get('baseSha') === sha

  #settle({ version, sha }: PageNow): void {
    const meta = this.#meta
    if (version <= this.base) return
    this.doc.transact(() => {
      meta.set('base', version)
      meta.set('baseSha', sha)
      for (const [key, value] of [...meta.entries()]) if (key.startsWith('claim:') && (value as number) <= version) meta.delete(key)
    })
  }

  /** `follows`: also when the draft started over, or the page has a version nobody told of. */
  async #read(follows = true): Promise<void> {
    const stored = await this.server.read()
    if (stored.seed !== undefined && stored.seed > this.seed) return follows ? this.#rejoin(stored.seed) : undefined
    if (stored.seed === this.seed) {
      for (const update of stored.updates) Y.applyUpdate(this.doc, fromBase64Url(update), REMOTE)
      this.#last = stored.last
      if (stored.updates.length > MANY_PARTS) await this.server.post({ seed: this.seed, update: toBase64Url(Y.encodeStateAsUpdate(this.doc)), snapshot: true, upTo: stored.last }).catch(() => {})
    }
    if (follows) await this.#version(await this.server.latest())
  }

  #sending = false
  async #send(): Promise<boolean> {
    if (!this.#pending.length) return true
    const { seed, doc } = this
    const pending = this.#pending
    this.#pending = []
    this.#sending = true
    const update = Y.mergeUpdates(pending)
    // As the whole draft it takes the place of the parts this editor has read.
    const body = update.byteLength <= MAX_UPDATE ? { seed, update: toBase64Url(update) } : { seed, update: toBase64Url(Y.encodeStateAsUpdate(doc)), snapshot: true, upTo: this.#last }
    try {
      await this.server.post(body)
      if (!this.#pending.length) this.#forget()
      if (this.offline) this.#set({ offline: false })
      return true
    } catch (error) {
      if (doc !== this.doc) return false
      this.#pending = [...pending, ...this.#pending]
      this.#store()
      if (codeOf(error) === 'page_doc_stale') void this.#next(() => this.#rejoin()).catch(() => {})
      else {
        this.#set(passes(error) ? { offline: true } : { problem: (error as Error).message })
        this.#later('flush', this.#times.retry, () => void this.flush())
      }
      return false
    } finally {
      this.#sending = false
    }
  }

  #store() {
    this.#kept = true
    this.keep.write({ seed: this.seed, state: toBase64Url(Y.encodeStateAsUpdate(this.doc)) })
  }
  #forget() {
    if (this.#kept) this.keep.write(undefined)
    this.#kept = false
  }

  #pause = (): void => {
    if (!this.dirty || this.saving) return
    void this.save().catch(() => {})
  }
  #tellCursor = () => this.server.post({ awareness: toBase64Url(encodeAwarenessUpdate(this.awareness, [this.doc.clientID])) }).catch(() => {})
}
