import type { Sound, SystemVoice } from '@/services/sound'
import { begun, spread, timed, wordCount, wordsThrough, type WordTime } from './reveal'
import { split } from './sentences'

// Nexus's voice: Gateway says the answer one sentence at a time, so it starts as soon as the first one is written. Two
// are fetched at once, each with the sentence before and after it so the voice keeps one tone, and each starts as the one
// before it ends. When Gateway refuses a sentence, the system's voice says the rest of the answer; with no voice service
// or no voice minutes left, the rest of the call. A port of crates/nexus-desktop-voice/src/gateway_voice.rs.
//
// ./run.ts looks at it thirty times a second (`speaking`), and each look moves it on: it needs no clock of its own.

/** Sentences fetched at once, the one that plays not counted. */
const AHEAD = 2
/** The next one starts when the one that plays has this many seconds left: about two looks. */
const LEAD = 0.07

export interface SpeechAsk {
  text: string
  previous?: string
  next?: string
}
export interface Spoken {
  sound: Sound
  words: readonly WordTime[]
}
/** Gets one sentence, ready to play. It rejects with the server's status. */
export type Say = (ask: SpeechAsk) => Promise<Spoken>

/** `sentence` in parts of at most `max` characters, cut at a space when there is one in the second half. */
export function cut(sentence: string, max: number): string[] {
  const parts: string[] = []
  let rest = sentence.trim()
  while (rest.length > max) {
    // Not through the middle of a character that takes two.
    const fit = /[\uD800-\uDBFF]/.test(rest[max - 1]!) ? max - 1 : max
    const space = rest.lastIndexOf(' ', fit - 1)
    const end = space > max / 2 ? space : fit
    parts.push(rest.slice(0, end).trimEnd())
    rest = rest.slice(end).trimStart()
  }
  return rest ? [...parts, rest] : parts
}

/** One sentence that plays or is ready to, with when each of its words starts. */
interface Piece {
  text: string
  sound: Sound
  starts: number[]
}
interface Fetch {
  text: string
  /** What came. An error: the server refused. */
  got?: Spoken | { refused: number | undefined }
}

export class Speaker {
  #active = false
  /** More may come. */
  #open = false
  /** Gateway has no voice for this call (503), or the voice minutes are used up (402). */
  #systemOnly = false
  /** Gateway refused this answer: the system's voice says the rest of it. */
  #fallen = false
  #queue: string[] = []
  #fetching: Fetch[] = []
  #asked: string | undefined
  #now: Piece | undefined
  #next: Piece | undefined
  /** Words of the sentences that were said. */
  #said = 0
  #systemQueue: string[] = []
  #systemSays: string | undefined

  constructor(
    private readonly say: Say,
    private readonly system: SystemVoice,
    private readonly max: number,
  ) {}

  /** Starts an utterance. False: there is nothing to say it with. */
  speak(text: string): boolean {
    this.stop()
    this.#fallen = this.#systemOnly
    this.#asked = undefined
    this.#said = 0
    this.#active = this.#open = true
    this.#add(text)
    return this.speaking()
  }

  more(text: string) {
    if (!this.#active) return
    this.#add(text)
    this.speaking()
  }

  /** Nothing more comes: it ends once it said what it has. */
  close() {
    this.#open = false
  }

  stop() {
    this.#now?.sound.stop()
    this.#next?.sound.stop()
    this.#now = this.#next = undefined
    this.#fetching = []
    this.#queue = []
    this.#systemQueue = []
    this.#systemSays = undefined
    this.system.stop()
    this.#active = this.#open = false
  }

  /** The words it has begun, and how loud it is. Undefined: it cannot tell. */
  progress(): { words: number | undefined; loudness: number | undefined } {
    if (this.#now) return { words: this.#said + begun(this.#now.starts, this.#now.sound.position()), loudness: this.#now.sound.loudness() }
    if (this.#systemSays === undefined) return { words: this.#said, loudness: undefined }
    const at = this.system.at()
    return { words: at === undefined ? undefined : this.#said + wordsThrough(this.#systemSays, at), loudness: undefined }
  }

  /** Moves it on. Whether it still speaks. */
  speaking(): boolean {
    if (!this.#active) return false
    if (this.#now && !this.#now.sound.playing()) {
      this.#said += wordCount(this.#now.text)
      this.#now = undefined
    }
    if (!this.#fallen) {
      this.#take()
      this.#fetch()
    }
    if (this.#next) {
      const left = this.#now ? Math.max(this.#now.sound.duration - this.#now.sound.position(), 0) : 0
      if (left <= LEAD) this.#start(left)
    }
    if (this.#now || this.#next) return true
    if (this.#fallen ? this.#systemSpeaks() : this.#fetching.length > 0 || this.#queue.length > 0) return true
    return (this.#active = this.#open)
  }

  #add(text: string) {
    const pieces = split(text).flatMap((sentence) => cut(sentence, this.max))
    ;(this.#fallen ? this.#systemQueue : this.#queue).push(...pieces)
  }

  #fetch() {
    while (this.#fetching.length < AHEAD && this.#queue.length > 0) {
      const text = this.#queue.shift()!
      const one: Fetch = { text }
      this.#fetching.push(one)
      this.say({ text, previous: this.#asked, next: this.#queue[0] }).then(
        (spoken) => (one.got = spoken),
        (error: unknown) => (one.got = { refused: Number((error as { status?: unknown } | null)?.status) || undefined }),
      )
      this.#asked = text
    }
  }

  #take() {
    const first = this.#fetching[0]
    if (this.#next || !first?.got) return
    this.#fetching.shift()
    if ('refused' in first.got) return this.#fallBack(first.text, first.got.refused)
    const { sound, words } = first.got
    this.#next = { text: first.text, sound, starts: timed(first.text, words) ?? spread(first.text, sound.duration) }
  }

  #start(after: number) {
    const next = this.#next!
    this.#next = undefined
    if (!next.sound.start(after)) return this.#fallBack(next.text)
    if (this.#now) this.#said += wordCount(this.#now.text)
    this.#now = next
  }

  /** Gateway did not say `text`: the system's voice says it, and all that follows. */
  #fallBack(text: string, status?: number) {
    if (status === 402 || status === 503) this.#systemOnly = true
    this.#fallen = true
    this.#systemQueue = [text, ...this.#fetching.map((one) => one.text), ...this.#queue, ...this.#systemQueue]
    this.#fetching = []
    this.#queue = []
  }

  #systemSpeaks(): boolean {
    if (this.#systemSays !== undefined) {
      if (this.system.speaking()) return true
      this.#said += wordCount(this.#systemSays)
      this.#systemSays = undefined
    }
    if (this.#systemQueue.length === 0) return false
    const text = this.#systemQueue.join(' ')
    this.#systemQueue = []
    if (this.system.speak(text)) {
      this.#systemSays = text
      return true
    }
    // No voice at all: the caption still shows the words.
    this.#said += wordCount(text)
    return false
  }
}
