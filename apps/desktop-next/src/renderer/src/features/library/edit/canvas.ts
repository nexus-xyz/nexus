import type * as Y from 'yjs'
import type { FromCanvas, LiveChange } from './canvasSays'
import { type Draft, shaOf } from './draft'
import { between, type Edits, type Markup, markupOf, put, type Shown, shownAt, tweakAt, valueAt, withEdits, type Write, writesOf } from './markup'
import { mergeText } from './mergeText'

// Changes made on a design or a deck itself, as edits of the page's shared draft. The website does the same with the
// same draft, so who edits there and who edits here work together.
//
// A design in HTML is one with the draft (`LiveCanvas`): each step goes into the text at once, and what others change
// goes to the canvas as a patch, so it never loads again for that. A deck, and a design in React, only tell all that
// changed since they loaded (`ListedCanvas`): that goes into the text too, and what others change comes when a version
// holds it, with a new load.
//
// The page is not trusted, and its own scripts can say what the canvas says. So a change counts only while the person
// uses the page, and only when it fits the source.

/** A canvas in its frame. Another load is another one. */
export interface Canvas {
  send(message: object): void
  /** The SHA-256 of the source it shows, when the pages host says it. */
  source?: string
  /** The version it was loaded for. None: with what is not saved. */
  version?: number
}
const NONE: Edits = { parts: [], moves: [], tweaks: {} }
const isNone = ({ parts, moves, tweaks }: Edits) => !parts.length && !moves.length && !Object.keys(tweaks).length
export interface Hands {
  draft: Draft
  /** A text this editor read or showed, by its hash. */
  textOf(sha: string): string | undefined
  source(version: number): Promise<string>
  /** Loads the canvas again: with what is typed, or a version. */
  load(version?: number): void
  /** The person used the page just now. */
  acted(): boolean
  /** `note` changed. */
  changed(): void
}
export interface Editor {
  /** What the person should know about their last change. */
  note?: string
  /** The canvas that shows now, and what the person changed on it before anybody listened. */
  shows(canvas: Canvas, already?: () => Edits): Promise<void>
  hears(canvas: Canvas, said: FromCanvas): void
  stop(): void
}

const BY_ITSELF = 'The page tried to change itself. Only your own changes are saved.'
const BEHIND = 'Someone else changed the page. Make that change again in a moment.'

/** Someone's last value for a part, in the draft's `canvas` map. The website reads and writes it too. */
interface Kept {
  v: string
  by: number
  t: number
}
/** Two changes of one part at one moment meet within seconds. After that a value is nobody's to repair. */
const REPAIR = 30_000
const FORGET = 60_000
/** After a change of the skeleton the draft must be still this long before the canvas loads, or at most five times that. */
const STILL = 600
/** A canvas that shows a source nobody here knows loads again, but not forever. */
const TRIES = 3

export class LiveCanvas implements Editor {
  note?: string
  #canvas: Canvas | undefined
  /** The source the canvas was made from: its parts are named by their places in it. */
  #made: { sha: string; markup: Markup; at: Map<number, number> } | undefined
  /** The source as the canvas shows it by now. */
  #shown: Markup | undefined
  #tries = 0
  /** What the person changed on a canvas that nobody knows is gone, and they should know. */
  #lost = false
  /** The canvas's last change, and the last one it knows that we have. */
  #seq = 0
  #told = 0
  /** Refused, so the canvas has to take them back. */
  readonly #back = { parts: new Set<number>(), tweaks: new Set<string>() }
  #doc: Y.Doc | undefined
  #leave = () => {}
  #soon: ReturnType<typeof setTimeout> | undefined
  #still: ReturnType<typeof setTimeout> | undefined
  #since: number | undefined
  #over = false
  readonly #unsubscribe: () => void

  constructor(
    private readonly hands: Hands,
    private readonly still = STILL,
  ) {
    this.#follow()
    // A draft that starts over has another document, and most often another source.
    this.#unsubscribe = hands.draft.subscribe(() => {
      if (hands.draft.doc === this.#doc) return
      this.#follow()
      this.#later()
    })
  }
  get #text() {
    return this.hands.draft.doc.getText('source')
  }
  get #kept() {
    return this.hands.draft.doc.getMap<Kept>('canvas')
  }

  async shows(canvas: Canvas, already = (): Edits => NONE): Promise<void> {
    const { draft, textOf, load } = this.hands
    // It says again that it is ready when its boards change.
    if (canvas === this.#canvas && this.#made) return canvas.send({ nexusDesign: 1, type: 'live', on: true })
    this.#canvas = canvas
    this.#made = this.#shown = undefined
    const { text } = draft
    let source = canvas.source === undefined || (await shaOf(text)) === canvas.source ? text : textOf(canvas.source)
    if (source === undefined) {
      // Others can have typed since the version that it shows.
      const last = await this.hands.source(draft.base).catch(() => '')
      if ((await shaOf(last)) === canvas.source) source = last
    }
    if (this.#over || canvas !== this.#canvas) return
    if (source === undefined) {
      if (++this.#tries > TRIES) return this.#say("Couldn't bring the page up to date here. Close it and open it again.")
      this.#lost ||= !isNone(already())
      await draft.show().catch(() => {})
      if (!this.#over && canvas === this.#canvas) load()
      return
    }
    this.#tries = 0
    const markup = markupOf(source)
    this.#made = { sha: canvas.source ?? '', markup, at: new Map(markup.parts.map(({ at }, part) => [at, part])) }
    this.#shown = markup
    let refused: string | undefined
    const first = already()
    if (!isNone(first)) {
      const next = withEdits(source, first)
      refused = next.refused
      this.#shown = markupOf(next.source)
      draft.type(mergeText(source, next.source, draft.text))
    }
    this.#back.parts.clear()
    this.#back.tweaks.clear()
    this.#seq = this.#told = 0
    canvas.send({ nexusDesign: 1, type: 'live', on: true })
    this.#say(refused ?? (this.#lost ? BEHIND : undefined))
    this.#lost = false
    // The draft can be further by now.
    this.#show()
  }

  hears(canvas: Canvas, said: FromCanvas): void {
    // All that changed since it loaded: each of those came as a change already.
    if (said.type !== 'change' || canvas !== this.#canvas) return
    if (!this.#made) return this.#say(BEHIND)
    this.#seq = Math.max(this.#seq, said.seq)
    const { at, markup } = this.#made
    if (!this.hands.acted()) {
      said.parts.forEach((part) => at.has(part.at) && this.#back.parts.add(at.get(part.at)!))
      Object.keys(said.tweaks).forEach((tweak) => this.#back.tweaks.add(tweak))
      this.#say(BY_ITSELF)
      return this.#soonShow()
    }
    const now = markupOf(this.hands.draft.text)
    if (now.skeleton !== markup.skeleton) {
      this.#say(BEHIND)
      return this.#later()
    }
    const { writes, refused } = this.#writes(now, said, at)
    this.#write(writes, true)
    this.#say(refused)
    this.#soonShow()
  }
  #writes(now: Markup, { parts, tweaks }: LiveChange, at: ReadonlyMap<number, number>) {
    const writes: Write[] = []
    let refused: string | undefined
    const take = (said: ReturnType<typeof writesOf>, back: () => void) => {
      if ('writes' in said) return void writes.push(...said.writes)
      refused ??= said.refused
      back()
    }
    for (const { at: place, ...part } of parts) {
      const number = at.get(place) ?? -1
      take(writesOf(now, { part: number, ...part }), () => number >= 0 && this.#back.parts.add(number))
    }
    for (const [tweak, value] of Object.entries(tweaks)) take(writesOf(now, { tweak, value }), () => this.#back.tweaks.add(tweak))
    return { writes, refused }
  }

  stop(): void {
    this.#over = true
    clearTimeout(this.#soon)
    clearTimeout(this.#still)
    this.#leave()
    this.#unsubscribe()
    this.#canvas?.send({ nexusDesign: 1, type: 'live', on: false })
  }

  #say(note: string | undefined) {
    if (note === this.note) return
    this.note = note
    this.hands.changed()
  }

  /** `keep`: also as the last value of what they change. */
  #write(writes: readonly Write[], keep: boolean) {
    if (!writes.length) return
    const { doc } = this.hands.draft
    const [text, kept, now] = [this.#text, this.#kept, Date.now()]
    doc.transact(() => {
      for (const { from, to, text: next } of [...writes].sort((a, b) => b.from - a.from)) {
        if (to > from) text.delete(from, to - from)
        if (next) text.insert(from, next)
      }
      if (!keep) return
      for (const { key, value } of writes) kept.set(key, { v: value, by: doc.clientID, t: now })
      for (const [key, { by, t }] of [...kept.entries()]) if (by === doc.clientID && now - t > FORGET) kept.delete(key)
    })
  }

  #follow() {
    this.#leave()
    const { doc } = this.hands.draft
    this.#doc = doc
    const [text, kept] = [this.#text, this.#kept]
    const typed = () => this.#soonShow()
    // Two people changed one part at one moment, and the text has bits of both. The map has one value: whose it is
    // writes it again.
    const met = ({ keysChanged }: Y.YMapEvent<Kept>, { local }: Y.Transaction) => {
      if (local) return
      const mine = [...keysChanged].filter((key) => {
        const last = kept.get(key)
        return last?.by === doc.clientID && Date.now() - last.t < REPAIR
      })
      if (mine.length) queueMicrotask(() => this.#repair(doc, mine))
    }
    text.observe(typed)
    kept.observe(met)
    this.#leave = () => (text.unobserve(typed), kept.unobserve(met))
  }
  #repair(doc: Y.Doc, keys: readonly string[]) {
    if (this.#over || doc !== this.hands.draft.doc) return
    const now = markupOf(this.hands.draft.text)
    this.#write(
      keys.flatMap((key) => {
        const last = this.#kept.get(key)
        return last && valueAt(now, key) !== undefined ? put(now, key, last.v) : []
      }),
      false,
    )
  }

  #soonShow() {
    if (this.#soon !== undefined || this.#over) return
    this.#soon = setTimeout(() => ((this.#soon = undefined), this.#show()), 16)
  }
  /** Brings the canvas to the draft. */
  #show() {
    if (this.#over || !this.#canvas || !this.#made || !this.#shown) return
    const { text } = this.hands.draft
    const now = text === this.#shown.source ? this.#shown : markupOf(text)
    const news = between(this.#shown, now)
    if (!news) return this.#later()
    clearTimeout(this.#still)
    this.#still = this.#since = undefined
    this.#shown = now
    const parts: Shown['parts'] = [...news.parts]
    for (const part of this.#back.parts) if (!parts.some((one) => one.part === part)) parts.push(...[shownAt(now, part) ?? []].flat())
    const tweaks = { ...news.tweaks, ...Object.fromEntries([...this.#back.tweaks].map((name) => [name, tweakAt(now, name)])) }
    this.#back.parts.clear()
    this.#back.tweaks.clear()
    if (!parts.length && !Object.keys(tweaks).length && this.#told === this.#seq) return
    this.#told = this.#seq
    const { markup } = this.#made
    this.#canvas.send({ nexusDesign: 1, type: 'patch', ack: this.#seq, parts: parts.map(({ part, ...values }) => ({ at: markup.parts[part]!.at, ...values })), tweaks })
  }
  /** The skeleton changed: the canvas loads again when the draft is still. */
  #later() {
    if (this.#over) return
    this.#since ??= Date.now()
    clearTimeout(this.#still)
    this.#still = setTimeout(
      () => {
        this.#still = this.#since = undefined
        if (this.#over || !this.#made) return
        // Somebody can have put it back.
        if (markupOf(this.hands.draft.text).skeleton === this.#made.markup.skeleton) return this.#show()
        this.#made = this.#shown = undefined
        void this.hands.draft.show().then(
          () => this.#over || this.hands.load(),
          () => this.#over || this.hands.load(),
        )
      },
      Math.max(0, Math.min(this.still, this.#since + this.still * 5 - Date.now())),
    )
  }
}

export class ListedCanvas implements Editor {
  note?: string
  #canvas: Canvas | undefined
  /** The source it was made from, and that with its changes. */
  #made: { from: string; now: string } | undefined
  #edits = NONE
  #asked: number | undefined
  /** What the person changed on a canvas that nobody knows is gone, and they should know. */
  #lost = false
  #over = false
  readonly #unsubscribe: () => void

  constructor(private readonly hands: Hands) {
    this.#unsubscribe = hands.draft.subscribe(() => void this.#follow())
  }

  async shows(canvas: Canvas, already = (): Edits => NONE): Promise<void> {
    if (canvas === this.#canvas) return
    this.#canvas = canvas
    this.#made = undefined
    const { draft, textOf, source, load } = this.hands
    const known = canvas.source === undefined ? undefined : (await shaOf(draft.text)) === canvas.source ? draft.text : textOf(canvas.source)
    const from = known ?? (canvas.version === undefined ? undefined : await source(canvas.version).catch(() => undefined))
    if (this.#over || canvas !== this.#canvas) return
    // Nobody can tell which text it shows.
    if (from === undefined) {
      this.#lost ||= !isNone(already())
      return load((this.#asked = draft.base))
    }
    this.#edits = already()
    this.#made = { from, now: from }
    this.#take()
    if (this.#lost) this.#say(this.note ?? BEHIND)
    this.#lost = false
    void this.#follow()
  }

  hears(canvas: Canvas, said: FromCanvas): void {
    if (canvas !== this.#canvas || !this.#made || said.type === 'change') return
    if (!this.hands.acted()) return this.#say(BY_ITSELF)
    this.#edits = said.type === 'tweaks' ? { ...this.#edits, tweaks: said.tweaks } : { ...this.#edits, parts: said.parts, moves: said.moves }
    this.#take()
  }

  stop(): void {
    this.#over = true
    this.#unsubscribe()
  }

  #say(note: string | undefined) {
    if (note === this.note) return
    this.note = note
    this.hands.changed()
  }
  /** Its changes go into the draft, beside what others did there. */
  #take() {
    if (!this.#made) return
    const { source: next, refused } = withEdits(this.#made.from, this.#edits)
    const was = this.#made.now
    this.#made.now = next
    if (next !== was) this.hands.draft.type(mergeText(was, next, this.hands.draft.text))
    this.#say(refused)
  }
  /** Loads the version that has what others did. */
  async #follow() {
    const { draft, load } = this.hands
    if (this.#over || !this.#made || draft.text === this.#made.now || this.#asked === draft.base) return
    if (!(await draft.saved()) || this.#over || !this.#made || draft.text === this.#made.now || this.#asked === draft.base) return
    load((this.#asked = draft.base))
  }
}
